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

use bmc_intl::packs::WidgetFileFindings;
use bmc_intl::{Digest, Messages, TranslatorFile};
use bmc_intl_pattern::MAX_PATTERN_BYTES_FILED;
use bmc_shared_utils::language::Language;
use clap::ValueEnum;
use icu_locale::LocaleFallbacker;
use icu_locale::fallback::LocaleFallbackConfig;
use icu_locale_core::LanguageIdentifier;

use crate::console;
use crate::translator::{ByLanguage, Extraction, read_entries};

mod discovery;
#[cfg(test)]
mod tests;

pub use discovery::{
    select, select_shipped, stray_widget_pseudo_files, unchecked_pack_widget_files,
};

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
pub fn widget_file_findings(language: &str, bytes: Vec<u8>) -> WidgetFileFindings {
    let file = TranslatorFile::new(language.to_owned(), Digest::default(), move || {
        Ok(bytes.clone())
    });
    bmc_intl::packs::widget_file_findings(&file)
}

/// A translator file a device does not read in full,
/// with what it reports of it.
pub type Reported = (PathBuf, Vec<String>);

/// A translator file a device reads less some entries.
#[derive(Debug)]
pub struct Partly {
    pub file: PathBuf,
    /// The entries it does not read.
    /// Any of them keeps `extract` off the file,
    /// since some kinds are ones `extract` cannot read either.
    pub skipped: Vec<String>,
    /// The entries whose translation it refuses,
    /// which a sync keeps as written.
    pub invalid: Vec<String>,
    /// The translations it takes.
    pub taken: Messages,
}

impl Partly {
    /// Whether `extract` may sync the file
    /// without losing what it holds.
    #[must_use]
    pub fn syncs(&self) -> bool {
        self.skipped.is_empty()
    }

    /// The file, with everything a device reports of it.
    #[must_use]
    pub fn reported(&self) -> Reported {
        let findings = self.skipped.iter().chain(&self.invalid).cloned().collect();
        (self.file.clone(), findings)
    }
}

/// The translator files, parted by how much of each a device reads.
#[derive(Debug, Default)]
pub struct Judged {
    /// Read in full: a device takes every entry.
    pub files: Vec<PathBuf>,
    /// Read less some entries.
    pub partly: Vec<Partly>,
    /// Left unread.
    pub refused: Vec<Reported>,
}

impl Judged {
    /// The files a device does not read in full.
    pub fn reported(&self) -> impl Iterator<Item = Reported> + '_ {
        self.partly
            .iter()
            .map(Partly::reported)
            .chain(self.refused.iter().cloned())
    }
}

impl Translators {
    /// Every translator file, judged as a device reads it, each part sorted.
    /// A pack's files are judged as the pack loads, so only a widget's are read here.
    ///
    /// # Errors
    /// The directory named, when it is there but cannot be listed,
    /// or a widget's file it lists that cannot be read.
    pub fn judged(&self) -> Result<Judged, String> {
        let mut judged = Judged::default();
        for file in self.listed()? {
            if let Self::Packs { .. } = self {
                judged.files.push(file);
                continue;
            }
            let bytes = std::fs::read(&file).map_err(|error| console::at(&file, error))?;
            let findings = widget_file_findings(&self.language_of(&file), bytes);
            if findings.is_read_in_full() {
                judged.files.push(file);
                continue;
            }
            match findings {
                WidgetFileFindings::Read {
                    translations,
                    skipped,
                    invalid,
                } => judged.partly.push(Partly {
                    file,
                    skipped,
                    invalid,
                    taken: translations,
                }),
                WidgetFileFindings::Refused(findings) => judged.refused.push((file, findings)),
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
    /// Of the [`Judged::files`] a device reads in full.
    pub entries: ByLanguage,
    pub judged: Judged,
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

    /// Warn of each translator file a device does not
    /// read in full, with what the device reports.
    pub fn warn_not_read_in_full(&self, repo: &Path, reported: &[Reported]) {
        if !reported.is_empty() {
            console::warn(&format!(
                "{}: {} translator file(s) a device does not read in full",
                console::name(&self.name),
                console::lit(&reported.len().to_string())
            ));
        }
        for (file, findings) in reported {
            console::details(&console::path(relative(repo, file)), findings);
        }
    }

    /// The entries of every translator file a device
    /// reads in full, and the files it does not.
    ///
    /// # Errors
    /// As [`Translators::judged`], or a translator file that cannot be read.
    pub fn translations(&self) -> Result<Translations, String> {
        let judged = self.translators.judged()?;
        let entries = judged
            .files
            .iter()
            .map(|file| Ok((self.translators.language_of(file), read_entries(file)?)))
            .collect::<Result<_, String>>()?;
        Ok(Translations { entries, judged })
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
