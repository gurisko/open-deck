// Copyright (C) 2026  Braiins Forge s.r.o.
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU General Public License for more details.
//
// You should have received a copy of the GNU General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.
//
// Braiins Systems s.r.o. and Braiins Forge s.r.o. each reserve the right
// to grant any party a license to this program, or any part thereof,
// under any terms, and such a grant shall be considered distinct from
// the grant above.

//! Surfaces: source trees whose message sites are one extraction, each with its translator files.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use bmc_intl::{Digest, TranslatorFile};
use bmc_intl_pattern::{MAX_PATTERN_BYTES_FILED, MAX_PATTERN_BYTES_SENT, literal_pattern};
use bmc_shared_utils::language::Language;
use bmc_widget_manifest::Manifest;
use clap::ValueEnum;
use icu_locale::LocaleFallbacker;
use icu_locale::fallback::LocaleFallbackConfig;
use icu_locale_core::LanguageIdentifier;
use serde::Deserialize;

use crate::console;
use crate::translator::{ByLanguage, Extracted, Extraction, read_entries};

/// The BMC application's own language packs, one `<key>/` directory per language.
pub const PROFILE_PACKS: &str = "assets/intl/profile-languages";

/// The pseudo-locale's pack, whose translator files `intl extract` writes whole.
fn pseudo_pack(repo: &Path) -> PathBuf {
    repo.join(bmc_intl_pseudo::PACK_ROOT)
        .join(Language::EN_XA.tag())
}

/// Where the pseudo-locale's pack files each widget's catalog, by uid.
fn widget_pseudo_dir(repo: &Path) -> PathBuf {
    pseudo_pack(repo).join("widgets")
}

/// A crate that depends on one of these can declare host copy:
/// `format_message!` through the formatter, `message_descriptor!` through the lazy-message crate.
const MESSAGE_CRATES: [&str; 2] = ["bmc-intl", "bmc-intl-message"];

/// Where a module's tests live, as the repository lays them out: `name/tests.rs`,
/// or `name/tests/` once they grow. A test's messages are fixtures, not copy.
const RUST_TEST_FILES: [&str; 2] = ["src/**/tests.rs", "src/**/tests/**"];

/// The [`RUST_TEST_FILES`] of the crate in `dir`.
/// formatjs matches an ignore against the whole path:
/// a bare `**/tests/**` would skip every file
/// of a checkout under a `tests/` directory.
pub fn rust_test_files(dir: &Path) -> impl Iterator<Item = String> {
    RUST_TEST_FILES
        .map(|glob| dir.join(glob).display().to_string())
        .into_iter()
}

/// The cargo workspace of the widgets that ship.
const SHIPPED_WIDGETS: &str = "widgets-wasm";

/// The cargo workspaces whose members with a `manifest.json`
/// beside their `Cargo.toml` are widgets.
const WIDGET_WORKSPACES: [&str; 2] = [SHIPPED_WIDGETS, "widgets-wasm-examples"];

/// A surface as the command line names it, so a name
/// that is not one is refused before any work.
#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum SurfaceName {
    /// Every crate that can declare copy.
    Host,
    /// The web app.
    Web,
    /// Every widget, one surface each.
    Widgets,
}

impl SurfaceName {
    pub fn fix_command(self) -> String {
        let name = self
            .to_possible_value()
            .expect("BUG: no surface name is skipped");
        format!("just intl::extract {}", name.get_name())
    }
}

/// Where a surface's translator files lie,
/// one per language besides English.
#[derive(Debug, PartialEq, Eq)]
pub enum Translators {
    /// In the language packs under `root`,
    /// one `<key>/` directory each, as `<key>/<file_name>`.
    Packs {
        root: PathBuf,
        file_name: &'static str,
    },
    /// Side by side in one directory, as `<key>.json`.
    /// A device reads one only once it has that language's pack,
    /// so a file may wait for a pack a later release brings.
    Dir(PathBuf),
}

/// What a device reports reading `bytes`
/// as a widget's file for `language`.
#[must_use]
pub fn widget_file_findings(language: &str, bytes: Vec<u8>) -> Vec<String> {
    let file = TranslatorFile::new(language.to_owned(), Digest::default(), move || {
        Ok(bytes.clone())
    });
    bmc_intl::packs::widget_file_findings(&file)
}

/// A translator file a device does not read whole,
/// with what it reports of it.
pub type Refused = (PathBuf, Vec<String>);

/// The translator files, parted by whether
/// a device reads each whole.
#[derive(Debug, Default)]
pub struct Judged {
    pub files: Vec<PathBuf>,
    pub refused: Vec<Refused>,
}

impl Translators {
    /// Every translator file, judged as a device reads it, each half sorted.
    /// A pack's files are judged as the pack loads, so only a widget's are read here.
    ///
    /// # Errors
    /// The directory named, when it is there but cannot be listed,
    /// or a widget's file it lists that cannot be read.
    pub fn judged(&self) -> Result<Judged, String> {
        let mut judged = Judged::default();
        for file in self.listed()? {
            let findings = match self {
                Self::Packs { .. } => Vec::new(),
                Self::Dir(_) => {
                    let bytes = std::fs::read(&file).map_err(|error| console::at(&file, error))?;
                    widget_file_findings(&self.language_of(&file), bytes)
                }
            };
            if findings.is_empty() {
                judged.files.push(file);
            } else {
                judged.refused.push((file, findings));
            }
        }
        Ok(judged)
    }

    /// Every file of the kind the directory holds, sorted.
    fn listed(&self) -> Result<Vec<PathBuf>, String> {
        let (Self::Packs { root, .. } | Self::Dir(root)) = self;
        let listing = match std::fs::read_dir(root) {
            Ok(listing) => listing,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(console::at(root, error)),
        };
        let mut files = Vec::new();
        for entry in listing {
            let path = entry.map_err(|error| console::at(root, error))?.path();
            let file = match self {
                Self::Packs { file_name, .. } => path.join(file_name),
                Self::Dir(_) if path.extension().is_some_and(|ext| ext == "json") => path,
                Self::Dir(_) => continue,
            };
            if file.is_file() {
                files.push(file);
            }
        }
        files.sort();
        Ok(files)
    }

    /// `language`'s translator file, whether or not it exists.
    #[must_use]
    pub fn file(&self, language: &str) -> PathBuf {
        match self {
            Self::Packs { root, file_name } => root.join(language).join(file_name),
            Self::Dir(dir) => dir.join(format!("{language}.json")),
        }
    }

    /// The language `translator_file` translates into, as its place names it.
    #[must_use]
    pub fn language_of(&self, translator_file: &Path) -> String {
        let name = match self {
            Self::Packs { .. } => translator_file.parent().and_then(Path::file_name),
            Self::Dir(_) => translator_file.file_stem(),
        };
        name.map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default()
    }
}

/// A surface's translator files, read once.
#[derive(Debug)]
pub struct Translations {
    pub entries: ByLanguage,
    pub refused: Vec<Refused>,
}

#[derive(Debug)]
pub struct Surface {
    pub name: String,
    /// Globs of the sources, as `formatjs extract` takes them.
    pub sources: Vec<String>,
    /// The messages of a widget's manifest, beside those of its sources.
    pub manifest: Extraction,
    pub translators: Translators,
    /// The directory of the packs a shipped widget goes out with.
    /// A translator file it lacks for one of their languages
    /// counts as one holding a null for every message.
    ///
    /// `None` for an example widget, and for a surface
    /// the packs themselves translate.
    pub ships_beside: Option<PathBuf>,
    /// The pseudo-locale's translator file for the surface,
    /// which `intl extract` writes whole.
    pub pseudo_file: PathBuf,
    /// Globs `formatjs extract` skips.
    pub ignore: Vec<String>,
    /// What brings the surface's translator files up to date.
    pub fix_command: String,
    /// The longest English of the sources whose translations a device uses.
    /// A device shows a widget's longer English as written.
    pub max_english_bytes: usize,
    /// The packs whose CLDR data holds a translator file's plurals, one `<key>/` each.
    /// A widget's files too: a device words them by its pack's plural rules.
    pub cldr_packs: PathBuf,
}

impl Surface {
    /// Every message of the surface, `extracted` being those of its sources.
    #[must_use]
    pub fn messages(&self, extracted: &Extraction) -> Extraction {
        let mut messages = self.manifest.clone();
        messages.extend(extracted.clone());
        messages
    }

    /// [`Self::messages`] split by the longest English each may have.
    /// Only a translator file's limit binds a manifest's that no source declares:
    /// codegen holds the labels a widget sends the host to the shorter one.
    #[must_use]
    pub fn limited(&self, extracted: &Extraction) -> Vec<(Extraction, usize)> {
        let mut manifest = self.manifest.clone();
        manifest.retain(|id, _| !extracted.contains_key(id));
        vec![
            (extracted.clone(), self.max_english_bytes),
            (manifest, MAX_PATTERN_BYTES_FILED),
        ]
    }

    /// The warning for a surface with nothing to translate yet.
    #[must_use]
    pub fn no_messages(&self) -> String {
        format!("{}: no messages yet", console::name(&self.name))
    }

    /// Warn of each translator file the tool passed over,
    /// as a device does not read it whole, with what the device reports.
    pub fn warn_passed_over(&self, repo: &Path, refused: &[Refused]) {
        if !refused.is_empty() {
            console::warn(&format!(
                "{}: {} translator file(s) passed over, as a device does not read them whole",
                console::name(&self.name),
                console::lit(&refused.len().to_string())
            ));
        }
        for (file, findings) in refused {
            console::details(&console::path(relative(repo, file)), findings);
        }
    }

    /// The entries of every translator file a device
    /// reads whole, and the files it does not.
    ///
    /// # Errors
    /// As [`Translators::judged`], or a translator file that cannot be read.
    pub fn translations(&self) -> Result<Translations, String> {
        let Judged { files, refused } = self.translators.judged()?;
        let entries = files
            .iter()
            .map(|file| Ok((self.translators.language_of(file), read_entries(file)?)))
            .collect::<Result<_, String>>()?;
        Ok(Translations { entries, refused })
    }

    /// The languages with a pack in [`Self::ships_beside`]
    /// and no translator file here, sorted.
    ///
    /// # Errors
    /// The directory of packs, when it cannot be listed.
    pub fn languages_without_a_file(&self) -> Result<Vec<String>, String> {
        let Some(packs) = &self.ships_beside else {
            return Ok(Vec::new());
        };
        let mut languages = Vec::new();
        for entry in std::fs::read_dir(packs).map_err(|error| console::at(packs, error))? {
            let pack = entry.map_err(|error| console::at(packs, error))?;
            let language = pack.file_name().to_string_lossy().into_owned();
            if pack.path().is_dir() && !self.translators.file(&language).exists() {
                languages.push(language);
            }
        }
        languages.sort();
        Ok(languages)
    }
}

/// The languages `language`'s pack layers over, nearest first: `zh` for `zh-SG`.
/// The device walks the same ICU4X fallback chain, over the same CLDR data,
/// and loads no `en` pack, English being the source.
#[must_use]
pub fn parents_of(language: &str) -> Vec<String> {
    let Ok(language) = Language::parse(language) else {
        return Vec::new();
    };
    let mut step = LocaleFallbacker::new()
        .for_config(LocaleFallbackConfig::default())
        .fallback_for(LanguageIdentifier::from(language).into());
    let mut chain = Vec::new();
    while !step.get().is_unknown() {
        chain.push(Language::from(step.get().into_locale().id));
        step.step();
    }
    chain
        .into_iter()
        .skip(1)
        .filter(|parent| *parent != Language::EN)
        .map(Language::tag)
        .collect()
}

/// The part of a `cargo metadata` package this reads.
#[derive(Deserialize)]
struct Package {
    name: String,
    manifest_path: PathBuf,
    dependencies: Vec<Dependency>,
    targets: Vec<Target>,
}

impl Package {
    fn dir(&self) -> &Path {
        self.manifest_path.parent().unwrap_or(Path::new(""))
    }

    fn sources(&self) -> String {
        self.dir().join("src/**/*.rs").display().to_string()
    }
}

/// The globs of the `crates`' sources, sorted.
fn sources_of(crates: &[&Package]) -> Vec<String> {
    let mut sources: Vec<String> = crates.iter().map(|package| package.sources()).collect();
    sources.sort();
    sources
}

/// The globs of the `crates`' tests, which `formatjs extract` skips.
fn test_files_of(crates: &[&Package]) -> Vec<String> {
    crates
        .iter()
        .flat_map(|package| rust_test_files(package.dir()))
        .collect()
}

#[derive(Deserialize)]
struct Dependency {
    name: String,
    kind: Option<String>,
    /// Where a path dependency's package lies.
    path: Option<PathBuf>,
}

#[derive(Deserialize)]
struct Target {
    kind: Vec<String>,
}

#[derive(Deserialize)]
struct Metadata {
    packages: Vec<Package>,
}

/// # Errors
/// Why git would not start.
pub fn git(dir: &Path, args: &[&str]) -> Result<Output, String> {
    Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .map_err(|error| console::spawn_failed("git", &error))
}

/// The checkout `start` is in: its git toplevel, else `start` itself.
/// Not derived from this binary, which the nix app runs from the store.
///
/// The toplevel is the path cargo names packages by,
/// so a path the tool builds and one cargo hands it share their root.
#[must_use]
pub fn repo_root(start: &Path) -> PathBuf {
    git(start, &["rev-parse", "--show-toplevel"])
        .ok()
        .filter(|output| output.status.success())
        .map_or_else(
            || start.to_owned(),
            |output| PathBuf::from(String::from_utf8_lossy(&output.stdout).trim()),
        )
}

/// `path` as the checkout names it, when it is inside.
#[must_use]
pub fn relative<'a>(repo: &Path, path: &'a Path) -> &'a Path {
    path.strip_prefix(repo).unwrap_or(path)
}

/// The named surfaces, or every surface when no names are given.
///
/// # Errors
/// Why `cargo metadata` failed, which the host and widget surfaces
/// are read from, or a widget manifest that does not load.
pub fn select(names: &[SurfaceName], repo: &Path) -> Result<Vec<Surface>, String> {
    let mut surfaces = Vec::new();
    for name in named(names) {
        surfaces.extend(surfaces_named(*name, repo)?);
    }
    Ok(surfaces)
}

/// `names`, or every surface's when none are given.
fn named(names: &[SurfaceName]) -> &[SurfaceName] {
    if names.is_empty() {
        SurfaceName::value_variants()
    } else {
        names
    }
}

/// The pseudo-locale files that no widget among the `surfaces` selected by `names` files.
/// Only a run over every widget can tell a stray one, so a run without them finds none.
///
/// # Errors
/// The pseudo-locale's widget directory, when it is there but cannot be listed.
pub fn stray_widget_pseudo_files(
    names: &[SurfaceName],
    repo: &Path,
    surfaces: &[Surface],
) -> Result<Vec<PathBuf>, String> {
    if !named(names).contains(&SurfaceName::Widgets) {
        return Ok(Vec::new());
    }
    let mut files = Translators::Dir(widget_pseudo_dir(repo)).listed()?;
    files.retain(|file| !surfaces.iter().any(|surface| surface.pseudo_file == *file));
    Ok(files)
}

/// The translator files of the profile packs' `widgets/` directories,
/// which no surface holds to a widget's English yet.
/// Only a run over the widgets looks for them.
///
/// # Errors
/// The packs' root or a pack's `widgets/`, when it is there but cannot be listed.
pub fn unchecked_pack_widget_files(
    names: &[SurfaceName],
    repo: &Path,
) -> Result<Vec<PathBuf>, String> {
    if !named(names).contains(&SurfaceName::Widgets) {
        return Ok(Vec::new());
    }
    let root = repo.join(PROFILE_PACKS);
    let packs = match std::fs::read_dir(&root) {
        Ok(listing) => listing,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(console::at(&root, error)),
    };
    let mut files = Vec::new();
    for pack in packs {
        let pack = pack.map_err(|error| console::at(&root, error))?.path();
        if !pack.is_dir() {
            continue;
        }
        files.extend(Translators::Dir(pack.join("widgets")).listed()?);
    }
    files.sort();
    Ok(files)
}

fn surfaces_named(name: SurfaceName, repo: &Path) -> Result<Vec<Surface>, String> {
    Ok(vec![match name {
        SurfaceName::Host => host_surface(repo, &workspace_packages(&repo.join("Cargo.toml"))?),
        SurfaceName::Widgets => return widget_surfaces(repo),
        SurfaceName::Web => Surface {
            name: "web".to_owned(),
            sources: vec![
                repo.join("frontend/src/**/*.{ts,tsx}")
                    .display()
                    .to_string(),
            ],
            manifest: Extraction::new(),
            translators: Translators::Packs {
                root: repo.join(PROFILE_PACKS),
                file_name: "web.json",
            },
            ships_beside: None,
            pseudo_file: pseudo_pack(repo).join("web.json"),
            // A spec's messages are fixtures, not copy.
            ignore: vec!["**/*.d.ts".to_owned(), "**/*.spec.{ts,tsx}".to_owned()],
            fix_command: name.fix_command(),
            max_english_bytes: MAX_PATTERN_BYTES_FILED,
            cldr_packs: repo.join(PROFILE_PACKS),
        },
    }])
}

/// The host's surface over the [`host_crates`] of the workspace's `packages`.
fn host_surface(repo: &Path, packages: &[Package]) -> Surface {
    let crates = host_crates(packages);
    Surface {
        name: "host".to_owned(),
        sources: sources_of(&crates),
        manifest: Extraction::new(),
        translators: Translators::Packs {
            root: repo.join(PROFILE_PACKS),
            file_name: "system.json",
        },
        ships_beside: None,
        pseudo_file: pseudo_pack(repo).join("system.json"),
        ignore: test_files_of(&crates),
        fix_command: SurfaceName::Host.fix_command(),
        max_english_bytes: MAX_PATTERN_BYTES_FILED,
        cldr_packs: repo.join(PROFILE_PACKS),
    }
}

/// One surface per widget of the [`WIDGET_WORKSPACES`],
/// named as its crate, with its translator files in its `lang/`
/// and the pseudo-locale's filed under its manifest's uid,
/// as a device looks it up, labelled with the crate's name.
///
/// # Errors
/// As [`workspace_packages`], a widget manifest that does not load,
/// or two widgets that [`refuse_shared`] refuses.
fn widget_surfaces(repo: &Path) -> Result<Vec<Surface>, String> {
    let mut found = Vec::new();
    for workspace in WIDGET_WORKSPACES {
        let members = workspace_packages(&repo.join(workspace).join("Cargo.toml"))?;
        found.extend(found_in(repo, &members)?);
    }
    refuse_shared(&found)?;
    let mut surfaces: Vec<Surface> = found.into_iter().map(|widget| widget.surface).collect();
    surfaces.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(surfaces)
}

/// The widgets among a workspace's `members`: those with a `manifest.json` beside their `Cargo.toml`.
///
/// # Errors
/// A widget manifest that does not load.
fn found_in(repo: &Path, members: &[Package]) -> Result<Vec<Found>, String> {
    let mut found = Vec::new();
    for widget in members {
        let manifest = widget.dir().join("manifest.json");
        if !manifest.is_file() {
            continue;
        }
        let manifest = load_manifest(&manifest)?;
        let uid = widget_uid(&manifest);
        found.push(Found {
            dir: relative(repo, widget.dir()).to_owned(),
            surface: Surface {
                manifest: manifest_messages(&manifest),
                ..widget_surface(repo, widget, members, &uid)
            },
            uid,
        });
    }
    Ok(found)
}

/// The surface of `widget`, one of the workspace's `members`,
/// whose manifest names `uid`, less that manifest's messages.
fn widget_surface(repo: &Path, widget: &Package, members: &[Package], uid: &str) -> Surface {
    let crates = widget_crates(widget, members);
    Surface {
        name: widget.name.clone(),
        sources: sources_of(&crates),
        manifest: Extraction::new(),
        translators: Translators::Dir(widget.dir().join("lang")),
        ships_beside: widget
            .dir()
            .starts_with(repo.join(SHIPPED_WIDGETS))
            .then(|| repo.join(PROFILE_PACKS)),
        pseudo_file: widget_pseudo_dir(repo).join(format!("{}.{uid}.json", widget.name)),
        ignore: test_files_of(&crates),
        fix_command: SurfaceName::Widgets.fix_command(),
        max_english_bytes: MAX_PATTERN_BYTES_SENT,
        cldr_packs: repo.join(PROFILE_PACKS),
    }
}

/// A widget as discovery found it.
struct Found {
    dir: PathBuf,
    uid: String,
    surface: Surface,
}

/// Two widgets may share neither a crate name, under which both would report,
/// nor a uid, for which a device would read neither's pseudo-locale file
/// and would give both the same pack translations.
///
/// # Errors
/// The first two widgets that share one, by their directories.
fn refuse_shared(found: &[Found]) -> Result<(), String> {
    for (index, widget) in found.iter().enumerate() {
        for other in found.iter().skip(index + 1) {
            let shared = if widget.surface.name == other.surface.name {
                format!("the crate name {}", widget.surface.name)
            } else if widget.uid == other.uid {
                format!("the uid {}", widget.uid)
            } else {
                continue;
            };
            return Err(format!(
                "{} and {} share {shared}",
                widget.dir.display(),
                other.dir.display()
            ));
        }
    }
    Ok(())
}

/// `widget` and every one of the workspace's `members`
/// it depends on, directly or through another,
/// leaving out a dependency only its tests have.
fn widget_crates<'a>(widget: &'a Package, members: &'a [Package]) -> Vec<&'a Package> {
    let mut reached = vec![widget];
    let mut next = 0;
    while let Some(&package) = reached.get(next) {
        for path in package
            .dependencies
            .iter()
            .filter(|dep| dep.kind.is_none())
            .filter_map(|dep| dep.path.as_deref())
        {
            if let Some(member) = members.iter().find(|member| member.dir() == path)
                && !reached.iter().any(|seen| seen.name == member.name)
            {
                reached.push(member);
            }
        }
        next += 1;
    }
    reached
}

/// # Errors
/// Why the manifest does not load.
fn load_manifest(path: &Path) -> Result<Manifest, String> {
    let text = std::fs::read_to_string(path).map_err(|error| console::at(path, error))?;
    text.parse().map_err(|error| console::at(path, error))
}

/// The uid in canonical form, the only one
/// a device files a widget's translations under.
fn widget_uid(manifest: &Manifest) -> String {
    manifest.uid.hyphenated().to_string()
}

/// A manifest's texts as messages, under the ids a device looks them up by.
fn manifest_messages(manifest: &Manifest) -> Extraction {
    manifest
        .texts()
        .into_iter()
        .map(|text| {
            let id = text.id();
            let extracted = Extracted {
                message: literal_pattern(&text.english),
                description: Some(text.description),
            };
            (id, extracted)
        })
        .collect()
}

/// Every member of the workspace `manifest` roots,
/// as `cargo metadata` describes it.
///
/// # Errors
/// What `cargo metadata` printed when it failed.
fn workspace_packages(manifest: &Path) -> Result<Vec<Package>, String> {
    let output = Command::new("cargo")
        .args([
            "metadata",
            "--format-version",
            "1",
            "--no-deps",
            "--offline",
            "--manifest-path",
        ])
        .arg(manifest)
        .output()
        .map_err(|error| console::spawn_failed("cargo", &error))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr)
            .trim_end()
            .to_owned());
    }
    serde_json::from_slice::<Metadata>(&output.stdout)
        .map(|metadata| metadata.packages)
        .map_err(|error| format!("cargo metadata: {error}"))
}

/// Every package that can declare host copy:
/// one with a [`MESSAGE_CRATES`] member among its normal dependencies.
///
/// A proc macro runs at build time and shows nothing on a device,
/// so it is passed over, as is a crate whose dependency is only
/// for its tests, which are fixtures, not copy.
///
/// The message crates themselves are left out, and so is this tool,
/// their own tests' messages being fixtures too.
#[must_use]
fn host_crates(packages: &[Package]) -> Vec<&Package> {
    packages
        .iter()
        .filter(|package| !MESSAGE_CRATES.contains(&package.name.as_str()))
        .filter(|package| package.name != env!("CARGO_PKG_NAME"))
        .filter(|package| {
            !package
                .targets
                .iter()
                .any(|target| target.kind.iter().any(|kind| kind == "proc-macro"))
        })
        .filter(|package| {
            package
                .dependencies
                .iter()
                .any(|dep| MESSAGE_CRATES.contains(&dep.name.as_str()) && dep.kind.is_none())
        })
        .collect()
}

/// A surface named `probe` over `root`'s `sources` glob, its packs in `root/packs`.
#[cfg(test)]
pub fn probe_surface(root: &Path, sources: &str) -> Surface {
    Surface {
        name: "probe".to_owned(),
        sources: vec![root.join(sources).display().to_string()],
        manifest: Extraction::new(),
        translators: Translators::Packs {
            root: root.join("packs"),
            file_name: "system.json",
        },
        ships_beside: None,
        pseudo_file: root.join("pseudo/system.json"),
        ignore: Vec::new(),
        fix_command: "just intl::extract probe".to_owned(),
        max_english_bytes: MAX_PATTERN_BYTES_FILED,
        cldr_packs: root.join("packs"),
    }
}

/// The probe surface as a widget that ships beside `root/packs`, where a pack
/// for each of `languages` is made, with its translator files in `root/widget/lang`.
#[cfg(test)]
pub fn probe_widget(root: &Path, languages: &[&str]) -> Surface {
    let packs = root.join("packs");
    for language in languages {
        crate::translator::write_json(&packs.join(language).join("pack.json"), &())
            .expect("BUG: a writable temporary directory");
    }
    Surface {
        translators: Translators::Dir(root.join("widget/lang")),
        ships_beside: Some(packs),
        ..probe_surface(root, "src/**/*.rs")
    }
}

/// The probe surface's translator file for `language`.
#[cfg(test)]
pub fn probe_translator_file(root: &Path, language: &str) -> PathBuf {
    probe_surface(root, "src/**/*.rs")
        .translators
        .file(language)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use bmc_widget_manifest::ManifestText;

    use super::*;

    fn package(
        root: &Path,
        name: &str,
        path: &str,
        deps: &[&str],
        kind: &str,
        dep_kind: Option<&str>,
    ) -> Package {
        Package {
            name: name.to_owned(),
            manifest_path: root.join(path).join("Cargo.toml"),
            dependencies: deps
                .iter()
                .map(|dep| Dependency {
                    name: (*dep).to_owned(),
                    kind: dep_kind.map(str::to_owned),
                    path: None,
                })
                .collect(),
            targets: vec![Target {
                kind: vec![kind.to_owned()],
            }],
        }
    }

    /// A library at `path` under `root`, depending on `deps` by path, each `(path, kind)`.
    fn member(root: &Path, path: &str, deps: &[(&str, Option<&str>)]) -> Package {
        Package {
            name: path.to_owned(),
            manifest_path: root.join(path).join("Cargo.toml"),
            dependencies: deps
                .iter()
                .map(|(dep, kind)| Dependency {
                    name: (*dep).to_owned(),
                    kind: kind.map(str::to_owned),
                    path: Some(root.join(dep)),
                })
                .collect(),
            targets: vec![Target {
                kind: vec!["lib".to_owned()],
            }],
        }
    }

    /// A widget found at `dir` under the crate `name`, its manifest naming `uid`.
    fn found(dir: &str, name: &str, uid: &str) -> Found {
        Found {
            dir: dir.into(),
            uid: uid.to_owned(),
            surface: Surface {
                name: name.to_owned(),
                ..probe_surface(Path::new("/widgets"), "src/**/*.rs")
            },
        }
    }

    #[test]
    fn two_widgets_under_one_crate_name_are_refused_by_their_directories() {
        let refused = refuse_shared(&[
            found("widgets-wasm/probe", "probe", "uid-a"),
            found("widgets-wasm/other", "other", "uid-b"),
            found("widgets-wasm-examples/probe", "probe", "uid-c"),
        ]);
        assert_eq!(
            refused,
            Err(
                "widgets-wasm/probe and widgets-wasm-examples/probe share the crate name probe"
                    .to_owned()
            )
        );
    }

    #[test]
    fn two_widgets_under_one_uid_are_refused_by_their_directories() {
        let refused = refuse_shared(&[
            found("widgets-wasm/probe", "probe", "uid-a"),
            found("widgets-wasm-examples/copy", "copy", "uid-a"),
        ]);
        assert_eq!(
            refused,
            Err("widgets-wasm/probe and widgets-wasm-examples/copy share the uid uid-a".to_owned())
        );
    }

    #[test]
    fn widgets_sharing_nothing_pass() {
        let passed = refuse_shared(&[
            found("widgets-wasm/probe", "probe", "uid-a"),
            found("widgets-wasm-examples/other", "other", "uid-b"),
        ]);
        assert_eq!(passed, Ok(()));
    }

    #[test]
    fn a_widget_surface_files_where_a_device_reads_under_the_widget_limit() {
        let repo = Path::new("/repo");
        let widgets = repo.join("widgets-wasm");
        let probe = member(&widgets, "probe", &[]);
        let surface = widget_surface(repo, &probe, std::slice::from_ref(&probe), "uid-a");
        assert_eq!(
            surface.pseudo_file,
            repo.join("assets/intl/pseudo/en-XA/widgets/probe.uid-a.json")
        );
        assert_eq!(
            surface.translators,
            Translators::Dir(widgets.join("probe/lang")),
            "the directory `intl_handle!()` embeds"
        );
        assert_eq!(surface.max_english_bytes, MAX_PATTERN_BYTES_SENT);
    }

    #[test]
    fn a_pack_calls_for_a_shipped_widgets_file_and_not_for_an_examples() {
        let repo = Path::new("/repo");
        let ships_beside = |workspace: &str| {
            let probe = member(&repo.join(workspace), "probe", &[]);
            widget_surface(repo, &probe, std::slice::from_ref(&probe), "uid-a").ships_beside
        };
        assert_eq!(ships_beside("widgets-wasm"), Some(repo.join(PROFILE_PACKS)));
        assert_eq!(ships_beside("widgets-wasm-examples"), None);
    }

    #[test]
    fn a_pseudo_locale_file_no_widget_files_is_stray_to_a_run_over_every_widget() {
        let dir = tempfile::tempdir().expect("BUG: a temporary directory");
        let repo = dir.path();
        let probe = member(&repo.join("widgets-wasm"), "probe", &[]);
        let surfaces = [widget_surface(
            repo,
            &probe,
            std::slice::from_ref(&probe),
            "uid-a",
        )];
        let stray = widget_pseudo_dir(repo).join("uid-gone.json");
        for file in [
            &surfaces[0].pseudo_file,
            &stray,
            &widget_pseudo_dir(repo).join("README.md"),
        ] {
            crate::translator::write_json(file, &crate::translator::Entries::new())
                .expect("BUG: a writable temporary directory");
        }
        let found = |names: &[SurfaceName]| {
            stray_widget_pseudo_files(names, repo, &surfaces).expect("BUG: a listable directory")
        };
        assert_eq!(found(&[SurfaceName::Widgets]), std::slice::from_ref(&stray));
        assert_eq!(found(&[]), [stray], "no names is every surface");
        assert_eq!(
            found(&[SurfaceName::Host]),
            Vec::<PathBuf>::new(),
            "a run without the widgets cannot tell"
        );
    }

    #[test]
    fn a_packs_widget_file_is_unchecked_to_a_run_over_the_widgets() {
        let dir = tempfile::tempdir().expect("BUG: a temporary directory");
        let repo = dir.path();
        let file = repo.join(PROFILE_PACKS).join("zh/widgets/probe.uid-a.json");
        crate::translator::write_json(&file, &crate::translator::Entries::new())
            .expect("BUG: a writable temporary directory");
        std::fs::write(repo.join(PROFILE_PACKS).join("README.md"), "")
            .expect("BUG: a writable temporary directory");
        let found = |names: &[SurfaceName]| {
            unchecked_pack_widget_files(names, repo).expect("BUG: listable directories")
        };
        assert_eq!(found(&[SurfaceName::Widgets]), std::slice::from_ref(&file));
        assert_eq!(found(&[]), [file], "no names is every surface");
        assert_eq!(found(&[SurfaceName::Host]), Vec::<PathBuf>::new());
    }

    #[test]
    fn a_directory_named_by_a_roundabout_path_is_its_checkouts_toplevel() {
        let dir = tempfile::tempdir().expect("BUG: a temporary directory");
        let root = dir.path();
        let init = git(root, &["init", "-q"]).expect("BUG: git on PATH");
        assert!(init.status.success(), "git init in a temporary directory");
        std::fs::create_dir(root.join("sub")).expect("BUG: a writable temporary directory");
        assert_eq!(
            repo_root(&root.join("sub/../sub")),
            std::fs::canonicalize(root).expect("BUG: the directory exists"),
            "the root cargo names packages under"
        );
    }

    #[test]
    fn only_a_member_with_a_manifest_beside_it_is_a_widget() {
        let dir = tempfile::tempdir().expect("BUG: a temporary directory");
        let repo = dir.path();
        let workspace = repo.join("widgets-wasm");
        let members = [
            member(&workspace, "", &[]),
            member(&workspace, "probe", &[("lib/data", None)]),
            member(&workspace, "lib/data", &[]),
        ];
        let uid = "550e8400-e29b-41d4-a716-446655440000";
        write_manifest(&workspace.join("probe"), uid);
        let found: Vec<(PathBuf, String)> = found_in(repo, &members)
            .expect("BUG: the fixture manifest loads")
            .into_iter()
            .map(|widget| (widget.dir, widget.uid))
            .collect();
        assert_eq!(
            found,
            [(PathBuf::from("widgets-wasm/probe"), uid.to_owned())],
            "the workspace's root package and a library are no widgets"
        );
    }

    #[test]
    fn a_widget_found_has_its_manifests_texts_for_messages() {
        let dir = tempfile::tempdir().expect("BUG: a temporary directory");
        let repo = dir.path();
        let probe = member(&repo.join("widgets-wasm"), "probe", &[]);
        write_manifest(probe.dir(), "550e8400-e29b-41d4-a716-446655440000");
        let found =
            found_in(repo, std::slice::from_ref(&probe)).expect("BUG: the fixture manifest loads");
        let filed: BTreeSet<(&str, &str)> = found[0]
            .surface
            .manifest
            .iter()
            .map(|(id, extracted)| (&**id, &*extracted.message))
            .collect();
        let manifest = load_manifest(&probe.dir().join("manifest.json"))
            .expect("BUG: the fixture manifest loads");
        let ids: Vec<String> = manifest.texts().iter().map(ManifestText::id).collect();
        assert_eq!(
            filed,
            BTreeSet::from([(&*ids[0], "Probe"), (&*ids[1], "The probe''s fixture")]),
            "plain text is filed as a pattern that says it"
        );
    }

    #[test]
    fn a_widget_uid_is_filed_in_canonical_form() {
        let uid = "550e8400-e29b-41d4-a716-446655440000";
        let dir = tempfile::tempdir().expect("BUG: a temporary directory");
        let manifest = load_manifest(&write_manifest(dir.path(), &uid.to_uppercase()))
            .expect("BUG: the fixture manifest loads");
        assert_eq!(
            widget_uid(&manifest),
            uid,
            "a device looks the uid up in lowercase only"
        );
    }

    /// A manifest the loader accepts, naming `uid`, written into `dir`.
    fn write_manifest(dir: &Path, uid: &str) -> PathBuf {
        let manifest = serde_json::json!({
            "uid": uid,
            "version": "0.1.0",
            "name": "Probe",
            "description": "The probe's fixture",
            "binary": "bin/probe",
            "supported_viewports": [{
                "type": "rectangular",
                "min_width": 317,
                "max_width": 317,
                "min_height": 238,
                "max_height": 238,
                "min_dpi": 1,
                "max_dpi": 1,
            }],
        });
        std::fs::create_dir_all(dir).expect("BUG: a writable temporary directory");
        let path = dir.join("manifest.json");
        std::fs::write(&path, manifest.to_string()).expect("BUG: a writable temporary directory");
        path
    }

    #[test]
    fn a_widget_takes_the_sources_of_the_members_it_depends_on_through_any_other() {
        let root = Path::new("/widgets");
        let members = [
            member(
                root,
                "probe",
                &[
                    ("lib/a", None),
                    ("lib/fixture", Some("dev")),
                    ("../sdk", None),
                ],
            ),
            member(root, "lib/a", &[("lib/b", None)]),
            member(root, "lib/b", &[("lib/a", None)]),
            member(root, "lib/fixture", &[]),
            member(root, "other", &[]),
        ];
        assert_eq!(
            sources_of(&widget_crates(&members[0], &members)),
            [
                "/widgets/lib/a/src/**/*.rs",
                "/widgets/lib/b/src/**/*.rs",
                "/widgets/probe/src/**/*.rs"
            ],
            "a test-only member, a member it does not use and a crate outside are left out"
        );
    }

    #[test]
    fn a_widget_surface_skips_the_tests_of_each_crate_it_reads_and_nothing_above() {
        let root = Path::new("/tests/widgets");
        let members = [
            member(root, "probe", &[("lib/a", None)]),
            member(root, "lib/a", &[]),
        ];
        let mut ignore = widget_surface(root, &members[0], &members, "uid").ignore;
        ignore.sort();
        assert_eq!(
            ignore,
            [
                "/tests/widgets/lib/a/src/**/tests.rs",
                "/tests/widgets/lib/a/src/**/tests/**",
                "/tests/widgets/probe/src/**/tests.rs",
                "/tests/widgets/probe/src/**/tests/**",
            ]
        );
    }

    #[test]
    fn the_web_surface_is_its_fix_commands_name() {
        let surfaces =
            select(&[SurfaceName::Web], Path::new("/repo")).expect("BUG: the web reads no cargo");
        let [web] = &surfaces[..] else {
            panic!("only the surface named: {surfaces:?}");
        };
        assert_eq!(web.fix_command, "just intl::extract web");
    }

    #[test]
    fn each_pack_with_the_surfaces_file_is_one_language() {
        let dir = tempfile::tempdir().expect("BUG: a temporary directory");
        let root = dir.path();
        for file in [
            probe_translator_file(root, "zh"),
            probe_translator_file(root, "cs"),
            root.join("packs/de/web.json"),
        ] {
            crate::translator::write_json(&file, &crate::translator::Entries::new())
                .expect("BUG: a writable temporary directory");
        }
        let surface = probe_surface(root, "src/**/*.rs");
        let files = surface
            .translators
            .judged()
            .expect("BUG: a listable directory")
            .files;
        let languages: Vec<String> = files
            .iter()
            .map(|file| surface.translators.language_of(file))
            .collect();
        assert_eq!(
            languages,
            ["cs", "zh"],
            "a pack without the surface's file is skipped"
        );
    }

    #[test]
    fn each_json_file_in_a_translators_directory_is_one_language() {
        let dir = tempfile::tempdir().expect("BUG: a temporary directory");
        let lang = dir.path().join("lang");
        std::fs::create_dir_all(&lang).expect("BUG: a writable temporary directory");
        for name in ["zh.json", "cs.json", "README.md"] {
            std::fs::write(lang.join(name), "{}").expect("BUG: a writable temporary directory");
        }
        let translators = Translators::Dir(lang.clone());
        let languages: Vec<String> = translators
            .judged()
            .expect("BUG: a listable directory")
            .files
            .iter()
            .map(|file| translators.language_of(file))
            .collect();
        assert_eq!(languages, ["cs", "zh"], "a file other than JSON is skipped");
        assert_eq!(translators.file("zh-SG"), lang.join("zh-SG.json"));
    }

    #[test]
    fn a_regional_pack_layers_over_each_step_of_its_fallback_chain() {
        assert_eq!(parents_of("es-MX"), ["es-419", "es"]);
    }

    #[test]
    fn a_base_language_layers_over_nothing() {
        assert_eq!(parents_of("zh"), Vec::<String>::new());
    }

    #[test]
    fn a_pack_naming_no_language_layers_over_nothing() {
        for name in ["und", "UND", "und-x-foo", "und-u-ca-buddhist", "und-fonipa"] {
            assert_eq!(parents_of(name), Vec::<String>::new(), "{name}");
        }
    }

    #[test]
    fn no_pack_layers_over_english() {
        assert_eq!(
            parents_of("en-GB"),
            ["en-001"],
            "English is the source, not a pack"
        );
    }

    #[test]
    fn a_packs_directory_that_cannot_be_listed_is_named() {
        let dir = tempfile::tempdir().expect("BUG: a temporary directory");
        let packs = dir.path().join("packs");
        std::fs::write(&packs, "").expect("BUG: a writable temporary directory");
        let refused = probe_surface(dir.path(), "src/**/*.rs")
            .translators
            .judged();
        assert!(
            refused.as_ref().is_err_and(|error| error.contains("packs")),
            "{refused:?}"
        );
    }

    #[test]
    fn the_host_sources_are_the_crates_that_can_declare_copy() {
        let root = Path::new("/repo");
        let packages = [
            package(
                root,
                "bmc-field-schema",
                "bmc-field-schema",
                &["anyhow", "bmc-intl-message"],
                "lib",
                None,
            ),
            package(root, "bmc", "bmc", &["bmc-intl"], "lib", None),
            package(
                root,
                "bmc-overlay-probe",
                "system-overlays/bmc-overlay-probe",
                &["bmc-intl"],
                "lib",
                None,
            ),
            package(
                root,
                "bmc-render-macros",
                "bmc-render/macros",
                &["bmc-intl"],
                "proc-macro",
                None,
            ),
            package(
                root,
                "bmc-intl",
                "bmc-intl/core",
                &["bmc-intl-message"],
                "lib",
                None,
            ),
            package(
                root,
                env!("CARGO_PKG_NAME"),
                "bmc-intl/tools",
                &["bmc-intl-message"],
                "bin",
                None,
            ),
            package(root, "bmc-audio", "bmc-audio", &["anyhow"], "lib", None),
            package(
                root,
                "bmc-scheduler",
                "bmc-scheduler",
                &["bmc-intl"],
                "lib",
                Some("dev"),
            ),
        ];
        assert_eq!(
            sources_of(&host_crates(&packages)),
            [
                "/repo/bmc-field-schema/src/**/*.rs",
                "/repo/bmc/src/**/*.rs",
                "/repo/system-overlays/bmc-overlay-probe/src/**/*.rs",
            ]
        );
    }

    #[test]
    fn the_host_surface_skips_the_tests_of_each_crate_it_reads_and_nothing_above() {
        let root = Path::new("/tests/repo");
        let packages = [
            package(root, "bmc", "bmc", &["bmc-intl"], "lib", None),
            package(root, "bmc-audio", "bmc-audio", &["anyhow"], "lib", None),
        ];
        assert_eq!(
            host_surface(root, &packages).ignore,
            [
                "/tests/repo/bmc/src/**/tests.rs",
                "/tests/repo/bmc/src/**/tests/**"
            ]
        );
    }
}
