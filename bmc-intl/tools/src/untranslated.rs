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

//! `intl untranslated`: the messages still waiting for a translation.

use std::collections::{BTreeMap, BTreeSet};
use std::iter;
use std::path::Path;
use std::process::ExitCode;

use bmc_intl::Messages;
use bmc_intl::packs::WidgetFileFindings;

use crate::console;
use crate::surface::{self, Surface, SurfaceName, Translations, Translators, git};
use crate::translator::{self, ByLanguage, Entries};

/// The `--since` that stands for the merge request's base.
pub const MERGE_BASE: &str = "merge-base";

/// List the messages of what ships still waiting for a translation, with `since`
/// only those newly waiting since it, any of which is exit 1: the merge request's warning.
///
/// # Errors
/// A `since` that is not a commit, no merge base, or a surface that cannot be read.
pub fn run(surfaces: &[SurfaceName], since: Option<&str>, repo: &Path) -> Result<ExitCode, String> {
    let since = match since {
        Some(MERGE_BASE) => Some(merge_base(repo)?),
        other => other.map(str::to_owned),
    };
    if let Some(rev) = &since
        && !is_commit(repo, rev)
    {
        return Err(format!(
            "invalid value {} for {}: not a commit in {}",
            console::refused(rev),
            console::option("--since"),
            console::path(repo)
        ));
    }
    let mut found = 0;
    for surface in surface::select_shipped(surfaces, repo)? {
        let translations = surface.translations()?;
        let rows = waiting(
            &surface,
            &translations,
            since.as_deref().map(|rev| (repo, rev)),
        )?;
        if !rows.is_empty() {
            render(&surface.name, &rows);
            found += rows.len();
        }
        let reported: Vec<_> = translations.judged.reported().collect();
        surface.warn_not_read_in_full(repo, &reported);
    }
    if found == 0 {
        let since_text = since
            .as_deref()
            .map(|rev| format!(" since {}", console::lit(rev)));
        console::ok(&format!(
            "nothing untranslated{}",
            since_text.unwrap_or_default()
        ));
    }
    Ok(if found > 0 && since.is_some() {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}

/// The merge request's base in CI, else where the branch
/// left master, as `check-binary-lfs.sh` picks it.
///
/// # Errors
/// Git's reason for each ref tried, when none has a common ancestor with `HEAD`.
pub fn merge_base(repo: &Path) -> Result<String, String> {
    merge_base_given(repo, std::env::var("CI_MERGE_REQUEST_DIFF_BASE_SHA").ok())
}

fn merge_base_given(repo: &Path, ci_base: Option<String>) -> Result<String, String> {
    if let Some(base) = ci_base.filter(|base| !base.is_empty()) {
        return Ok(base);
    }
    let mut failures = Vec::new();
    for target in ["origin/master", "master"] {
        let output = git(repo, &["merge-base", "HEAD", target])?;
        if output.status.success() {
            return Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned());
        }
        let reason = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        failures.push(format!(
            "{target}: {}",
            if reason.is_empty() {
                "no common ancestor"
            } else {
                &reason
            }
        ));
    }
    Err(format!(
        "no merge base in {}, the ref missing or the history unrelated:\n{}",
        console::path(repo),
        failures.join("\n")
    ))
}

fn is_commit(repo: &Path, rev: &str) -> bool {
    git(
        repo,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("{rev}^{{commit}}"),
        ],
    )
    .is_ok_and(|output| output.status.success())
}

/// The translator file as `rev` had it, empty when it had none.
fn at_commit(repo: &Path, rev: &str, path: &Path) -> Result<Entries, String> {
    match bytes_at_commit(repo, rev, path)? {
        Some((bytes, spec)) => translator::decode_entries(&bytes, &spec),
        None => Ok(Entries::new()),
    }
}

/// The bytes `rev` had at `path`, with the `git show`
/// spec naming them, or `None` where it had no file there.
fn bytes_at_commit(
    repo: &Path,
    rev: &str,
    path: &Path,
) -> Result<Option<(Vec<u8>, String)>, String> {
    let spec = format!("{rev}:{}", surface::relative(repo, path).display());
    let output = git(repo, &["show", &spec])?;
    Ok(output.status.success().then_some((output.stdout, spec)))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Waiting {
    pub language: String,
    pub id: String,
    pub english: String,
}

/// The surface's untranslated entries, language by language;
/// with `since` (a checkout and a commit of it),
/// less those already waiting there with the same English.
///
/// A file missing beside [`Surface::ships_beside`],
/// or one a device refuses, counts as one of nulls, then as now.
/// One a device reads less some entries counts as the translations it takes.
///
/// A file refused by its name, such as `en.json`,
/// names no language and counts for none.
///
/// # Errors
/// A translator file that cannot be read, now or at `since`,
/// or the directory of packs, when it cannot be listed.
pub fn waiting(
    surface: &Surface,
    translations: &Translations,
    since: Option<(&Path, &str)>,
) -> Result<Vec<Waiting>, String> {
    let mut by_language = translations.entries.clone();
    let nothing = Messages::new();
    let without_a_file = surface.languages_without_a_file()?;
    let refused_for_content = translations
        .judged
        .refused
        .iter()
        .map(|(file, _)| surface.translators.language_of(file))
        .filter(|language| bmc_intl::packs::widget_file_language(language).is_ok());
    let partly = translations
        .judged
        .partly
        .iter()
        .map(|partly| (surface.translators.language_of(&partly.file), &partly.taken));
    for (language, taken) in without_a_file
        .into_iter()
        .chain(refused_for_content)
        .map(|language| (language, &nothing))
        .chain(partly)
    {
        let pseudo = translator::read_entries(&surface.pseudo_file)?;
        by_language.insert(language, as_a_device_reads(pseudo, taken));
    }
    let before = match since {
        Some((repo, rev)) => at_commit_layered(surface, &by_language, repo, rev)?,
        None => ByLanguage::new(),
    };
    let mut found = Vec::new();
    for language in by_language.keys() {
        let waiting_before: BTreeMap<_, _> = translator::untranslated(language, &before).collect();
        found.extend(
            translator::untranslated(language, &by_language)
                .filter(|(id, entry)| {
                    waiting_before
                        .get(id)
                        .is_none_or(|before| before.source != entry.source)
                })
                .map(|(id, entry)| Waiting {
                    language: language.clone(),
                    id: id.clone(),
                    english: entry.source.clone(),
                }),
        );
    }
    Ok(found)
}

/// The pseudo-locale's entries as a language's with nothing translated.
/// Its file holds every message the last `intl extract` found.
fn without_translations(mut pseudo: Entries) -> Entries {
    for entry in pseudo.values_mut() {
        entry.translation = None;
    }
    pseudo
}

/// The pseudo-locale's entries as a language's translated
/// only by `taken`, what a device takes from its file.
fn as_a_device_reads(pseudo: Entries, taken: &Messages) -> Entries {
    let mut entries = without_translations(pseudo);
    for (id, entry) in &mut entries {
        entry.translation = taken.get(id).cloned();
    }
    entries
}

/// The entries of `now`'s languages and of every pack
/// they layer over, as `rev` had them.
fn at_commit_layered(
    surface: &Surface,
    now: &ByLanguage,
    repo: &Path,
    rev: &str,
) -> Result<ByLanguage, String> {
    let languages: BTreeSet<String> = now
        .keys()
        .flat_map(|language| iter::once(language.clone()).chain(surface::parents_of(language)))
        .collect();
    languages
        .into_iter()
        .map(|language| {
            let entries = if lacked_a_file(surface, &language, repo, rev)? {
                without_translations(at_commit(repo, rev, &surface.pseudo_file)?)
            } else if let Some(taken) = taken_at_commit(surface, &language, repo, rev)? {
                as_a_device_reads(at_commit(repo, rev, &surface.pseudo_file)?, &taken)
            } else {
                at_commit(repo, rev, &surface.translators.file(&language))?
            };
            Ok((language, entries))
        })
        .collect()
}

/// Whether `rev` had the shipped widget and `language`'s
/// pack, but no file for the two.
///
/// The widget is looked for at its present place:
/// its pseudo-locale's file goes by uid, so it may predate a move there.
fn lacked_a_file(
    surface: &Surface,
    language: &str,
    repo: &Path,
    rev: &str,
) -> Result<bool, String> {
    let (Some(packs), Translators::Dir(lang)) = (&surface.ships_beside, &surface.translators)
    else {
        return Ok(false);
    };
    Ok(existed(repo, rev, &lang.with_file_name("manifest.json"))?
        && existed(repo, rev, &packs.join(language))?
        && !existed(repo, rev, &surface.translators.file(language))?)
}

/// What a device took from the widget's file for `language` as `rev` had it,
/// where it did not read the file in full: nothing from one it refused.
fn taken_at_commit(
    surface: &Surface,
    language: &str,
    repo: &Path,
    rev: &str,
) -> Result<Option<Messages>, String> {
    if !matches!(surface.translators, Translators::Dir(_)) {
        return Ok(None);
    }
    let file = surface.translators.file(language);
    Ok(bytes_at_commit(repo, rev, &file)?.and_then(
        |(bytes, _)| match surface::widget_file_findings(language, bytes) {
            findings if findings.is_read_in_full() => None,
            WidgetFileFindings::Read { translations, .. } => Some(translations),
            WidgetFileFindings::Refused(_) => Some(Messages::new()),
        },
    ))
}

/// Whether `rev` had a file or directory at `path`.
fn existed(repo: &Path, rev: &str, path: &Path) -> Result<bool, String> {
    let spec = format!("{rev}:{}", surface::relative(repo, path).display());
    Ok(git(repo, &["cat-file", "-e", &spec])?.status.success())
}

/// A header per surface over a table of its untranslated messages:
/// the language, the English, the id to find it by.
pub fn render(surface: &str, rows: &[Waiting]) {
    console::header(surface);
    let cells: Vec<Vec<String>> = rows
        .iter()
        .map(|row| {
            vec![
                row.language.clone(),
                console::lit(&row.english),
                console::dim(&row.id),
            ]
        })
        .collect();
    console::table(&["language", "English", "id"], &cells);
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::translator::{Entry, write_json};

    fn write_translator_file(path: &Path, entries: &[(&str, &str, Option<&str>)]) {
        let entries: Entries = entries
            .iter()
            .map(|(id, source, translation)| ((*id).to_owned(), Entry::new(source, *translation)))
            .collect();
        write_json(path, &entries).expect("BUG: a writable temporary directory");
    }

    /// `git` in `repo` with a committer of its own, so no global config is needed.
    fn run_git(repo: &Path, args: &[&str]) -> String {
        let output = git(
            repo,
            &[&["-c", "user.name=t", "-c", "user.email=t@t"], args].concat(),
        )
        .expect("BUG: git on PATH");
        assert!(
            output.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).trim().to_owned()
    }

    fn repo() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().expect("BUG: a temporary directory");
        let path = dir.path().to_path_buf();
        (dir, path)
    }

    #[test]
    fn every_null_is_waiting_in_its_language() {
        let (_dir, root) = repo();
        write_translator_file(
            &surface::probe_translator_file(&root, "zh"),
            &[("aaa", "Clear", Some("晴")), ("bbb", "Loading…", None)],
        );
        assert_eq!(
            waiting_in(&surface::probe_surface(&root, "src/**/*.rs"), None),
            Ok(vec![Waiting {
                language: "zh".to_owned(),
                id: "bbb".to_owned(),
                english: "Loading…".to_owned(),
            }])
        );
    }

    #[test]
    fn a_blank_translation_waits_as_a_null_does() {
        let (_dir, root) = repo();
        write_translator_file(
            &surface::probe_translator_file(&root, "zh"),
            &[("blank", "Clear", Some(" ")), ("beneath", "Rain", Some(""))],
        );
        write_translator_file(
            &surface::probe_translator_file(&root, "zh-SG"),
            &[("blank", "Clear", Some("晴")), ("beneath", "Rain", None)],
        );
        let found = waiting_in(&surface::probe_surface(&root, "src/**/*.rs"), None)
            .expect("BUG: readable files");
        let listed: Vec<(&str, &str)> = found
            .iter()
            .map(|row| (row.language.as_str(), row.id.as_str()))
            .collect();
        assert_eq!(
            listed,
            [("zh", "beneath"), ("zh", "blank"), ("zh-SG", "beneath")],
            "a device takes no blank translation, in `zh` or beneath `zh-SG`"
        );
    }

    fn waiting_in(surface: &Surface, since: Option<(&Path, &str)>) -> Result<Vec<Waiting>, String> {
        waiting(surface, &surface.translations()?, since)
    }

    /// What waits on a widget, each as its language and id.
    fn waiting_on(widget: &Surface, since: Option<(&Path, &str)>) -> Vec<(String, String)> {
        waiting_in(widget, since)
            .expect("BUG: readable files")
            .into_iter()
            .map(|row| (row.language, row.id))
            .collect()
    }

    fn row(language: &str, id: &str) -> (String, String) {
        (language.to_owned(), id.to_owned())
    }

    #[test]
    fn every_message_waits_in_a_language_a_shipped_widget_has_no_file_for() {
        let (_dir, root) = repo();
        let widget = surface::probe_widget(&root, &["cs", "zh", "zh-SG"]);
        std::fs::write(root.join("packs/README.md"), "")
            .expect("BUG: a writable temporary directory");
        write_translator_file(
            &widget.pseudo_file,
            &[
                ("clear", "Clear", Some("[Ƈŀḗȧř]")),
                ("rain", "Rain", Some("[Řȧīƞ]")),
            ],
        );
        write_translator_file(
            &widget.translators.file("zh"),
            &[("clear", "Clear", Some("晴")), ("rain", "Rain", Some("雨"))],
        );
        assert_eq!(
            waiting_on(&widget, None),
            [row("cs", "clear"), row("cs", "rain")],
            "`zh` has its file, `zh-SG` shows `zh`'s words, and the README is no pack"
        );
    }

    #[test]
    fn since_a_commit_a_missing_file_is_waiting_only_where_it_was_not_missing_before() {
        let (_dir, root) = repo();
        run_git(&root, &["init", "-q"]);
        let widget = surface::probe_widget(&root, &["zh"]);
        write_json(&root.join("widget/manifest.json"), &())
            .expect("BUG: a writable temporary directory");
        write_translator_file(&widget.pseudo_file, &[("clear", "Clear", Some("[Ƈŀḗȧř]"))]);
        run_git(&root, &["add", "."]);
        run_git(&root, &["commit", "-q", "-m", "base"]);
        let since = Some((&*root, "HEAD"));
        assert_eq!(waiting_on(&widget, since), [], "`zh` lacked its file then");

        write_translator_file(&widget.translators.file("zh"), &[("clear", "Clear", None)]);
        assert_eq!(
            waiting_on(&widget, since),
            [],
            "a file holding what waited without one adds nothing"
        );

        surface::probe_widget(&root, &["cs"]);
        assert_eq!(
            waiting_on(&widget, since),
            [row("cs", "clear")],
            "a new pack"
        );
    }

    #[test]
    fn since_a_commit_a_shipped_widget_is_waiting_once_its_words_or_its_file_are_gone() {
        let (_dir, root) = repo();
        run_git(&root, &["init", "-q"]);
        let widget = surface::probe_widget(&root, &["zh"]);
        let zh = widget.translators.file("zh");
        write_json(&root.join("widget/manifest.json"), &())
            .expect("BUG: a writable temporary directory");
        write_translator_file(&widget.pseudo_file, &[("clear", "Clear", Some("[Ƈŀḗȧř]"))]);
        write_translator_file(&zh, &[("clear", "Clear", Some("晴"))]);
        run_git(&root, &["add", "."]);
        run_git(&root, &["commit", "-q", "-m", "base"]);
        let since = Some((&*root, "HEAD"));

        write_translator_file(&zh, &[("clear", "Clear", None)]);
        assert_eq!(waiting_on(&widget, since), [row("zh", "clear")], "a null");

        std::fs::remove_file(&zh).expect("BUG: just written");
        assert_eq!(waiting_on(&widget, since), [row("zh", "clear")], "no file");
    }

    /// A widget's translator file a device refuses whole: not a JSON object.
    const REFUSED: &str = "[]";

    /// A widget's translator file a device reads less three entries:
    /// one translated by a pattern that does not parse, which decodes here,
    /// one with no `translation` and one translated as blank text.
    const PARTLY_READ: &str = r#"{
        "clear": { "source": "Clear", "translation": "晴" },
        "hail": { "source": "Hail", "translation": "冰雹 {" },
        "rain": { "source": "Rain" },
        "snow": { "source": "Snow", "translation": "" }
    }"#;

    /// A widget's translator file a device reads less one entry,
    /// translated by a pattern that does not parse, and skips nothing.
    const ONE_INVALID: &str = r#"{
        "clear": { "source": "Clear", "translation": "晴" },
        "hail": { "source": "Hail", "translation": "冰雹 {" },
        "rain": { "source": "Rain", "translation": "雨" },
        "snow": { "source": "Snow", "translation": "雪" }
    }"#;

    /// A shipped widget with four messages, all translated
    /// into Chinese, and the path of its Chinese file.
    fn translated_widget(root: &Path) -> (Surface, PathBuf) {
        let widget = surface::probe_widget(root, &["zh"]);
        let zh = widget.translators.file("zh");
        write_translator_file(
            &widget.pseudo_file,
            &[
                ("clear", "Clear", Some("[Ƈŀḗȧř]")),
                ("hail", "Hail", Some("[Ħȧīŀ]")),
                ("rain", "Rain", Some("[Řȧīƞ]")),
                ("snow", "Snow", Some("[Şƞǿẇ]")),
            ],
        );
        write_translator_file(
            &zh,
            &[
                ("clear", "Clear", Some("晴")),
                ("hail", "Hail", Some("冰雹")),
                ("rain", "Rain", Some("雨")),
                ("snow", "Snow", Some("雪")),
            ],
        );
        (widget, zh)
    }

    #[test]
    fn every_message_waits_in_a_language_whose_file_a_device_refuses() {
        let (_dir, root) = repo();
        let (widget, zh) = translated_widget(&root);
        std::fs::write(&zh, REFUSED).expect("BUG: a writable temporary directory");
        assert_eq!(
            waiting_on(&widget, None),
            [
                row("zh", "clear"),
                row("zh", "hail"),
                row("zh", "rain"),
                row("zh", "snow")
            ],
            "the device words the widget in English"
        );
    }

    #[test]
    fn only_the_entries_a_device_skips_wait_in_a_file_it_reads_the_rest_of() {
        let (_dir, root) = repo();
        let (widget, zh) = translated_widget(&root);
        std::fs::write(&zh, PARTLY_READ).expect("BUG: a writable temporary directory");
        assert_eq!(
            waiting_on(&widget, None),
            [row("zh", "hail"), row("zh", "rain"), row("zh", "snow")],
            "the device words Clear in Chinese"
        );
    }

    #[test]
    fn a_translation_a_device_refuses_waits_with_nothing_skipped_beside_it() {
        let (_dir, root) = repo();
        let (widget, zh) = translated_widget(&root);
        std::fs::write(&zh, ONE_INVALID).expect("BUG: a writable temporary directory");
        assert_eq!(
            waiting_on(&widget, None),
            [row("zh", "hail")],
            "the device words Hail in English"
        );
    }

    #[test]
    fn since_a_commit_a_file_not_read_in_full_waits_only_where_it_was_read_before() {
        for (case, file, newly_waiting) in [
            ("refused", REFUSED, &["clear", "hail", "rain", "snow"][..]),
            ("partly read", PARTLY_READ, &["hail", "rain", "snow"][..]),
            ("one invalid", ONE_INVALID, &["hail"][..]),
        ] {
            let (_dir, root) = repo();
            run_git(&root, &["init", "-q"]);
            let (widget, zh) = translated_widget(&root);
            run_git(&root, &["add", "."]);
            run_git(&root, &["commit", "-q", "-m", "translated"]);
            let since = Some((&*root, "HEAD"));

            std::fs::write(&zh, file).expect("BUG: a writable temporary directory");
            let expected: Vec<_> = newly_waiting.iter().map(|id| row("zh", id)).collect();
            assert_eq!(
                waiting_on(&widget, since),
                expected,
                "{case}: the translations were read before"
            );

            run_git(&root, &["commit", "-q", "-am", "not read in full"]);
            assert_eq!(waiting_on(&widget, since), [], "{case}: as then, so now");
        }
    }

    #[test]
    fn since_a_commit_a_file_read_partly_then_waits_where_it_was_taken() {
        let (_dir, root) = repo();
        run_git(&root, &["init", "-q"]);
        let (widget, zh) = translated_widget(&root);
        std::fs::write(&zh, PARTLY_READ).expect("BUG: a writable temporary directory");
        run_git(&root, &["add", "."]);
        run_git(&root, &["commit", "-q", "-m", "partly read"]);

        std::fs::write(&zh, REFUSED).expect("BUG: a writable temporary directory");
        assert_eq!(
            waiting_on(&widget, Some((&*root, "HEAD"))),
            [row("zh", "clear")],
            "a device took Clear before"
        );
    }

    #[test]
    fn a_file_refused_by_its_name_waits_in_no_language() {
        let (_dir, root) = repo();
        let widget = surface::probe_widget(&root, &["zh"]);
        write_translator_file(&widget.pseudo_file, &[("clear", "Clear", Some("[Ƈŀḗȧř]"))]);
        for name in ["en", "en-XA", "zh-hans"] {
            write_translator_file(&widget.translators.file(name), &[("clear", "Clear", None)]);
        }
        assert_eq!(
            waiting_on(&widget, None),
            [row("zh", "clear")],
            "only `zh`, which has no file a device reads"
        );
    }

    #[test]
    fn since_a_commit_a_widget_moved_among_the_shipped_ones_is_waiting() {
        let (_dir, root) = repo();
        run_git(&root, &["init", "-q"]);
        let widget = surface::probe_widget(&root, &["zh"]);
        write_json(&root.join("examples/widget/manifest.json"), &())
            .expect("BUG: a writable temporary directory");
        write_translator_file(&widget.pseudo_file, &[("clear", "Clear", Some("[Ƈŀḗȧř]"))]);
        run_git(&root, &["add", "."]);
        run_git(&root, &["commit", "-q", "-m", "base"]);
        std::fs::rename(root.join("examples/widget"), root.join("widget"))
            .expect("BUG: a writable temporary directory");
        assert_eq!(
            waiting_on(&widget, Some((&root, "HEAD"))),
            [row("zh", "clear")],
            "the pseudo-locale's file, found by uid, was there before the move"
        );
    }

    #[test]
    fn a_regional_null_is_waiting_only_when_no_parent_translates_it() {
        let (_dir, root) = repo();
        write_translator_file(
            &surface::probe_translator_file(&root, "zh"),
            &[
                ("parent", "Clear", Some("晴")),
                ("neither", "Loading…", None),
                ("override", "Rain", None),
            ],
        );
        write_translator_file(
            &surface::probe_translator_file(&root, "zh-SG"),
            &[
                ("parent", "Clear", None),
                ("neither", "Loading…", None),
                ("override", "Rain", Some("雨")),
            ],
        );
        let found = waiting_in(&surface::probe_surface(&root, "src/**/*.rs"), None)
            .expect("BUG: readable files");
        let listed: Vec<(&str, &str)> = found
            .iter()
            .map(|row| (row.language.as_str(), row.id.as_str()))
            .collect();
        assert_eq!(
            listed,
            [("zh", "neither"), ("zh", "override"), ("zh-SG", "neither")],
            "`zh-SG` shows `zh`'s word for `parent`, and its own for `override`"
        );
    }

    #[test]
    fn since_a_commit_a_regional_null_is_waiting_once_its_parent_stops_translating_it() {
        let (_dir, root) = repo();
        run_git(&root, &["init", "-q"]);
        let parent = surface::probe_translator_file(&root, "zh");
        let regional = surface::probe_translator_file(&root, "zh-SG");
        write_translator_file(&parent, &[("clear", "Clear", Some("晴"))]);
        write_translator_file(&regional, &[("clear", "Clear", None)]);
        run_git(&root, &["add", "."]);
        run_git(&root, &["commit", "-q", "-m", "base"]);
        write_translator_file(&parent, &[("clear", "Clear", None)]);
        let found = waiting_in(
            &surface::probe_surface(&root, "src/**/*.rs"),
            Some((&root, "HEAD")),
        )
        .expect("BUG: readable files");
        let listed: Vec<(&str, &str)> = found
            .iter()
            .map(|row| (row.language.as_str(), row.id.as_str()))
            .collect();
        assert_eq!(
            listed,
            [("zh", "clear"), ("zh-SG", "clear")],
            "`zh-SG` showed `zh`'s word at the base, and now shows English"
        );
    }

    #[test]
    fn since_a_commit_a_regional_null_is_waiting_once_its_parent_pack_is_gone() {
        let (_dir, root) = repo();
        run_git(&root, &["init", "-q"]);
        let parent = surface::probe_translator_file(&root, "zh");
        write_translator_file(&parent, &[("clear", "Clear", Some("晴"))]);
        write_translator_file(
            &surface::probe_translator_file(&root, "zh-SG"),
            &[("clear", "Clear", None)],
        );
        run_git(&root, &["add", "."]);
        run_git(&root, &["commit", "-q", "-m", "base"]);
        std::fs::remove_file(&parent).expect("BUG: just written");
        let found = waiting_in(
            &surface::probe_surface(&root, "src/**/*.rs"),
            Some((&root, "HEAD")),
        )
        .expect("BUG: readable files");
        let listed: Vec<(&str, &str)> = found
            .iter()
            .map(|row| (row.language.as_str(), row.id.as_str()))
            .collect();
        assert_eq!(
            listed,
            [("zh-SG", "clear")],
            "`zh-SG` showed `zh`'s word at the base, and now shows English"
        );
    }

    #[test]
    fn since_a_commit_only_what_it_added_or_reworded_is_waiting() {
        let (_dir, root) = repo();
        run_git(&root, &["init", "-q"]);
        let translator_file = surface::probe_translator_file(&root, "zh");
        write_translator_file(
            &translator_file,
            &[
                ("old", "Clear", None),
                ("reworded", "Probe", None),
                ("done", "Hi", Some("你好")),
            ],
        );
        run_git(&root, &["add", "."]);
        run_git(&root, &["commit", "-q", "-m", "base"]);
        write_translator_file(
            &translator_file,
            &[
                ("old", "Clear", None),
                ("reworded", "Probe 2", None),
                ("done", "Hi", None),
                ("new", "Rain", None),
            ],
        );
        let found = waiting_in(
            &surface::probe_surface(&root, "src/**/*.rs"),
            Some((&root, "HEAD")),
        )
        .expect("BUG: readable files");
        let ids: Vec<&str> = found.iter().map(|row| row.id.as_str()).collect();
        assert_eq!(
            ids,
            ["done", "new", "reworded"],
            "what was already waiting with the same English is not this change"
        );
    }

    #[test]
    fn the_merge_base_is_the_merge_requests_in_ci() {
        assert_eq!(
            merge_base_given(Path::new("."), Some("abc123".to_owned())),
            Ok("abc123".to_owned())
        );
    }

    #[test]
    fn the_merge_base_is_where_the_branch_left_master() {
        let (_dir, root) = repo();
        run_git(&root, &["init", "-q", "-b", "master"]);
        run_git(&root, &["commit", "-q", "--allow-empty", "-m", "base"]);
        let base = run_git(&root, &["rev-parse", "HEAD"]);
        run_git(&root, &["switch", "-q", "-c", "topic"]);
        run_git(&root, &["commit", "-q", "--allow-empty", "-m", "topic"]);
        assert_eq!(merge_base_given(&root, None), Ok(base));
    }

    #[test]
    fn origins_master_wins_over_a_stale_local_one() {
        let (_dir, root) = repo();
        run_git(&root, &["init", "-q", "-b", "master"]);
        run_git(&root, &["commit", "-q", "--allow-empty", "-m", "stale"]);
        run_git(&root, &["switch", "-q", "-c", "topic"]);
        run_git(&root, &["commit", "-q", "--allow-empty", "-m", "fetched"]);
        let fetched = run_git(&root, &["rev-parse", "HEAD"]);
        run_git(
            &root,
            &["update-ref", "refs/remotes/origin/master", &fetched],
        );
        run_git(&root, &["commit", "-q", "--allow-empty", "-m", "topic"]);
        assert_eq!(merge_base_given(&root, None), Ok(fetched));
    }

    #[test]
    fn no_master_at_all_is_named_with_gits_reason() {
        let (_dir, root) = repo();
        run_git(&root, &["init", "-q", "-b", "main"]);
        run_git(&root, &["commit", "-q", "--allow-empty", "-m", "only main"]);
        let refused = merge_base_given(&root, None);
        assert!(
            refused.as_ref().is_err_and(|error| error
                .contains("the ref missing or the history unrelated")
                && error.contains("origin/master: ")),
            "{refused:?}"
        );
    }
}
