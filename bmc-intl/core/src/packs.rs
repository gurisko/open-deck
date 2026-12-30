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

//! Language packs read from directories at run time.
//!
//! A root holds `<lang>/` directories. Each must bring the ICU4X blob `cldr.postcard`
//! with `cldr.markers`, the ICU4X data markers it holds, and may bring:
//! the translator files `system.json`, `web.json` and `widgets/<label>.<uid>.json`;
//! the unit patterns `units.postcard`, without which unit counts read as English writes them;
//! the language's own name in `info.json`; and its flag as `flag.svg` and compiled as `flag.bin`.
//!
//! A later root overrides an earlier one per entry.
//! A regional pack's translations layer over its parent's the same way:
//! `zh-SG` brings only what differs from `zh`, and its entry wins over its parent's from any root.
//! Its CLDR data, unit patterns, name and flags are its own.
//!
//! A pack's facts — its name, `info.json` and flags — are read up front, the rest on first use.
//! A file or entry that does not parse is left out and reported, never fatal.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use bmc_intl_pattern::{PluralCategories, missing_plural_branches};
use bmc_shared_utils::asset::is_lfs_pointer;
use bmc_ui::svg::{compiled_svg_len, svg_viewbox};
use formatjs_icu_messageformat_parser::MessageFormatElement;
use formatjs_intl::Messages;
use icu_locale::LocaleExpander;
use icu_locale_core::LanguageIdentifier;
use icu_locale_core::subtags::{Script, script};
use icu_provider_blob::BlobDataProvider;

use crate::widget::TranslatorFile;
use crate::{Data, Language, units};

/// Where the repository keeps its packs, relative to its root.
pub const INTL_DIR: &str = "assets/intl";

/// The root under [`INTL_DIR`] holding the profile's packs.
pub const PROFILE_DIR: &str = "profile-languages";

/// The root under [`INTL_DIR`] holding the en-XA pseudo-locale's pack.
pub const PSEUDO_DIR: &str = "pseudo";

/// The root of the profile's packs in the checkout at `repo`,
/// one `<key>/` directory per language.
#[must_use]
pub fn profile_root(repo: &Path) -> PathBuf {
    repo.join(INTL_DIR).join(PROFILE_DIR)
}

/// The root of the pseudo-locale's pack in the checkout at `repo`.
#[must_use]
pub fn pseudo_root(repo: &Path) -> PathBuf {
    repo.join(INTL_DIR).join(PSEUDO_DIR)
}

/// Colon-separated roots, read in order; unset, [`DEFAULT_ROOTS`].
pub const ROOTS_VAR: &str = "BMC_LANGUAGES_PATH";

/// On the data partition, so dropped-in packs never press on the overlay.
pub const LOCAL_ROOT: &str = "/mnt/data/bmc/languages";

pub const DEFAULT_ROOTS: [&str; 2] = ["/run/current-profile/languages", LOCAL_ROOT];

pub const MAX_FLAG_BYTES: u64 = 65_536;

/// The longest translator file of a widget's that is parsed:
/// ten times the largest translator file that ships.
pub const MAX_TRANSLATOR_FILE_BYTES: usize = 1_048_576;

/// A pack's ICU4X blob.
pub const CLDR_FILE: &str = "cldr.postcard";

/// Beside a blob, the names of the ICU4X data markers it holds, one a line.
const MARKERS_FILE: &str = "cldr.markers";

/// The base blob's markers, every one of which a pack's blob must hold too:
/// root's data would stand in unnoticed for one it lacks.
/// That includes the few alike in every language, such as `CaseMapV1`,
/// though the base blob always answers those.
pub(crate) const MARKERS: &str = include_str!("../../../assets/intl/cldr.markers");

#[must_use]
pub fn roots() -> Vec<PathBuf> {
    std::env::var_os(ROOTS_VAR).map_or_else(
        || DEFAULT_ROOTS.iter().map(PathBuf::from).collect(),
        |roots| std::env::split_paths(&roots).collect(),
    )
}

/// What a load accepted, refused and skipped.
#[derive(Clone, Debug, Default)]
pub struct LoadReport {
    /// Beyond English.
    pub languages: Vec<Language>,
    pub refused: Vec<(Language, String)>,
    pub skipped: Vec<String>,
    /// Translations the runtime would not parse.
    pub invalid: Vec<String>,
    /// Translations kept, though short of a plural branch their language needs:
    /// the numbers of a missing category read in the `other` form.
    pub incomplete: Vec<String>,
}

impl LoadReport {
    #[must_use]
    pub fn is_clean(&self) -> bool {
        self.refused.is_empty()
            && self.skipped.is_empty()
            && self.invalid.is_empty()
            && self.incomplete.is_empty()
    }

    fn skip(&mut self, path: &Path, why: impl fmt::Display) {
        self.skipped.push(format!("{}: {why}", path.display()));
    }

    /// A parent pack's findings come again with every pack layered over it; each is kept once.
    pub(crate) fn extend(&mut self, other: &Self) {
        fn once<T: Clone + PartialEq>(into: &mut Vec<T>, from: &[T]) {
            for item in from {
                if !into.contains(item) {
                    into.push(item.clone());
                }
            }
        }
        once(&mut self.languages, &other.languages);
        once(&mut self.refused, &other.refused);
        once(&mut self.skipped, &other.skipped);
        once(&mut self.invalid, &other.invalid);
        once(&mut self.incomplete, &other.incomplete);
    }
}

impl fmt::Display for LoadReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let languages = crate::BUILT_IN_ENGLISHES
            .iter()
            .map(|english| english.language)
            .chain(self.languages.iter().copied())
            .map(|language| language.to_string())
            .collect::<Vec<_>>();
        write!(f, "languages: {}", languages.join(", "))?;
        for (language, reason) in &self.refused {
            write!(f, "\nrefused {language}: {reason}")?;
        }
        for line in &self.skipped {
            write!(f, "\nskipped {line}")?;
        }
        for line in &self.invalid {
            write!(f, "\ninvalid {line}")?;
        }
        for line in &self.incomplete {
            write!(f, "\nincomplete {line}")?;
        }
        Ok(())
    }
}

/// A pack's `info.json`.
#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize)]
pub struct LanguageInfo {
    /// `Čeština`, `简体中文`.
    #[serde(rename = "name")]
    pub native_name: String,
    /// `ltr` when omitted, even over an earlier root's: a later `info.json` replaces it whole.
    #[serde(rename = "direction", default)]
    pub text_direction: TextDirection,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TextDirection {
    #[default]
    Ltr,
    Rtl,
}

/// The scripts the shipped fonts draw; Han only as Simplified Chinese writes it.
const DRAWN_SCRIPTS: [Script; 4] = [
    script!("Latn"),
    script!("Grek"),
    script!("Cyrl"),
    script!("Hans"),
];

/// The script CLDR expects `language` in, or the one its tag names.
/// Neither, for a tag of the right shape that is no language CLDR knows.
fn likely_script(language: Language) -> Option<Script> {
    static EXPANDER: LazyLock<LocaleExpander> = LazyLock::new(|| Data::builtin().expander());
    let mut identifier = LanguageIdentifier::from(language);
    EXPANDER.maximize(&mut identifier);
    identifier.script
}

/// Text in a script the fonts lack draws as boxes.
fn script_refusal(language: Language) -> Option<String> {
    match likely_script(language) {
        Some(script) if DRAWN_SCRIPTS.contains(&script) => None,
        Some(script) => Some(format!(
            "written in {script}, which the device's fonts do not draw"
        )),
        None => Some("its script is unknown; name the pack with one, such as `xx-Latn`".to_owned()),
    }
}

/// What packs say of themselves without opening their translations or CLDR data.
#[derive(Default)]
pub(crate) struct Facts {
    /// In root order.
    pub(crate) dirs: BTreeMap<Language, Vec<PathBuf>>,
    /// As `dirs` before any refusal: a refused pack still lends its text to those layered over it.
    pub(crate) text_dirs: BTreeMap<Language, Vec<PathBuf>>,
    /// Directories whose blob is not known to hold all the data
    /// this BMC application reads, passed over as CLDR data.
    pub(crate) stale_blobs: BTreeSet<PathBuf>,
    pub(crate) presentation: Presentation,
}

#[derive(Default)]
pub(crate) struct Presentation {
    pub(crate) info: BTreeMap<Language, LanguageInfo>,
    pub(crate) flags_svg: BTreeMap<Language, PathBuf>,
    pub(crate) flags_bin: BTreeMap<Language, PathBuf>,
}

impl Presentation {
    pub(crate) fn remove(&mut self, language: Language) {
        self.info.remove(&language);
        self.flags_svg.remove(&language);
        self.flags_bin.remove(&language);
    }
}

/// What a pack brings beyond its facts.
#[derive(Default)]
pub(crate) struct Contents {
    pub(crate) system: Messages,
    pub(crate) web: Option<Messages>,
    pub(crate) widgets: BTreeMap<String, Messages>,
    /// The `web.json` and `widgets/` files its own directories bring, not its layers.
    pub(crate) own_files: BTreeSet<String>,
}

/// The CLDR data a pack's own directories bring.
#[derive(Default)]
pub(crate) struct Cldr {
    pub(crate) blob: Option<BlobDataProvider>,
    pub(crate) units: Option<units::Loaded>,
}

/// The plural categories of the language a pack words its copy in,
/// which every translation it holds is formatted by.
#[derive(Clone, Debug)]
pub(crate) struct PluralCheck {
    language: Language,
    categories: PluralCategories,
}

impl PluralCheck {
    /// `language`'s categories in `data`, which the pack formats by;
    /// none where its rules do not load, which is reported.
    pub(crate) fn of(language: Language, data: &Data, report: &mut LoadReport) -> Option<Self> {
        data.plural_categories(language)
            .map_err(|error| {
                report.skipped.push(format!(
                    "{language}: its plural rules do not load, so its plurals go unchecked: {error}"
                ));
            })
            .ok()
            .map(|categories| Self {
                language,
                categories,
            })
    }

    /// For the files of `language`'s pack, named for it,
    /// so a parent's file layered beneath a regional pack is reported once by both loads:
    /// CLDR gives a regional variant its parent's plural categories.
    fn for_pack(&self, language: Language) -> Self {
        Self {
            language,
            categories: self.categories.clone(),
        }
    }

    /// Each plural of `parsed` short of a branch the language needs.
    fn missing(&self, parsed: &[MessageFormatElement]) -> Option<String> {
        missing_plural_branches(parsed, &self.categories, self.language)
    }
}

pub(crate) fn read(roots: &[PathBuf], report: &mut LoadReport) -> Facts {
    let mut found = Facts::default();
    for root in roots {
        for dir in sorted_entries(root, report)
            .into_iter()
            .filter(|path| path.is_dir())
        {
            read_language(&dir, &mut found, report);
        }
    }
    found.text_dirs = found.dirs.clone();
    // Judged on the `info.json` in effect after every root.
    let right_to_left: Vec<Language> = found
        .presentation
        .info
        .iter()
        .filter(|(_, info)| info.text_direction == TextDirection::Rtl)
        .map(|(language, _)| *language)
        .collect();
    for language in right_to_left {
        found.dirs.remove(&language);
        found.presentation.remove(language);
        report.refused.push((
            language,
            "written right to left, which the device does not lay out yet".to_owned(),
        ));
    }
    // A pack brings its own CLDR data: none falls back to another's, the base blob's included.
    let without_cldr: Vec<Language> = found
        .dirs
        .iter()
        .filter(|(_, dirs)| !dirs.iter().any(|dir| dir.join(CLDR_FILE).is_file()))
        .map(|(language, _)| *language)
        .collect();
    for language in without_cldr {
        found.dirs.remove(&language);
        found.presentation.remove(language);
        report.refused.push((
            language,
            format!("no `{CLDR_FILE}` in any of its directories; a pack brings its own CLDR data"),
        ));
    }
    // A stale blob is passed over, as one that does not open is.
    // A pack whose every blob is stale has no CLDR data to format with.
    let mut stale_only = Vec::new();
    for (language, dirs) in &found.dirs {
        let (mut current, mut stale) = (false, Vec::new());
        for dir in dirs.iter().filter(|dir| dir.join(CLDR_FILE).is_file()) {
            match holds_every_marker(dir) {
                Ok(()) => current = true,
                Err(wrong) => {
                    stale.push((dir.join(CLDR_FILE), wrong));
                    found.stale_blobs.insert(dir.clone());
                }
            }
        }
        if current {
            for blob in stale {
                report.skipped.push(stale_reason(*language, &[blob]));
            }
        } else if !stale.is_empty() {
            stale_only.push((*language, stale_reason(*language, &stale)));
        }
    }
    for (language, reason) in stale_only {
        found.dirs.remove(&language);
        found.presentation.remove(language);
        report.refused.push((language, reason));
    }
    found
}

/// Whether the blob in `dir` holds all of [`MARKERS`], or what is wrong with its `cldr.markers`.
fn holds_every_marker(dir: &Path) -> Result<(), String> {
    let text = std::fs::read_to_string(dir.join(MARKERS_FILE)).map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            format!("it has no `{MARKERS_FILE}`")
        } else {
            format!("its `{MARKERS_FILE}` is unreadable: {error}")
        }
    })?;
    let held: BTreeSet<&str> = text.lines().collect();
    let mut missing = MARKERS.lines().filter(|marker| !held.contains(marker));
    let Some(first) = missing.next() else {
        return Ok(());
    };
    Err(match missing.count() {
        0 => format!("its `{MARKERS_FILE}` lacks {first}"),
        more => format!("its `{MARKERS_FILE}` lacks {first} and {more} more"),
    })
}

/// `language`'s stale blobs with what is wrong with each, and how to re-cut them.
fn stale_reason(language: Language, blobs: &[(PathBuf, String)]) -> String {
    // The pseudo-locale's data is a copy of English's, never cut for `en-XA` itself.
    let recut = if language == Language::EN_XA {
        "`just intl::cldr-data`"
    } else {
        "`just intl::pack-data <dir>`"
    };
    let stale = match blobs {
        [(path, wrong)] => format!("{}: {wrong}", path.display()),
        _ => blobs
            .iter()
            .map(|(path, wrong)| format!("{} ({wrong})", path.display()))
            .collect::<Vec<_>>()
            .join(" and "),
    };
    format!(
        "{stale}; a pack's `{MARKERS_FILE}` must name all the CLDR data this BMC application reads, \
         so re-cut the pack with {recut} in a checkout of this application's release",
    )
}

fn read_language(dir: &Path, found: &mut Facts, report: &mut LoadReport) {
    let name = dir
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let key = match pack_language_named(&name, script_refusal) {
        Ok(key) => key,
        Err(Unnamed::Refused(key, reason)) => {
            if !report.refused.iter().any(|(refused, _)| *refused == key) {
                report.refused.push((key, reason));
            }
            return;
        }
        Err(unnamed) => {
            report.skip(dir, unnamed.worded("English is the code's own", ""));
            return;
        }
    };
    found.dirs.entry(key).or_default().push(dir.to_path_buf());
    let shown = &mut found.presentation;
    if let Some(flag) = flag_file(dir.join("flag.svg"), report) {
        shown.flags_svg.insert(key, flag);
    }
    if let Some(flag) =
        flag_file(dir.join("flag.bin"), report).filter(|flag| is_compiled_flag(flag, report))
    {
        shown.flags_bin.insert(key, flag);
    }
    if let Some(info) = read_info(&dir.join("info.json"), report) {
        shown.info.insert(key, info);
    }
}

/// The CLDR data of a pack's `dirs`,
/// less the blobs the facts judged stale.
pub(crate) fn read_cldr(
    dirs: &[PathBuf],
    stale_blobs: &BTreeSet<PathBuf>,
    report: &mut LoadReport,
) -> Cldr {
    let mut cldr = Cldr::default();
    for dir in dirs {
        if !stale_blobs.contains(dir)
            && let Some(blob) = read_blob(&dir.join(CLDR_FILE), report)
        {
            cldr.blob = Some(blob);
        }
        if let Some(units) = read_units(&dir.join(units::FILE), report) {
            cldr.units = Some(units);
        }
    }
    cldr
}

/// The translations of `language`'s pack in `dirs`,
/// over those of the packs `layers` names beneath it.
///
/// Every translation is held to `plurals`, the pack's own categories,
/// a parent's layered beneath included, as the pack formats them all.
pub(crate) fn read_contents(
    language: Language,
    layers: &[(Language, PathBuf)],
    dirs: &[PathBuf],
    plurals: Option<&PluralCheck>,
    report: &mut LoadReport,
) -> Contents {
    let mut contents = Contents::default();
    let beneath = layers.iter().map(|(pack, dir)| (*pack, dir, false));
    let its_own = dirs.iter().map(|dir| (language, dir, true));
    for (pack, dir, own) in beneath.chain(its_own) {
        let plurals = plurals.map(|plurals| plurals.for_pack(pack));
        let read_translations = |path: &Path, report: &mut LoadReport| {
            read_translations(path, plurals.as_ref(), report)
        };
        if let Some(messages) = read_translations(&dir.join("system.json"), report) {
            contents.system.extend(messages);
        }
        if let Some(messages) = read_translations(&dir.join("web.json"), report) {
            contents.web.get_or_insert_default().extend(messages);
            if own {
                contents.own_files.insert("web.json".to_owned());
            }
        }
        for (uid, file) in widget_files(&dir.join("widgets"), report) {
            if let Some(messages) = read_translations(&file, report) {
                if own && let Some(name) = file.file_name() {
                    contents
                        .own_files
                        .insert(format!("widgets/{}", name.to_string_lossy()));
                }
                contents.widgets.entry(uid).or_default().extend(messages);
            }
        }
    }
    contents
}

/// A pack's widget translator files in `dir`, by the canonical uid each is filed under.
///
/// A file is named `<label>.<uid>.json` or `<uid>.json`:
/// the label sorts the files by widget and means nothing to the device.
/// No file is read for a uid two of them claim.
fn widget_files(dir: &Path, report: &mut LoadReport) -> BTreeMap<String, PathBuf> {
    let mut claims = Vec::new();
    for file in sorted_entries(dir, report)
        .into_iter()
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
    {
        let stem = file
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_default();
        let (label, uid) = match stem.rsplit_once('.') {
            Some((label, uid)) => (Some(label), uid),
            None => (None, stem.as_str()),
        };
        // A widget is asked for by its canonical uid,
        // so a file spelt otherwise is never found.
        match uuid::Uuid::parse_str(uid) {
            Ok(canonical) if canonical.to_string() == uid => {
                claims.push((canonical.to_string(), file));
            }
            Ok(canonical) => {
                let respelt = label.map_or_else(
                    || canonical.to_string(),
                    |label| format!("{label}.{canonical}"),
                );
                report.skip(&file, format_args!("name it `{respelt}.json`"));
            }
            Err(error) => report.skip(&file, format_args!("not a widget uid: {error}")),
        }
    }
    one_file_each(claims, |files| {
        for file in &files {
            report.skip(
                file,
                "more than one file for its widget, so none of them is read",
            );
        }
    })
}

/// Each key of `claims` with its one file.
///
/// The files of a key claimed more than once go to `refuse`
/// together, and none of them is kept: which one was meant
/// is not ours to pick, and the order they come in is an accident.
fn one_file_each<K: Ord, F>(
    claims: impl IntoIterator<Item = (K, F)>,
    mut refuse: impl FnMut(Vec<F>),
) -> BTreeMap<K, F> {
    let mut claimed: BTreeMap<K, Vec<F>> = BTreeMap::new();
    for (key, file) in claims {
        claimed.entry(key).or_default().push(file);
    }
    claimed
        .into_iter()
        .filter_map(|(key, files)| match <[F; 1]>::try_from(files) {
            Ok([file]) => Some((key, file)),
            Err(files) => {
                refuse(files);
                None
            }
        })
        .collect()
}

/// What a device makes of a widget's translator file,
/// each finding as the load report words it.
///
/// One short of a plural branch is taken, judged by no pack's categories.
#[derive(Debug)]
pub enum WidgetFileFindings {
    /// The file is left unread, for these reasons.
    Refused(Vec<String>),
    /// The file is read: `translations` are what a device takes from it.
    /// It leaves out the entries `skipped` names, which it cannot read as entries,
    /// and those `invalid` names, whose translation it refuses.
    Read {
        translations: Messages,
        skipped: Vec<String>,
        invalid: Vec<String>,
    },
}

impl WidgetFileFindings {
    /// Whether a device takes every entry of the file.
    #[must_use]
    pub fn is_read_in_full(&self) -> bool {
        matches!(self, Self::Read { skipped, invalid, .. } if skipped.is_empty() && invalid.is_empty())
    }
}

/// What a device reports, reading a widget's translator `file` alone.
#[must_use]
pub fn widget_file_findings(file: &TranslatorFile) -> WidgetFileFindings {
    let path = widget_file_path(&file.language);
    let mut report = LoadReport::default();
    let read = widget_file_language(&file.language)
        .map_err(|why| report.skip(&path, why))
        .ok()
        .and_then(|_| widget_file_text(&path, file, &mut report))
        .and_then(|text| parse_translations(&path, &text, None, &mut report));
    match read {
        Some(translations) => WidgetFileFindings::Read {
            translations,
            skipped: report.skipped,
            invalid: report.invalid,
        },
        None => WidgetFileFindings::Refused(report.skipped),
    }
}

/// Where a package holds its translator file `name`,
/// as the load report names it.
fn widget_file_path(name: &str) -> PathBuf {
    // Written out, where joining would let a language
    // that opens with a slash stand for the whole path.
    PathBuf::from(format!("lang/{name}.json"))
}

/// The language a widget's `lang/<name>.json` translates into,
/// spelt as a pack's directory is.
///
/// # Errors
/// Why a device leaves the file unread.
pub fn widget_file_language(name: &str) -> Result<Language, String> {
    let refusal = |key: Language| {
        if key == Language::EN_XA {
            Some(
                "the pseudo-locale's catalog is the pseudo pack's, written by `intl extract`"
                    .to_owned(),
            )
        } else if likely_script(key).is_none() {
            // A country's code where a language's is due: `cn.json`, `jp.json`.
            Some("names no language CLDR knows".to_owned())
        } else {
            None
        }
    };
    pack_language_named(name, refusal)
        .map_err(|unnamed| unnamed.worded("English is the widget's own", ".json"))
}

/// Why a pack's directory or a widget's translator file goes unread by its name.
enum Unnamed {
    NotATag(String),
    /// A built-in English, which a pack would list twice;
    /// another region's English is a pack like any.
    English,
    /// `und`, which ends every fallback chain:
    /// its catalog would answer any language without a pack.
    NoLanguage,
    /// The caller's own refusal of the language.
    Refused(Language, String),
    /// Accepted, but spelt otherwise: a second spelling would file a second catalog nothing reads.
    Respell(Language),
}

impl Unnamed {
    /// Worded for a load report, `english` saying whose own English is,
    /// and a respelling given with the name's `extension`.
    fn worded(self, english: &str, extension: &str) -> String {
        match self {
            Self::NotATag(error) => format!("not a BCP-47 tag: {error}"),
            Self::English => english.to_owned(),
            Self::NoLanguage => "names no language".to_owned(),
            Self::Refused(_, reason) => reason,
            Self::Respell(key) => format!("name it `{key}{extension}`"),
        }
    }
}

/// The pack language `name` spells, as a pack's directory or a widget's translator file is named.
/// `refusal` gives the caller's own reason to refuse it.
///
/// A respelling is asked for last, so a name is told to change only to one that would be read.
fn pack_language_named(
    name: &str,
    refusal: impl FnOnce(Language) -> Option<String>,
) -> Result<Language, Unnamed> {
    let key = Language::parse(name)
        .map(crate::pack_language)
        .map_err(|error| Unnamed::NotATag(error.to_string()))?;
    if key == Language::EN || crate::built_in_english(key).is_some() {
        return Err(Unnamed::English);
    }
    if LanguageIdentifier::from(key).language.is_unknown() {
        return Err(Unnamed::NoLanguage);
    }
    if let Some(reason) = refusal(key) {
        return Err(Unnamed::Refused(key, reason));
    }
    if key.tag() != name {
        return Err(Unnamed::Respell(key));
    }
    Ok(key)
}

/// What a widget package's `files` translate
/// for `chain`, a fallback chain nearest first.
///
/// A file's language is spelt as a pack's directory is,
/// and a nearer language's entry wins.
///
/// A file whose language is spelt otherwise is reported whichever chain is asked for.
/// Every finding names a file as the widget's source does: `lang/<language>.json`.
/// Every file read is held to `plurals`, those of the pack the device words the widget with.
pub(crate) fn read_widget_package(
    files: &[TranslatorFile],
    chain: &[Language],
    plurals: Option<&PluralCheck>,
    report: &mut LoadReport,
) -> Messages {
    let mut claims = Vec::new();
    for file in files {
        let path = widget_file_path(&file.language);
        match widget_file_language(&file.language) {
            Err(why) => report.skip(&path, why),
            Ok(key) => claims.push((key, (path, file))),
        }
    }
    // Every file of a language bears the same name, so it is named once.
    let read = one_file_each(claims, |files: Vec<(PathBuf, _)>| {
        if let Some((path, _)) = files.first() {
            report.skip(
                path,
                "more than one file for its language, so none of them is read",
            );
        }
    });
    let mut messages = Messages::new();
    for (path, file) in chain.iter().rev().filter_map(|step| read.get(step)) {
        let translated = widget_file_text(path, file, report)
            .and_then(|text| parse_translations(path, &text, plurals, report));
        if let Some(translated) = translated {
            messages.extend(translated);
        }
    }
    messages
}

/// Nothing when there is no such directory; a listing that fails otherwise is reported.
fn sorted_entries(dir: &Path, report: &mut LoadReport) -> Vec<PathBuf> {
    let listing = match std::fs::read_dir(dir) {
        Ok(listing) => listing,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Vec::new(),
        Err(error) => {
            report.skip(dir, format_args!("unreadable: {error}"));
            return Vec::new();
        }
    };
    let mut paths = Vec::new();
    for entry in listing {
        match entry {
            Ok(entry) => paths.push(entry.path()),
            Err(error) => report.skip(dir, format_args!("unreadable: {error}")),
        }
    }
    paths.sort();
    paths
}

/// The text of a widget's translator file, where its reader
/// gave no more than [`MAX_TRANSLATOR_FILE_BYTES`].
///
/// `None` where its holder cannot give it, it is longer
/// than that or it is not UTF-8, each of which is reported.
fn widget_file_text(path: &Path, file: &TranslatorFile, report: &mut LoadReport) -> Option<String> {
    let bytes = (file.read)()
        .map_err(|why| report.skip(path, format_args!("unreadable: {why}")))
        .ok()?;
    // Its length is judged before its text, so that a file too long
    // is named for its length and none of it is checked for UTF-8.
    if bytes.len() > MAX_TRANSLATOR_FILE_BYTES {
        report.skip(
            path,
            format_args!(
                "{} bytes, past the {MAX_TRANSLATOR_FILE_BYTES} a translator file may have",
                bytes.len()
            ),
        );
        return None;
    }
    String::from_utf8(bytes)
        .map_err(|error| report.skip(path, format_args!("unreadable: {error}")))
        .ok()
}

/// `None` when there is no such file, or it cannot be read, which is reported.
fn read_bytes(path: &Path, report: &mut LoadReport) -> Option<Vec<u8>> {
    match std::fs::read(path) {
        Ok(bytes) => Some(bytes),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => {
            report.skip(path, format_args!("unreadable: {error}"));
            None
        }
    }
}

fn read_text(path: &Path, report: &mut LoadReport) -> Option<String> {
    String::from_utf8(read_bytes(path, report)?)
        .map_err(|error| report.skip(path, format_args!("unreadable: {error}")))
        .ok()
}

fn read_info(path: &Path, report: &mut LoadReport) -> Option<LanguageInfo> {
    serde_json::from_str(&read_text(path, report)?)
        .map_err(|error| report.skip(path, format_args!("not a pack's info: {error}")))
        .ok()
}

fn flag_file(path: PathBuf, report: &mut LoadReport) -> Option<PathBuf> {
    let meta = std::fs::metadata(&path)
        .ok()
        .filter(std::fs::Metadata::is_file)?;
    if meta.len() > MAX_FLAG_BYTES {
        report.skip(
            &path,
            format_args!(
                "{} bytes, past the {MAX_FLAG_BYTES} a flag may have",
                meta.len()
            ),
        );
        return None;
    }
    Some(path)
}

/// Why a file checked out as its git-lfs pointer is passed over.
pub const LFS_POINTER: &str = "a git-lfs pointer, not the file; run `git lfs pull`";

/// Whole and with a drawable viewBox; what its paths draw is the renderer's to judge.
fn is_compiled_flag(path: &Path, report: &mut LoadReport) -> bool {
    read_parsed(path, report, "a compiled flag", |bytes| {
        if svg_viewbox(&bytes).is_none() {
            Err("no drawable viewBox")
        } else if compiled_svg_len(&bytes) == Some(bytes.len()) {
            Ok(())
        } else {
            Err("cut short, run on past its end, or an op the renderer does not know")
        }
    })
    .is_some()
}

/// `None` when there is no such file or it does not parse, so an earlier root's stands.
fn read_parsed<T, E: fmt::Display>(
    path: &Path,
    report: &mut LoadReport,
    what: &str,
    parse: impl FnOnce(Vec<u8>) -> Result<T, E>,
) -> Option<T> {
    let bytes = read_bytes(path, report)?;
    let problem = if is_lfs_pointer(&bytes) {
        LFS_POINTER.to_owned()
    } else {
        match parse(bytes) {
            Ok(parsed) => return Some(parsed),
            Err(error) => error.to_string(),
        }
    };
    report.skip(path, format_args!("not {what}: {problem}"));
    None
}

fn read_blob(path: &Path, report: &mut LoadReport) -> Option<BlobDataProvider> {
    read_parsed(path, report, "an ICU4X blob", |bytes| {
        BlobDataProvider::try_new_from_blob(bytes.into_boxed_slice())
    })
}

fn read_units(path: &Path, report: &mut LoadReport) -> Option<units::Loaded> {
    read_parsed(path, report, "a language's units", |bytes| {
        units::load(bytes.into())
    })
}

/// `id → translation`; `None` when there is no such file or it is not an object.
fn read_translations(
    path: &Path,
    plurals: Option<&PluralCheck>,
    report: &mut LoadReport,
) -> Option<Messages> {
    let text = read_text(path, report)?;
    parse_translations(path, &text, plurals, report)
}

/// `id → translation` of a translator file's `text`,
/// which the report names by `path`.
/// `None` when it is not an object.
///
/// A translation short of a branch `plurals` needs is kept and reported.
fn parse_translations(
    path: &Path,
    text: &str,
    plurals: Option<&PluralCheck>,
    report: &mut LoadReport,
) -> Option<Messages> {
    let entries: serde_json::Map<String, serde_json::Value> = serde_json::from_str(text)
        .map_err(|error| report.skip(path, format_args!("not a JSON object: {error}")))
        .ok()?;
    Some(
        entries
            .into_iter()
            .filter_map(|(id, entry)| {
                match entry.as_object().map(|entry| entry.get("translation")) {
                    None => {
                        report.skip(path, format_args!("`{id}` is not an entry object"));
                        None
                    }
                    Some(None) => {
                        report.skip(path, format_args!("`{id}` has no `translation`"));
                        None
                    }
                    // Kept, it would win its id over the translations under it.
                    Some(Some(serde_json::Value::String(translation)))
                        if translation.trim().is_empty() =>
                    {
                        report.skip(path, format_args!("`{id}` is translated as blank text"));
                        None
                    }
                    Some(Some(serde_json::Value::String(translation))) => {
                        let source = entry.get("source").and_then(serde_json::Value::as_str);
                        let named = |why| format!("{}: `{id}`: {why}", path.display());
                        let parsed = match crate::check_translation(source, translation) {
                            Ok(parsed) => parsed,
                            Err(error) => {
                                report.invalid.push(named(error));
                                return None;
                            }
                        };
                        if let Some(why) = plurals.and_then(|plurals| plurals.missing(&parsed)) {
                            report.incomplete.push(named(why));
                        }
                        Some((id, translation.clone()))
                    }
                    Some(Some(serde_json::Value::Null)) => None,
                    Some(Some(other)) => {
                        report.skip(path, format_args!("`{id}` is translated as {other}"));
                        None
                    }
                }
            })
            .collect(),
    )
}
