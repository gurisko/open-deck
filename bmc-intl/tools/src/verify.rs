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

//! `intl verify`: the gate over every surface's translator files.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use bmc_shared_utils::asset::is_lfs_pointer;
use bmc_shared_utils::language::Language;

use crate::surface::{self, Surface, SurfaceName, Translations};
use crate::{check, console, formatjs, translator};

/// A translator file as `verify` found it.
#[derive(Debug)]
pub struct Checked {
    pub file: PathBuf,
    pub language: String,
    pub untranslated: usize,
    /// How the file lags the extraction, then what its translations get wrong.
    pub problems: Vec<String>,
}

/// Fail on a surface whose translator files are stale or broken;
/// an untranslated message fails nothing.
///
/// # Errors
/// A missing tool, or an extraction or translator file that fails.
pub fn run(surfaces: &[SurfaceName], repo: &Path) -> Result<ExitCode, String> {
    formatjs::require_pinned(repo)?;
    let id_pattern = formatjs::id_pattern(repo)?;
    let mut failures = 0;
    let selected = surface::select(surfaces, repo)?;
    for surface in &selected {
        let checked = verify_surface(surface, &id_pattern)?;
        let count: usize = checked.iter().map(|file| file.problems.len()).sum();
        if checked.is_empty() {
            console::warn(&surface.no_messages());
        } else if count == 0 {
            console::ok(&summary(&surface.name, &checked));
        } else {
            console::error(&format!(
                "{}: {} problem(s)",
                console::name(&surface.name),
                console::lit(&count.to_string())
            ));
            for file in checked.iter().filter(|file| !file.problems.is_empty()) {
                console::details(
                    &console::path(surface::relative(repo, &file.file)),
                    &file.problems,
                );
            }
        }
        failures += count;
    }
    let stray = surface::stray_widget_pseudo_files(surfaces, repo, &selected)?;
    if !stray.is_empty() {
        let fix = console::command(&SurfaceName::Widgets.fix_command());
        console::error(&format!(
            "{}: {} pseudo-locale file(s) no widget files",
            console::name("widgets"),
            console::lit(&stray.len().to_string())
        ));
        for file in &stray {
            console::details(
                &console::path(surface::relative(repo, file)),
                &[format!(
                    "no widget files its pseudo-locale here; run {fix} to drop it"
                )],
            );
        }
        failures += stray.len();
    }
    let unchecked = surface::unchecked_pack_widget_files(surfaces, repo)?;
    if !unchecked.is_empty() {
        console::error(&format!(
            "{}: {} language pack widget file(s) nothing checks",
            console::name("widgets"),
            console::lit(&unchecked.len().to_string())
        ));
        for file in &unchecked {
            console::details(
                &console::path(surface::relative(repo, file)),
                &["`intl verify` does not hold a pack's widget file to the widget's English yet; \
                   translate in the widget's own `lang/` file instead"
                    .to_owned()],
            );
        }
        failures += unchecked.len();
    }
    Ok(if failures == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

/// A passing surface's line: its translator files are current,
/// and how many of its messages still wait for a translator, language by language.
#[must_use]
pub fn summary(surface: &str, checked: &[Checked]) -> String {
    let name = console::name(surface);
    if checked
        .iter()
        .all(|file| file.language == Language::EN_XA.tag())
    {
        return format!("{name}: translator files current, no language yet");
    }
    let counts: Vec<String> = checked
        .iter()
        .filter(|file| file.untranslated > 0)
        .map(|file| {
            format!(
                "{} in {}",
                console::lit(&file.untranslated.to_string()),
                console::lit(&file.language)
            )
        })
        .collect();
    if counts.is_empty() {
        format!("{name}: translator files current, everything translated")
    } else {
        format!(
            "{name}: translator files current; untranslated: {}",
            counts.join(", ")
        )
    }
}

/// Each of the surface's translator files, the pseudo-locale's last, checked against its extraction.
///
/// A file a device refuses fails for what it reports of it alone,
/// one it reads less some entries for that and its own problems.
/// The pseudo-locale's also carries the English a device will not translate.
///
/// A file missing beside [`Surface::ships_beside`] counts as one of nulls, and is no problem.
/// None for a surface with no messages, no entry in a translator file and no pseudo-locale file.
///
/// # Errors
/// The extraction's failure, a translator file that cannot be read,
/// the directory of packs, when it cannot be listed, or a pack's CLDR data,
/// when it cannot be read or its plural rules do not load.
pub fn verify_surface(surface: &Surface, id_pattern: &str) -> Result<Vec<Checked>, String> {
    let sources = formatjs::extract(surface, id_pattern)?;
    let extracted = surface.messages(&sources);
    let limited = surface.limited(&sources);
    let fix = console::command(&surface.fix_command);
    let Translations {
        entries: mut by_language,
        judged,
    } = surface.translations()?;
    let mut unread = judged.refused;
    let mut device_reports = BTreeMap::new();
    for partly in judged.partly {
        // One that does not decode here is judged
        // by what a device reports alone.
        match translator::read_entries(&partly.file) {
            Ok(entries) => {
                let language = surface.translators.language_of(&partly.file);
                by_language.insert(language.clone(), entries);
                // Its own checks name each invalid translation.
                device_reports.insert(language, partly.skipped);
            }
            Err(_) => unread.push(partly.reported()),
        }
    }
    let nothing_filed =
        by_language.values().all(translator::Entries::is_empty) && unread.is_empty();
    if extracted.is_empty() && nothing_filed && !surface.pseudo_file.exists() {
        return Ok(Vec::new());
    }
    for language in surface.languages_without_a_file()? {
        let untranslated = translator::merge(&extracted, &translator::Entries::new());
        by_language.insert(language, untranslated);
    }
    let mut checked = Vec::new();
    for (language, entries) in &by_language {
        let file = surface.translators.file(language);
        let translated = entries.values().any(translator::Entry::is_translated);
        let plurals = if translated {
            plurals_of(surface, language)?
        } else {
            None
        };
        if translated && plurals.is_none() {
            let why = if Language::parse(language).is_ok() {
                format!(
                    "no pack in {} brings CLDR data for {language}, \
                     so its plurals go unchecked until one does",
                    surface.cldr_packs.display()
                )
            } else {
                format!("`{language}` names no language, so its plurals go unchecked")
            };
            console::warn(&format!("{}: {why}", file.display()));
        }
        let skipped = device_reports.remove(language).unwrap_or_default();
        // `extract` leaves a file with skipped entries as it is.
        let sync = if skipped.is_empty() {
            format!("run {fix}")
        } else {
            format!("fix the entries a device skips, then run {fix}")
        };
        let mut problems: Vec<String> = skipped
            .iter()
            .map(|finding| format!("a device reports {finding}"))
            .collect();
        problems.extend(translator::stale_entries(&extracted, entries, &sync));
        problems.extend(translation_problems(&limited, entries, plurals.as_ref()));
        checked.push(Checked {
            file,
            language: language.clone(),
            untranslated: translator::untranslated(language, &by_language).count(),
            problems,
        });
    }
    checked.extend(unread.into_iter().map(|(file, findings)| {
        Checked {
            language: surface.translators.language_of(&file),
            problems: findings
                .iter()
                .map(|finding| format!("a device reports {finding}"))
                .collect(),
            file,
            untranslated: 0,
        }
    }));
    let pseudo = translator::read_entries(&surface.pseudo_file)?;
    let mut problems = pseudo_problems(&extracted, &limited, &pseudo, &fix);
    for (messages, max_english_bytes) in &limited {
        problems.extend(check::english(messages, *max_english_bytes));
    }
    checked.push(Checked {
        problems,
        file: surface.pseudo_file.clone(),
        language: Language::EN_XA.tag(),
        untranslated: 0,
    });
    Ok(checked)
}

/// The pseudo-locale's file checked as a pack's is, beside its lag behind the transform:
/// comparing it with the transform alone would pass a transform that breaks a message.
///
/// Its plural branches are the English's, which [`check::english`] holds to English's categories.
/// An entry respelled past what a device parses is left to `check::english` too.
fn pseudo_problems(
    extracted: &translator::Extraction,
    limited: &[(translator::Extraction, usize)],
    entries: &translator::Entries,
    fix: &str,
) -> Vec<String> {
    let mut problems = translator::stale_pseudo(extracted, entries, fix);
    let parsed: translator::Entries = entries
        .iter()
        .filter(|(id, _)| {
            extracted
                .get(*id)
                .is_none_or(|english| check::respelling_refusal(&english.message).is_none())
        })
        .map(|(id, entry)| (id.clone(), entry.clone()))
        .collect();
    problems.extend(translation_problems(limited, &parsed, None));
    problems
}

/// The plural categories of `language`, from its pack in the surface's [`Surface::cldr_packs`],
/// as a device words its translations; none where there is no such pack.
///
/// # Errors
/// A pack's CLDR data that cannot be read or whose plural rules do not load.
fn plurals_of(surface: &Surface, language: &str) -> Result<Option<check::Plurals>, String> {
    let Ok(tag) = Language::parse(language) else {
        return Ok(None);
    };
    let path = surface
        .cldr_packs
        .join(language)
        .join(bmc_intl::packs::CLDR_FILE);
    let blob = match std::fs::read(&path) {
        Ok(blob) => blob,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(console::at(&path, error)),
    };
    if is_lfs_pointer(&blob) {
        return Err(console::at(&path, bmc_intl::packs::LFS_POINTER));
    }
    let categories = bmc_intl::Data::with_pack_blob(tag, blob.into())
        .and_then(|data| data.plural_categories(tag))
        .map_err(|error| console::at(&path, error))?;
    Ok(Some(check::Plurals {
        language: language.to_owned(),
        categories,
    }))
}

/// What [`check::translations`] finds,
/// each group of messages under its own limit.
fn translation_problems(
    limited: &[(translator::Extraction, usize)],
    entries: &translator::Entries,
    plurals: Option<&check::Plurals>,
) -> Vec<String> {
    limited
        .iter()
        .flat_map(|(messages, max_english_bytes)| {
            check::translations(messages, entries, *max_english_bytes, plurals)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::translator::{Extracted, Extraction, pseudo_entries};

    #[test]
    fn a_pseudo_translation_that_drops_an_argument_is_named() {
        let extracted = Extraction::from([("aaa".to_owned(), Extracted::new("Hello {name}"))]);
        let mut entries = pseudo_entries(&extracted);
        if let Some(entry) = entries.get_mut("aaa") {
            entry.translation = Some("[Ħḗḗŀŀǿǿ]".to_owned());
        }
        let limited = [(extracted.clone(), bmc_intl_pattern::MAX_PATTERN_BYTES_FILED)];
        let problems = pseudo_problems(&extracted, &limited, &entries, "fix");
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("drops {name}")),
            "{problems:?}"
        );
    }

    #[test]
    fn english_respelled_too_long_to_parse_is_named_once_not_again_as_its_pseudo_translation() {
        let long = "x".repeat(4_096);
        let extracted = Extraction::from([("aaa".to_owned(), Extracted::new(&long))]);
        let entries = pseudo_entries(&extracted);
        let limited = [(extracted.clone(), bmc_intl_pattern::MAX_PATTERN_BYTES_FILED)];
        assert_eq!(
            pseudo_problems(&extracted, &limited, &entries, "fix"),
            Vec::<String>::new()
        );
        assert_eq!(
            check::english(&extracted, bmc_intl_pattern::MAX_PATTERN_BYTES_FILED).len(),
            1,
            "named as the English"
        );
    }

    #[test]
    fn english_short_of_a_plural_category_is_named_once_not_again_as_its_pseudo_translation() {
        let extracted = Extraction::from([(
            "aaa".to_owned(),
            Extracted::new("{n, plural, =1 {One item} other {{n} items}}"),
        )]);
        let entries = pseudo_entries(&extracted);
        let limited = [(extracted.clone(), bmc_intl_pattern::MAX_PATTERN_BYTES_FILED)];
        assert_eq!(
            pseudo_problems(&extracted, &limited, &entries, "fix"),
            Vec::<String>::new()
        );
        assert_eq!(
            check::english(&extracted, bmc_intl_pattern::MAX_PATTERN_BYTES_FILED),
            [
                "aaa: in the English, the plural on {n} lacks the `one` branch en needs \
                 (`=1` matches 1 alone and stands in for no category)"
            ],
            "named as the English"
        );
    }
}
