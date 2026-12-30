//! The build, every entry from pinned source to an unsigned snapshot folder
//! and index, and the signing of that output.
//!
//! The two never share a process: the build runs upstream code (their flake,
//! their files) and so never sees a secret key, and the signing runs none.
//! Git and Nix do the fetching, building, closure listing, NAR packing and
//! narinfo signing; this module strings them together and hands their
//! output to the checked pieces in the rest of the crate.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context as _, bail, ensure};
use bmc_upgrade::widget_package::WASM_PROTOCOL_MAJOR;

use crate::icon;
use crate::index::{self, IndexedWidget};
use crate::normalise::{self, CheckedPackage, Packaged, ScreenshotUrls, StoreMetadata};
use crate::releases::POINTER_TAG;
use crate::screenshots;
use crate::store_list::{StoreEntry, StoreList};

#[derive(Debug, Clone)]
pub struct BuildOptions {
    pub store_list: PathBuf,
    /// Scratch space for source checkouts and the unflattened cache.
    pub work_dir: PathBuf,
    /// Receives `<tag>/` (the snapshot's assets) and `app-store/` (the pointer's).
    pub out_dir: PathBuf,
    pub tag: String,
    /// The URL release assets download from, without the tag.
    pub release_base: String,
    /// The public half of the cache key [`sign`] will use; the index trusts it.
    pub cache_public_key: String,
    /// Checkouts to build from instead of fetching, by package.
    pub sources: BTreeMap<String, PathBuf>,
    /// The commit of the store list, for the index's provenance.
    pub commit: Option<String>,
}

/// What a build wrote, for the workflow's log.
#[derive(Debug, Clone, serde::Serialize)]
pub struct BuildSummary {
    pub tag: String,
    pub snapshot_dir: PathBuf,
    pub pointer_dir: PathBuf,
    pub cache_url: String,
    pub cache_public_key: String,
    pub packages: Vec<(String, String)>,
}

struct BuiltEntry {
    entry: StoreEntry,
    checked: CheckedPackage,
    store_path: String,
    screenshots: Vec<ScreenshotUrls>,
    icon_url: Option<String>,
}

/// Build every entry of the store list into a snapshot folder and an
/// index, both unsigned.
///
/// # Errors
///
/// On the first entry that fails to fetch, build or pass its checks;
/// nothing is published by a failed build.
pub fn build(options: &BuildOptions) -> anyhow::Result<BuildSummary> {
    crate::releases::check_snapshot_tag(&options.tag)?;
    let store = StoreList::load(&options.store_list)?;
    let store_dir = options
        .store_list
        .parent()
        .context("the store list has no parent folder")?;
    let cache_url = cache_url(&options.release_base, &options.tag);
    let snapshot_dir = fresh_dir(&options.out_dir.join(&options.tag))?;
    let pointer_dir = fresh_dir(&options.out_dir.join(POINTER_TAG))?;
    let raw_cache = fresh_dir(&options.work_dir.join("cache"))?;

    let mut built = Vec::new();
    for entry in &store.widgets {
        eprintln!("== {} at {}", entry.package, entry.rev);
        let source = match options.sources.get(&entry.package) {
            Some(path) => path.clone(),
            None => fetch_source(entry, &options.work_dir.join("src"))?,
        };
        let built_entry = build_entry(
            entry,
            &source,
            store_dir,
            &snapshot_dir,
            &cache_url,
            &raw_cache,
        )
        .with_context(|| format!("building {}", entry.package))?;
        built.push(built_entry);
    }

    let narinfos = crate::cache::flatten(&raw_cache, &snapshot_dir)?;
    let nar_sizes: BTreeMap<&str, usize> = narinfos
        .iter()
        .map(|narinfo| (narinfo.store_path.as_str(), narinfo.nar_size))
        .collect();

    let widgets = built
        .into_iter()
        .map(|built| {
            let size_bytes = *nar_sizes
                .get(built.store_path.as_str())
                .with_context(|| format!("the cache holds no narinfo for {}", built.store_path))?;
            indexed_widget(
                &built.entry,
                Path::new(&built.store_path),
                &built.store_path,
                &built.checked,
                built.icon_url,
                built.screenshots,
                size_bytes,
            )
        })
        .collect::<anyhow::Result<Vec<_>>>()?;
    let packages = widgets
        .iter()
        .map(|widget| (widget.package.clone(), widget.version.clone()))
        .collect();

    let index = index::build(
        widgets,
        cache_url.clone(),
        options.cache_public_key.clone(),
        options.commit.clone(),
    );
    index::write(&index, &pointer_dir)?;

    Ok(BuildSummary {
        tag: options.tag.clone(),
        snapshot_dir,
        pointer_dir,
        cache_url,
        cache_public_key: options.cache_public_key.clone(),
        packages,
    })
}

fn build_entry(
    entry: &StoreEntry,
    source: &Path,
    store_dir: &Path,
    snapshot_dir: &Path,
    cache_url: &str,
    raw_cache: &Path,
) -> anyhow::Result<BuiltEntry> {
    let checked_out = run(Command::new("git")
        .arg("-C")
        .arg(source)
        .args(["rev-parse", "HEAD"]))?;
    ensure!(
        checked_out.trim() == entry.rev,
        "{} is at {}, not the pinned {}",
        source.display(),
        checked_out.trim(),
        entry.rev
    );
    let flake = format!(
        "git+file://{}?rev={}&shallow=1",
        absolute(source)?.display(),
        entry.rev
    );
    let attr = entry.package_attr();

    let store_path = run(Command::new("nix")
        .args([
            "build",
            "--no-link",
            "--print-out-paths",
            "--print-build-logs",
        ])
        .arg(format!("{flake}#{attr}.pkg")))?
    .trim()
    .to_owned();
    ensure!(
        store_path.starts_with("/nix/store/") && !store_path.contains('\n'),
        "nix build printed {store_path:?}, not one store path"
    );

    let packaged: Packaged = serde_json::from_str(&run(Command::new("nix")
        .args(["eval", "--json"])
        .arg(format!("{flake}#{attr}"))
        .args([
            "--apply",
            "p: { inherit (p) version; category = p.category or null; \
             description = p.description or null; metadata = p.metadata or { }; }",
        ]))?)
    .context("reading the packaging's index fields")?;

    let closure: Vec<String> = run(Command::new("nix")
        .args(["path-info", "--recursive"])
        .arg(&store_path))?
    .lines()
    .map(ToOwned::to_owned)
    .collect();
    normalise::check_closure(&entry.package, &store_path, &closure)?;
    let checked = normalise::check_package(
        entry,
        Path::new(&store_path),
        &packaged,
        WASM_PROTOCOL_MAJOR,
    )?;

    let screenshots = publish_screenshots(entry, store_dir, snapshot_dir, cache_url)?;

    let icon_url = checked
        .icon
        .as_ref()
        .map(|relative| -> anyhow::Result<String> {
            let icon = icon::read(Path::new(&store_path), relative)?;
            let name = screenshots::write_content_named(&icon.bytes, icon.extension, snapshot_dir)?;
            Ok(format!("{cache_url}/{name}"))
        })
        .transpose()?;

    run(Command::new("nix")
        .arg("copy")
        .arg("--to")
        .arg(format!(
            "file://{}?compression=xz",
            absolute(raw_cache)?.display()
        ))
        .arg(&store_path))?;

    Ok(BuiltEntry {
        entry: entry.clone(),
        checked,
        store_path,
        screenshots,
        icon_url,
    })
}

/// The index entry for a checked package unpacked at `root`, written from
/// its manifest and the store list alone, so the build and the signing
/// write the same bytes from it.
fn indexed_widget(
    entry: &StoreEntry,
    root: &Path,
    store_path: &str,
    checked: &CheckedPackage,
    icon_url: Option<String>,
    screenshots: Vec<ScreenshotUrls>,
    size_bytes: usize,
) -> anyhow::Result<IndexedWidget> {
    let manifest_path = root.join(&checked.manifest);
    let manifest: serde_json::Value = serde_json::from_slice(
        &std::fs::read(&manifest_path)
            .with_context(|| format!("reading {}", manifest_path.display()))?,
    )
    .with_context(|| format!("parsing {}", manifest_path.display()))?;
    let fields = normalise::manifest_fields(&manifest)
        .with_context(|| format!("in {}", manifest_path.display()))?;
    let store_metadata = StoreMetadata {
        screenshots,
        source: entry.source_url(),
        changes: entry.changes.trim().to_owned(),
        featured: entry.featured,
        category: entry.category.clone(),
        size_bytes,
    };
    Ok(IndexedWidget {
        package: entry.package.clone(),
        version: fields.version,
        description: Some(fields.description),
        store_path: store_path.to_owned(),
        metadata: normalise::normalise_metadata(
            &fields.widget,
            WASM_PROTOCOL_MAJOR,
            icon_url,
            &store_metadata,
        ),
    })
}

/// Publish the entry's screenshots and their cards into `out_dir`.
fn publish_screenshots(
    entry: &StoreEntry,
    store_dir: &Path,
    out_dir: &Path,
    cache_url: &str,
) -> anyhow::Result<Vec<ScreenshotUrls>> {
    entry
        .screenshot_paths(store_dir)
        .iter()
        .map(|path| {
            let png = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
            let files = screenshots::publish(&png, out_dir)
                .with_context(|| format!("screenshot {}", path.display()))?;
            Ok(ScreenshotUrls {
                full: format!("{cache_url}/{}", files.full),
                card: format!("{cache_url}/{}", files.card),
            })
        })
        .collect()
}

/// A shallow checkout of the entry's repository at its pinned commit.
fn fetch_source(entry: &StoreEntry, src_root: &Path) -> anyhow::Result<PathBuf> {
    let dir = src_root.join(&entry.rev);
    if dir.join(".git").is_dir() {
        return Ok(dir);
    }
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    let git = |args: &[&str]| -> anyhow::Result<String> {
        // Nix fetches the LFS objects the flake asks for itself.
        run(Command::new("git")
            .arg("-C")
            .arg(&dir)
            .env("GIT_LFS_SKIP_SMUDGE", "1")
            .args(args))
    };
    git(&["init", "--quiet"])?;
    git(&["remote", "add", "origin", &entry.repository])?;
    git(&["fetch", "--quiet", "--depth", "1", "origin", &entry.rev])?;
    git(&["checkout", "--quiet", "--detach", &entry.rev])?;
    Ok(dir)
}

fn cache_url(release_base: &str, tag: &str) -> String {
    format!("{}/{tag}", release_base.trim_end_matches('/'))
}

fn read_key(path: &Path) -> anyhow::Result<String> {
    Ok(std::fs::read_to_string(path)
        .with_context(|| format!("reading the key {}", path.display()))?
        .trim()
        .to_owned())
}

#[derive(Debug, Clone)]
pub struct SignOptions {
    /// The store list of the signing side's own checkout.
    pub store_list: PathBuf,
    /// Scratch space to unpack each NAR for its check.
    pub work_dir: PathBuf,
    /// The release the snapshot goes out as, as given to [`build`].
    pub release_base: String,
    pub tag: String,
    pub commit: Option<String>,
    /// The snapshot folder [`build`] wrote.
    pub snapshot_dir: PathBuf,
    /// The pointer folder [`build`] wrote, holding the unsigned index.
    pub pointer_dir: PathBuf,
    /// Nix binary-cache secret key that signs the narinfos.
    pub cache_secret_key: PathBuf,
    /// Ed25519 secret key that signs the index.
    pub index_secret_key: PathBuf,
}

/// What a signing produced, for the workflow's log.
#[derive(Debug, Clone, serde::Serialize)]
pub struct SignSummary {
    pub cache_public_key: String,
    pub index_public_key: String,
    pub store_paths: Vec<String>,
}

/// Sign every narinfo of a built snapshot with the cache key and its index
/// with the index key.
///
/// The build ran upstream code, so nothing it wrote is taken on trust:
/// every NAR must unpack to a widget the Deck's validator accepts,
/// the index must be byte for byte the one written again from those
/// packages, the store list and the release,
/// every asset must be the one the store list or the package holds,
/// and the snapshot may hold nothing else.
///
/// # Errors
///
/// When the tag is not a snapshot's, the build output fails any of those
/// checks, a key is malformed, or Nix fails to sign or then verify a path.
pub fn sign(options: &SignOptions) -> anyhow::Result<SignSummary> {
    crate::releases::check_snapshot_tag(&options.tag)?;
    let snapshot_dir = absolute(&options.snapshot_dir)?;
    let cache_secret_key = read_key(&options.cache_secret_key)?;
    let index_secret_key = read_key(&options.index_secret_key)?;
    let cache_public_key = bmc_nix::signature::public_key_from_secret(&cache_secret_key)
        .context("the cache secret key")?;
    let index_public_key = bmc_nix::signature::public_key_from_secret(&index_secret_key)
        .context("the index secret key")?;
    let cache_key_name = cache_public_key
        .split_once(':')
        .map(|(name, _)| name.to_owned())
        .context("the cache public key has no name")?;

    let store_paths = check_build_output(options, &snapshot_dir, &cache_public_key)?;

    let store = format!("file://{}", snapshot_dir.display());
    run(Command::new("nix")
        .args(["store", "sign", "--store", &store, "--key-file"])
        .arg(absolute(&options.cache_secret_key)?)
        .args(&store_paths))?;
    run(Command::new("nix")
        .args(["store", "verify", "--store", &store, "--sigs-needed", "1"])
        .args(["--trusted-public-keys", &cache_public_key])
        .args(&store_paths))?;
    keep_only_files(&snapshot_dir)?;
    crate::cache::check_signed(&crate::cache::read_flat(&snapshot_dir)?, &cache_key_name)?;

    index::sign(&options.pointer_dir, &index_secret_key, &cache_public_key)?;
    Ok(SignSummary {
        cache_public_key,
        index_public_key,
        store_paths,
    })
}

/// The checks [`sign`] runs on the build output before signing anything;
/// returns the store paths to sign.
fn check_build_output(
    options: &SignOptions,
    snapshot_dir: &Path,
    cache_public_key: &str,
) -> anyhow::Result<Vec<String>> {
    keep_only_files(snapshot_dir)?;
    keep_only_files(&options.pointer_dir)?;
    for dir_entry in std::fs::read_dir(&options.pointer_dir)
        .with_context(|| format!("reading {}", options.pointer_dir.display()))?
    {
        let name = dir_entry?.file_name();
        ensure!(
            name == index::INDEX_FILE,
            "the pointer folder holds {}, not only the unsigned index",
            name.to_string_lossy()
        );
    }
    let index_path = options.pointer_dir.join(index::INDEX_FILE);
    let index_bytes =
        std::fs::read(&index_path).with_context(|| format!("reading {}", index_path.display()))?;
    let index: bmc_nix::types::PackageIndex = serde_json::from_slice(&index_bytes)
        .with_context(|| format!("parsing {}", index_path.display()))?;
    let store_list = StoreList::load(&options.store_list)?;
    let store_dir = options
        .store_list
        .parent()
        .context("the store list has no parent folder")?;
    let cache_url = cache_url(&options.release_base, &options.tag);
    let republished = fresh_dir(&options.work_dir.join("screenshots"))?;
    let screenshots = store_list
        .widgets
        .iter()
        .map(|entry| {
            Ok((
                entry.package.clone(),
                publish_screenshots(entry, store_dir, &republished, &cache_url)?,
            ))
        })
        .collect::<anyhow::Result<BTreeMap<_, _>>>()?;
    let narinfos = crate::cache::read_flat(snapshot_dir)?;
    let assets = index::check_built(
        &index,
        index::Expected {
            store: &store_list,
            cache_url: &cache_url,
            cache_key: cache_public_key,
            commit: options.commit.as_deref(),
            screenshots: &screenshots,
        },
        &narinfos,
    )?;
    let widgets = verify_packages(
        &index,
        &store_list,
        &narinfos,
        &screenshots,
        snapshot_dir,
        &options.work_dir,
        &cache_url,
    )?;
    index::check_regenerated(
        &index_bytes,
        &index::build(
            widgets,
            cache_url.clone(),
            cache_public_key.to_owned(),
            options.commit.clone(),
        ),
    )?;
    check_snapshot_files(snapshot_dir, &narinfos, &assets)?;
    Ok(narinfos
        .into_iter()
        .map(|narinfo| narinfo.store_path)
        .collect())
}

/// Unpack every NAR the index names, check it as the Deck checks an
/// upload, and write its index entry again from what it holds; returns the
/// entries in store-list order.
fn verify_packages(
    index: &bmc_nix::types::PackageIndex,
    store_list: &StoreList,
    narinfos: &[crate::cache::Narinfo],
    screenshots: &BTreeMap<String, Vec<ScreenshotUrls>>,
    snapshot_dir: &Path,
    work_dir: &Path,
    cache_url: &str,
) -> anyhow::Result<Vec<IndexedWidget>> {
    let unpack_root = fresh_dir(&work_dir.join("unpacked"))?;
    let mut widgets = Vec::new();
    for entry in &store_list.widgets {
        let package = index
            .packages
            .iter()
            .find(|package| package.name == entry.package)
            .expect("BUG: check_built matched every entry to a package");
        let narinfo = narinfos
            .iter()
            .find(|narinfo| narinfo.store_path == package.store_path)
            .expect("BUG: check_built matched every path to a narinfo");
        let base_name = package
            .store_path
            .strip_prefix("/nix/store/")
            .filter(|name| {
                !name.starts_with('.')
                    && name
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || b"+-._?=".contains(&byte))
            })
            .with_context(|| format!("{} is not a store path", package.store_path))?;
        ensure!(
            narinfo
                .references
                .iter()
                .all(|reference| reference == base_name),
            "{} refers to other store paths: {:?}",
            package.name,
            narinfo.references
        );
        ensure!(
            crate::cache::is_flat_name(&narinfo.url) && narinfo.url.ends_with(".nar.xz"),
            "{} is not an xz NAR beside its narinfo",
            narinfo.url
        );
        let unpacked = unpack_root.join(base_name);
        run(Command::new("sh")
            .args([
                "-c",
                "xz -dc -- \"$1\" | nix-store --restore \"$2\"",
                "unpack",
            ])
            .arg(snapshot_dir.join(&narinfo.url))
            .arg(&unpacked))?;
        let packaged = Packaged {
            version: package.version.clone(),
            description: package.description.clone(),
            category: package.category.clone(),
            metadata: package.metadata.clone(),
        };
        let checked = normalise::check_package(entry, &unpacked, &packaged, WASM_PROTOCOL_MAJOR)?;
        let icon_url = checked
            .icon
            .as_ref()
            .map(|relative| -> anyhow::Result<String> {
                use sha2::Digest as _;

                let icon = icon::read(&unpacked, relative)?;
                let digest = hex::encode(sha2::Sha256::digest(&icon.bytes));
                Ok(format!("{cache_url}/{digest}.{}", icon.extension))
            })
            .transpose()?;
        widgets.push(indexed_widget(
            entry,
            &unpacked,
            &package.store_path,
            &checked,
            icon_url,
            screenshots
                .get(&entry.package)
                .cloned()
                .expect("BUG: a screenshot list was made for every entry"),
            narinfo.nar_size,
        )?);
    }
    Ok(widgets)
}

/// Refuse any snapshot file that is not a narinfo, its NAR, the cache info
/// or an asset the index links to.
fn check_snapshot_files(
    snapshot_dir: &Path,
    narinfos: &[crate::cache::Narinfo],
    assets: &index::LinkedAssets,
) -> anyhow::Result<()> {
    let mut expected: Vec<String> = narinfos
        .iter()
        .flat_map(|narinfo| {
            let hash = narinfo
                .store_path
                .trim_start_matches("/nix/store/")
                .split('-')
                .next()
                .unwrap_or_default();
            [format!("{hash}.narinfo"), narinfo.url.clone()]
        })
        .chain([crate::cache::CACHE_INFO.to_owned()])
        .chain(assets.screenshots.iter().cloned())
        .chain(assets.icons.iter().cloned())
        .collect();
    expected.sort_unstable();
    expected.dedup();
    for dir_entry in std::fs::read_dir(snapshot_dir)
        .with_context(|| format!("reading {}", snapshot_dir.display()))?
    {
        let name = dir_entry?.file_name();
        let name = name.to_string_lossy();
        ensure!(
            expected
                .binary_search_by(|known| known.as_str().cmp(&name))
                .is_ok(),
            "the snapshot holds {name}, which nothing links to"
        );
    }
    for name in &expected {
        ensure!(
            snapshot_dir.join(name).is_file(),
            "the snapshot misses {name}"
        );
    }
    for name in assets.screenshots.iter().chain(&assets.icons) {
        use sha2::Digest as _;

        let path = snapshot_dir.join(name);
        let bytes = std::fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
        let digest = hex::encode(sha2::Sha256::digest(&bytes));
        ensure!(
            name.split('.').next() == Some(digest.as_str()),
            "{name} does not hold the content its name hashes"
        );
    }
    Ok(())
}

/// Remove the empty folders Nix leaves when it opens a `file://` store,
/// since release assets are flat, and refuse anything but regular files:
/// a symlink in the build output could point the release upload at a key.
fn keep_only_files(dir: &Path) -> anyhow::Result<()> {
    for dir_entry in std::fs::read_dir(dir).with_context(|| format!("reading {}", dir.display()))? {
        let path = dir_entry?.path();
        let file_type = std::fs::symlink_metadata(&path)
            .with_context(|| format!("inspecting {}", path.display()))?
            .file_type();
        if file_type.is_dir() {
            std::fs::remove_dir(&path).with_context(|| {
                format!("{} is a folder a flat snapshot cannot hold", path.display())
            })?;
        } else if !file_type.is_file() {
            bail!("{} is not a regular file", path.display());
        }
    }
    Ok(())
}

/// `path`, created empty; refuses to reuse a folder that already holds files,
/// so nothing from an earlier run is published by accident.
fn fresh_dir(path: &Path) -> anyhow::Result<PathBuf> {
    if path.exists() {
        let mut entries =
            std::fs::read_dir(path).with_context(|| format!("reading {}", path.display()))?;
        if entries.next().is_some() {
            bail!("{} is not empty; remove it first", path.display());
        }
    }
    std::fs::create_dir_all(path).with_context(|| format!("creating {}", path.display()))?;
    absolute(path)
}

fn absolute(path: &Path) -> anyhow::Result<PathBuf> {
    std::path::absolute(path).with_context(|| format!("resolving {}", path.display()))
}

/// Run `command`, its stderr passed through, and return its stdout.
fn run(command: &mut Command) -> anyhow::Result<String> {
    let shown = format!("{command:?}");
    let output = command
        .stderr(std::process::Stdio::inherit())
        .output()
        .with_context(|| format!("starting {shown}"))?;
    ensure!(output.status.success(), "{shown} failed: {}", output.status);
    String::from_utf8(output.stdout).with_context(|| format!("{shown} printed non-UTF-8"))
}
