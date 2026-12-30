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

//! Finding the surfaces, and the translator files outside them.

use std::path::{Path, PathBuf};
use std::process::Command;

use bmc_intl::packs::{profile_root, pseudo_root};
use bmc_intl_pattern::{MAX_PATTERN_BYTES_FILED, MAX_PATTERN_BYTES_SENT, literal_pattern};
use bmc_shared_utils::language::Language;
use bmc_widget_manifest::Manifest;
use clap::ValueEnum;
use serde::Deserialize;

use super::{Surface, SurfaceName, Translators, relative, rust_test_files};
use crate::console;
use crate::translator::{Extracted, Extraction};

/// The pseudo-locale's pack, whose translator files `intl extract` writes whole.
fn pseudo_pack(repo: &Path) -> PathBuf {
    pseudo_root(repo).join(Language::EN_XA.tag())
}

/// Where the pseudo-locale's pack files each widget's catalog, by uid.
pub(super) fn widget_pseudo_dir(repo: &Path) -> PathBuf {
    pseudo_pack(repo).join("widgets")
}

/// A crate that depends on one of these can declare host copy:
/// `format_message!` through the formatter, `message_descriptor!` through the lazy-message crate.
const MESSAGE_CRATES: [&str; 2] = ["bmc-intl", "bmc-intl-message"];

/// The cargo workspace of the widgets that ship.
const SHIPPED_WIDGETS: &str = "widgets-wasm";

/// The cargo workspaces whose members with a `manifest.json`
/// beside their `Cargo.toml` are widgets.
const WIDGET_WORKSPACES: [&str; 2] = [SHIPPED_WIDGETS, "widgets-wasm-examples"];

/// The part of a `cargo metadata` package this reads.
#[derive(Deserialize)]
pub(super) struct Package {
    pub(super) name: String,
    pub(super) manifest_path: PathBuf,
    pub(super) dependencies: Vec<Dependency>,
    pub(super) targets: Vec<Target>,
}

impl Package {
    pub(super) fn dir(&self) -> &Path {
        self.manifest_path.parent().unwrap_or(Path::new(""))
    }

    fn sources(&self) -> String {
        self.dir().join("src/**/*.rs").display().to_string()
    }
}

/// The globs of the `crates`' sources, sorted.
pub(super) fn sources_of(crates: &[&Package]) -> Vec<String> {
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
pub(super) struct Dependency {
    pub(super) name: String,
    pub(super) kind: Option<String>,
    /// Where a path dependency's package lies.
    pub(super) path: Option<PathBuf>,
}

#[derive(Deserialize)]
pub(super) struct Target {
    pub(super) kind: Vec<String>,
}

#[derive(Deserialize)]
struct Metadata {
    packages: Vec<Package>,
}

/// The named surfaces, or every surface when no names are given.
///
/// # Errors
/// Why `cargo metadata` failed, which the host and widget surfaces
/// are read from, or a widget manifest that does not load.
pub fn select(names: &[SurfaceName], repo: &Path) -> Result<Vec<Surface>, String> {
    select_among(names, repo, &WIDGET_WORKSPACES)
}

/// [`select`] less the example widgets,
/// which no device is sent.
///
/// # Errors
/// As [`select`].
pub fn select_shipped(names: &[SurfaceName], repo: &Path) -> Result<Vec<Surface>, String> {
    select_among(names, repo, &[SHIPPED_WIDGETS])
}

fn select_among(
    names: &[SurfaceName],
    repo: &Path,
    widget_workspaces: &[&str],
) -> Result<Vec<Surface>, String> {
    let mut surfaces = Vec::new();
    for name in named(names) {
        surfaces.extend(surfaces_named(*name, repo, widget_workspaces)?);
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
    let root = profile_root(repo);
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

fn surfaces_named(
    name: SurfaceName,
    repo: &Path,
    widget_workspaces: &[&str],
) -> Result<Vec<Surface>, String> {
    Ok(vec![match name {
        SurfaceName::Host => host_surface(repo, &workspace_packages(&repo.join("Cargo.toml"))?),
        SurfaceName::Widgets => return widget_surfaces(repo, widget_workspaces),
        SurfaceName::Web => Surface {
            name: "web".to_owned(),
            sources: vec![
                repo.join("frontend/src/**/*.{ts,tsx}")
                    .display()
                    .to_string(),
            ],
            manifest: Extraction::new(),
            translators: Translators::Packs {
                root: profile_root(repo),
                file_name: "web.json",
            },
            ships_beside: None,
            pseudo_file: pseudo_pack(repo).join("web.json"),
            // A spec's messages are fixtures, not copy.
            ignore: vec!["**/*.d.ts".to_owned(), "**/*.spec.{ts,tsx}".to_owned()],
            fix_command: name.fix_command(),
            max_english_bytes: MAX_PATTERN_BYTES_FILED,
            cldr_packs: profile_root(repo),
        },
    }])
}

/// The host's surface over the [`host_crates`] of the workspace's `packages`.
pub(super) fn host_surface(repo: &Path, packages: &[Package]) -> Surface {
    let crates = host_crates(packages);
    Surface {
        name: "host".to_owned(),
        sources: sources_of(&crates),
        manifest: Extraction::new(),
        translators: Translators::Packs {
            root: profile_root(repo),
            file_name: "system.json",
        },
        ships_beside: None,
        pseudo_file: pseudo_pack(repo).join("system.json"),
        ignore: test_files_of(&crates),
        fix_command: SurfaceName::Host.fix_command(),
        max_english_bytes: MAX_PATTERN_BYTES_FILED,
        cldr_packs: profile_root(repo),
    }
}

/// One surface per widget of the `workspaces`,
/// named as its crate, with its translator files in its `lang/`
/// and the pseudo-locale's filed under its manifest's uid,
/// as a device looks it up, labelled with the crate's name.
///
/// # Errors
/// As [`workspace_packages`], a widget manifest that does not load,
/// or two widgets that [`refuse_shared`] refuses.
fn widget_surfaces(repo: &Path, workspaces: &[&str]) -> Result<Vec<Surface>, String> {
    let mut found = Vec::new();
    for workspace in workspaces {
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
pub(super) fn found_in(repo: &Path, members: &[Package]) -> Result<Vec<Found>, String> {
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
pub(super) fn widget_surface(
    repo: &Path,
    widget: &Package,
    members: &[Package],
    uid: &str,
) -> Surface {
    let crates = widget_crates(widget, members);
    Surface {
        name: widget.name.clone(),
        sources: sources_of(&crates),
        manifest: Extraction::new(),
        translators: Translators::Dir(widget.dir().join("lang")),
        ships_beside: widget
            .dir()
            .starts_with(repo.join(SHIPPED_WIDGETS))
            .then(|| profile_root(repo)),
        pseudo_file: widget_pseudo_dir(repo).join(format!("{}.{uid}.json", widget.name)),
        ignore: test_files_of(&crates),
        fix_command: SurfaceName::Widgets.fix_command(),
        max_english_bytes: MAX_PATTERN_BYTES_SENT,
        cldr_packs: profile_root(repo),
    }
}

/// A widget as discovery found it.
pub(super) struct Found {
    pub(super) dir: PathBuf,
    pub(super) uid: String,
    pub(super) surface: Surface,
}

/// Two widgets may share neither a crate name, under which both would report,
/// nor a uid, for which a device would read neither's pseudo-locale file
/// and would give both the same pack translations.
///
/// # Errors
/// The first two widgets that share one, by their directories.
pub(super) fn refuse_shared(found: &[Found]) -> Result<(), String> {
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
pub(super) fn widget_crates<'a>(widget: &'a Package, members: &'a [Package]) -> Vec<&'a Package> {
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
pub(super) fn load_manifest(path: &Path) -> Result<Manifest, String> {
    let text = std::fs::read_to_string(path).map_err(|error| console::at(path, error))?;
    text.parse().map_err(|error| console::at(path, error))
}

/// The uid in canonical form, the only one
/// a device files a widget's translations under.
pub(super) fn widget_uid(manifest: &Manifest) -> String {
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
pub(super) fn host_crates(packages: &[Package]) -> Vec<&Package> {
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
