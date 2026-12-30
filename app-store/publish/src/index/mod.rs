//! The store's package index: written, signed, and checked against the core index.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, bail, ensure};
use bmc_nix::types::{CacheEntry, PackageEntry, PackageIndex, Provenance};
use serde_json::Value;

use crate::cache::Narinfo;
use crate::normalise::{ScreenshotUrls, StoreMetadata};
use crate::store_list::StoreList;

pub const INDEX_FILE: &str = "nix-package-index.v1.json";
pub const SIGNATURE_FILE: &str = "nix-package-index.v1.json.sig";
/// The name the index gives the snapshot's binary cache.
pub const CACHE_NAME: &str = "app-store";

/// A checked widget package with its normalised metadata.
#[derive(Debug, Clone, PartialEq)]
pub struct IndexedWidget {
    pub package: String,
    pub version: String,
    pub description: Option<String>,
    pub store_path: String,
    pub metadata: BTreeMap<String, Value>,
}

/// The index listing `widgets`, whose paths the cache at `cache_url` holds.
#[must_use]
pub fn build(
    widgets: Vec<IndexedWidget>,
    cache_url: String,
    cache_key: String,
    commit: Option<String>,
) -> PackageIndex {
    PackageIndex {
        version: bmc_nix::index::PACKAGE_INDEX_VERSION,
        provenance: commit.map(|commit| Provenance { commit }),
        indexes: Vec::new(),
        caches: vec![CacheEntry {
            name: CACHE_NAME.to_owned(),
            cache_url,
            cache_key,
        }],
        packages: widgets
            .into_iter()
            .map(|widget| PackageEntry {
                name: widget.package,
                version: widget.version,
                cache: Some(CACHE_NAME.to_owned()),
                store_path: widget.store_path,
                category: Some("widget".to_owned()),
                description: widget.description,
                upgrade_strategy: None,
                install_strategy: None,
                server_id: String::new(),
                metadata: widget.metadata,
            })
            .collect(),
    }
}

/// The bytes [`write`] puts on disk for `index`.
///
/// # Errors
///
/// When the index does not serialise.
pub fn to_bytes(index: &PackageIndex) -> anyhow::Result<Vec<u8>> {
    let mut bytes = serde_json::to_vec_pretty(index).context("serialising the index")?;
    bytes.push(b'\n');
    Ok(bytes)
}

/// Write `index` into `dir` unsigned; returns the index path.
///
/// # Errors
///
/// When the file cannot be written.
pub fn write(index: &PackageIndex, dir: &Path) -> anyhow::Result<PathBuf> {
    let index_path = dir.join(INDEX_FILE);
    std::fs::write(&index_path, to_bytes(index)?)
        .with_context(|| format!("writing {}", index_path.display()))?;
    Ok(index_path)
}

/// Refuse a written index that is not byte for byte the one `regenerated`
/// serialises to, so nothing the build added or changed gets signed.
///
/// # Errors
///
/// When the bytes differ, naming the first line that does.
pub fn check_regenerated(written: &[u8], regenerated: &PackageIndex) -> anyhow::Result<()> {
    let expected = to_bytes(regenerated)?;
    if written == expected.as_slice() {
        return Ok(());
    }
    let written = String::from_utf8_lossy(written);
    let expected = String::from_utf8_lossy(&expected);
    let line_count = written.lines().count().max(expected.lines().count());
    let Some((line, (got, want))) = written
        .lines()
        .map(Some)
        .chain(std::iter::repeat(None))
        .zip(expected.lines().map(Some).chain(std::iter::repeat(None)))
        .take(line_count)
        .enumerate()
        .find(|(_, (got, want))| got != want)
    else {
        bail!("the built index differs from the regenerated one in its line endings");
    };
    bail!(
        "the built index differs from the one regenerated from verified data at line {}: {:?} instead of {:?}",
        line + 1,
        got.unwrap_or("<end>"),
        want.unwrap_or("<end>")
    )
}

/// Sign the index written in `dir` with the Ed25519 index key,
/// byte for byte as it is on disk; returns the signature path.
///
/// The index must name `cache_public_key` for every cache, so a key
/// mismatch between the build and the signing is caught before publishing.
///
/// # Errors
///
/// When the file is not an index, names another cache key, the key is
/// malformed, or the signature cannot be written.
pub fn sign(dir: &Path, index_secret_key: &str, cache_public_key: &str) -> anyhow::Result<PathBuf> {
    use sha2::Digest as _;

    let index_path = dir.join(INDEX_FILE);
    let bytes =
        std::fs::read(&index_path).with_context(|| format!("reading {}", index_path.display()))?;
    let index: PackageIndex = serde_json::from_slice(&bytes)
        .with_context(|| format!("{} is not a package index", index_path.display()))?;
    ensure!(!index.caches.is_empty(), "the index names no cache");
    for cache in &index.caches {
        ensure!(
            cache.cache_key == cache_public_key,
            "the index trusts {} for cache {}, not the signing key's {cache_public_key}",
            cache.cache_key,
            cache.name
        );
    }
    let digest: [u8; 32] = sha2::Sha256::digest(&bytes).into();
    let signature = bmc_nix::signature::sign_package_index(index_secret_key.trim(), &digest)
        .context("signing the index")?;
    let signature_path = dir.join(SIGNATURE_FILE);
    std::fs::write(&signature_path, format!("{signature}\n"))
        .with_context(|| format!("writing {}", signature_path.display()))?;
    Ok(signature_path)
}

/// What the signing side trusts about a build: the store list of its own
/// checkout and the release it is about to publish.
#[derive(Debug, Clone, Copy)]
pub struct Expected<'a> {
    pub store: &'a StoreList,
    pub cache_url: &'a str,
    pub cache_key: &'a str,
    pub commit: Option<&'a str>,
    /// The screenshot URLs each package's entry publishes to, by package.
    pub screenshots: &'a BTreeMap<String, Vec<ScreenshotUrls>>,
}

/// Snapshot file names an index links to.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LinkedAssets {
    pub screenshots: Vec<String>,
    pub icons: Vec<String>,
}

/// Check an index that came out of the build against what the signing side
/// trusts, since the build ran upstream code that could have rewritten it.
/// Returns the snapshot files its metadata links to.
///
/// # Errors
///
/// On the first field that disagrees with the store list, the release, or
/// the snapshot's narinfos.
pub fn check_built(
    index: &PackageIndex,
    expected: Expected<'_>,
    narinfos: &[Narinfo],
) -> anyhow::Result<LinkedAssets> {
    ensure!(
        index.version == bmc_nix::index::PACKAGE_INDEX_VERSION,
        "the index is version {}",
        index.version
    );
    ensure!(index.indexes.is_empty(), "the index links other indexes");
    ensure!(
        index
            .provenance
            .as_ref()
            .map(|provenance| provenance.commit.as_str())
            == expected.commit,
        "the index was not built from commit {:?}",
        expected.commit
    );
    ensure!(
        matches!(index.caches.as_slice(), [cache] if cache.name == CACHE_NAME
            && cache.cache_url == expected.cache_url
            && cache.cache_key == expected.cache_key),
        "the index's caches are not the snapshot's {}, trusting {}",
        expected.cache_url,
        expected.cache_key
    );

    let mut listed: Vec<&str> = index
        .packages
        .iter()
        .map(|package| package.name.as_str())
        .collect();
    listed.sort_unstable();
    let mut wanted: Vec<&str> = expected
        .store
        .widgets
        .iter()
        .map(|entry| entry.package.as_str())
        .collect();
    wanted.sort_unstable();
    ensure!(
        listed == wanted,
        "the index lists {listed:?}, the store list {wanted:?}"
    );
    let mut paths: Vec<&str> = index
        .packages
        .iter()
        .map(|package| package.store_path.as_str())
        .collect();
    paths.sort_unstable();
    let held: Vec<&str> = narinfos
        .iter()
        .map(|narinfo| narinfo.store_path.as_str())
        .collect();
    ensure!(
        paths == held,
        "the index lists the paths {paths:?}, the snapshot holds {held:?}"
    );

    let mut assets = LinkedAssets::default();
    for package in &index.packages {
        check_built_package(package, expected, narinfos, &mut assets)?;
    }
    Ok(assets)
}

/// [`check_built`] for one package, collecting the assets it links to.
fn check_built_package(
    package: &PackageEntry,
    expected: Expected<'_>,
    narinfos: &[Narinfo],
    assets: &mut LinkedAssets,
) -> anyhow::Result<()> {
    let url_prefix = format!("{}/", expected.cache_url);
    let asset = |url: &str| -> anyhow::Result<String> {
        url.strip_prefix(&url_prefix)
            .filter(|name| crate::cache::is_flat_name(name))
            .map(ToOwned::to_owned)
            .with_context(|| format!("{url} is not a file of the snapshot"))
    };
    let entry = expected
        .store
        .widgets
        .iter()
        .find(|entry| entry.package == package.name)
        .expect("BUG: check_built matched every name to an entry");
    ensure!(
        package.upgrade_strategy.is_none()
            && package.install_strategy.is_none()
            && package.server_id.is_empty(),
        "{} sets an upgrade or install strategy",
        package.name
    );
    ensure!(
        package.metadata.get("wasm_protocol_major")
            == Some(&Value::from(
                bmc_upgrade::widget_package::WASM_PROTOCOL_MAJOR
            )),
        "{} does not declare this firmware's WASM protocol major",
        package.name
    );
    ensure!(
        package.category.as_deref() == Some("widget")
            && package.cache.as_deref() == Some(CACHE_NAME),
        "{} is not a widget from the snapshot cache",
        package.name
    );
    let store: StoreMetadata = serde_json::from_value(
        package
            .metadata
            .get("store")
            .cloned()
            .unwrap_or(Value::Null),
    )
    .with_context(|| format!("{}: metadata.store", package.name))?;
    let nar_size = narinfos
        .iter()
        .find(|narinfo| narinfo.store_path == package.store_path)
        .map(|narinfo| narinfo.nar_size);
    ensure!(
        store.source == entry.source_url()
            && store.changes == entry.changes.trim()
            && store.featured == entry.featured
            && store.category == entry.category
            && Some(&store.screenshots) == expected.screenshots.get(&package.name)
            && Some(store.size_bytes) == nar_size,
        "{}: metadata.store disagrees with the store list or the narinfo",
        package.name
    );
    for screenshot in &store.screenshots {
        assets.screenshots.push(asset(&screenshot.full)?);
        assets.screenshots.push(asset(&screenshot.card)?);
    }
    if let Some(assets_metadata) = package.metadata.get("assets") {
        let icon = assets_metadata
            .as_object()
            .filter(|object| object.len() == 1)
            .and_then(|object| object.get("icon"))
            .and_then(Value::as_str)
            .with_context(|| format!("{}: assets holds more than an icon URL", package.name))?;
        assets.icons.push(asset(icon)?);
    }
    Ok(())
}

/// A store package the core server's index also lists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Overlap {
    pub package: String,
    pub core_version: String,
    pub core_category: Option<String>,
}

/// What the store list shares with the core indexes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Overlaps {
    /// Names the core server gives to something other than a widget:
    /// the store must never offer those.
    pub refused: Vec<Overlap>,
    /// Widgets the core server also offers. The Deck installs whichever
    /// build is newer, and the core server's on a tie.
    pub shared_widgets: Vec<Overlap>,
}

/// Sort every store package the `core` indexes also list into
/// [`Overlaps::refused`] or [`Overlaps::shared_widgets`].
#[must_use]
pub fn core_overlaps(store: &StoreList, core: &[PackageIndex]) -> Overlaps {
    let mut overlaps = Overlaps::default();
    for entry in &store.widgets {
        for package in core
            .iter()
            .flat_map(|index| &index.packages)
            .filter(|package| package.name == entry.package)
        {
            let overlap = Overlap {
                package: entry.package.clone(),
                core_version: package.version.clone(),
                core_category: package.category.clone(),
            };
            if package.category.as_deref() == Some("widget") {
                overlaps.shared_widgets.push(overlap);
            } else {
                overlaps.refused.push(overlap);
            }
        }
    }
    overlaps
}

#[cfg(test)]
mod tests;
