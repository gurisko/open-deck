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

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use formatjs_icu_messageformat::{Part, Value, Values};

use super::{
    R, Root, fixture_blob, pack_with_broken_contents, profile, pseudo_root, regional_over_parent,
    skipped, translator_file,
};
use crate::packs::MAX_TRANSLATOR_FILE_BYTES;
use crate::widget::MAX_PARSED_PATTERNS;
use crate::{
    Digest, Language, MAX_PATTERN_BYTES_FILED, MAX_PATTERN_BYTES_SENT, MAX_PATTERN_OPENERS,
    Translations, TranslatorFile, WidgetCatalog,
};

const UID: &str = "0b5f6a3e-7c2d-4b91-a8e4-5f1c3d9b2a60";
const ANOTHER_UID: &str = "d4e8a1c7-3b5f-4a29-9e6d-81f0c2b7a345";

/// A package's `lang/` directory, holding `zh.json` with `entries`.
fn package(entries: &[(&str, &str, Option<&str>)]) -> (Root, PathBuf) {
    let root = Root::new();
    root.write("lang", "zh.json", &translator_file(entries));
    let lang_dir = root.path().join("lang");
    (root, lang_dir)
}

fn digest(of: impl Hash) -> Digest {
    let mut digest = Digest::default();
    for (salt, chunk) in digest.as_chunks_mut::<8>().0.iter_mut().enumerate() {
        let mut hasher = DefaultHasher::new();
        (salt, &of).hash(&mut hasher);
        *chunk = hasher.finish().to_le_bytes();
    }
    digest
}

/// A translator file for `language` holding `text`.
fn file(language: &str, text: &str) -> TranslatorFile {
    let text = text.to_owned();
    TranslatorFile::new(language, digest((language, &text)), move || {
        Ok(text.clone().into_bytes())
    })
}

/// The `<language>.json` files of `lang_dir`, each read from there
/// when asked for and told from another directory's by where it lies.
fn files_in(lang_dir: &Path) -> Vec<TranslatorFile> {
    let mut languages: Vec<String> = std::fs::read_dir(lang_dir)
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter_map(|name| name.strip_suffix(".json").map(str::to_owned))
        .collect();
    languages.sort();
    languages
        .into_iter()
        .map(|language| {
            let path = lang_dir.join(format!("{language}.json"));
            TranslatorFile::new(language, digest(&path), move || {
                std::fs::read(&path).map_err(|error| error.to_string())
            })
        })
        .collect()
}

fn catalog_of(lang_dir: &Path, uid: &str) -> Arc<WidgetCatalog> {
    WidgetCatalog::shared(Some(uid), files_in(lang_dir))
}

/// The packs that ship, Chinese among them.
fn device() -> Translations {
    Translations::load(&[profile()]).0
}

fn worded(catalog: &WidgetCatalog, device: &Translations, language: Language, id: &str) -> String {
    catalog.format(device, language, id, "Probe", &Values::new())
}

#[test]
fn a_translation_is_given_only_for_a_message_that_has_one() {
    let (_root, lang_dir) = package(&[
        ("probe", "The probe''s", Some("探针 ''A''")),
        ("waiting", "Waiting", None),
    ]);
    let catalog = catalog_of(&lang_dir, UID);
    let device = device();
    let in_chinese = |id| catalog.translation(&device, Language::ZH, id);
    assert_eq!(in_chinese("probe").as_deref(), Some("探针 'A'"));
    assert_eq!(in_chinese("waiting"), None, "filed but not translated");
    assert_eq!(in_chinese("absent"), None);
    assert_eq!(catalog.translation(&device, Language::EN, "probe"), None);
}

#[test]
fn a_package_words_its_widget_in_every_spelling_of_the_device_language() -> R {
    let (_root, lang_dir) = package(&[("probe", "Probe", Some("探针"))]);
    let catalog = catalog_of(&lang_dir, UID);
    let device = device();
    for setting in ["zh", "zh-Hans", "zh-CN", "zh-Hans-CN"] {
        let language = Language::parse(setting)?;
        assert_eq!(
            worded(&catalog, &device, language, "probe"),
            "探针",
            "{setting}"
        );
    }
    Ok(())
}

#[test]
fn a_language_whose_pack_does_not_load_reads_no_package_file() -> R {
    let packs = Root::new();
    pack_with_broken_contents(&packs);
    let (device, _) = Translations::read(&[packs.path()]);
    let root = Root::new();
    root.write(
        "lang",
        "cs.json",
        &translator_file(&[("probe", "Probe", Some("Sonda"))]),
    );
    let catalog = catalog_of(&root.path().join("lang"), UID);
    assert_eq!(
        worded(&catalog, &device, Language::parse("cs")?, "probe"),
        "Probe",
        "the device offers Czech by its pack's name and has no data to word it with"
    );
    Ok(())
}

#[test]
fn a_widget_speaks_english_where_its_package_has_no_translation() {
    let (_root, lang_dir) = package(&[("probe", "Probe", None)]);
    let catalog = catalog_of(&lang_dir, UID);
    assert_eq!(
        worded(&catalog, &device(), Language::ZH, "probe"),
        "Probe",
        "an entry waiting for a translator"
    );
    assert_eq!(
        worded(&catalog, &device(), Language::ZH, "never-extracted"),
        "Probe",
        "a message the file does not have"
    );
    assert_eq!(
        worded(&catalog, &device(), Language::EN_GB, "probe"),
        "Probe",
        "English is the source"
    );
}

#[test]
fn a_language_the_device_has_no_pack_for_reads_no_package_file() -> R {
    let root = Root::new();
    root.write(
        "lang",
        "kw.json",
        &translator_file(&[("probe", "Probe", Some("Probe in Cornish"))]),
    );
    let catalog = catalog_of(&root.path().join("lang"), UID);
    assert_eq!(
        worded(&catalog, &device(), Language::parse("kw")?, "probe"),
        "Probe",
        "Cornish plurals and dates are a Cornish pack's to bring"
    );
    Ok(())
}

#[test]
fn no_package_file_translates_into_english() {
    let root = Root::new();
    root.write(
        "lang",
        "en.json",
        &translator_file(&[("probe", "Probe", Some("Probes"))]),
    )
    .write("lang", "en-GB.json", &translator_file(&[]));
    let catalog = catalog_of(&root.path().join("lang"), UID);
    // The pseudo-locale falls back to English, the one pack whose chain reaches `en`.
    let device = Translations::load(&[pseudo_root()]).0;
    assert_eq!(worded(&catalog, &device, Language::EN_XA, "probe"), "Probe");
    let (_, report) = catalog.read(&device, Language::EN_XA);
    for file in ["en.json", "en-GB.json"] {
        assert!(
            skipped(&report).contains(&format!("{file}: English is the widget's own")),
            "{file}: {report}"
        );
    }
}

#[test]
fn a_file_named_as_no_pack_is_reported_whichever_language_is_asked() {
    let root = Root::new();
    root.write(
        "lang",
        "zh-Hans.json",
        &translator_file(&[("probe", "Probe", Some("探针"))]),
    );
    let catalog = catalog_of(&root.path().join("lang"), UID);
    let device = Translations::load(&[profile(), pseudo_root()]).0;
    // British English has no pack, so no file of the package is read for it.
    for language in [Language::ZH, Language::EN_XA, Language::EN_GB] {
        let (_, report) = catalog.read(&device, language);
        assert!(
            skipped(&report).contains("zh-Hans.json: name it `zh.json`"),
            "{language}: {report}"
        );
    }
}

#[test]
fn a_file_no_language_would_read_is_named_for_what_is_wrong_with_it() {
    // Misspelt, and no spelling of them would be accepted.
    let files = ["EN", "CN", "UND", "en-XA", "not a tag"]
        .into_iter()
        .map(|language| file(language, &translator_file(&[])))
        .collect();
    let catalog = WidgetCatalog::shared(Some(UID), files);
    let (_, report) = catalog.read(&device(), Language::ZH);
    for finding in [
        "UND.json: names no language",
        "EN.json: English is the widget's own",
        "CN.json: names no language CLDR knows",
        "en-XA.json: the pseudo-locale's catalog is the pseudo pack's, written by `intl extract`",
        "not a tag.json: not a BCP-47 tag",
    ] {
        assert!(skipped(&report).contains(finding), "{finding}: {report}");
    }
    for refused_in_turn in ["name it `en.json`", "name it `und.json`"] {
        assert!(
            !skipped(&report).contains(refused_in_turn),
            "{refused_in_turn}: {report}"
        );
    }
}

#[test]
fn a_file_its_holder_cannot_give_is_named_unreadable() {
    let gone = TranslatorFile::new("zh", Digest::default(), || Err("no such asset".to_owned()));
    let catalog = WidgetCatalog::shared(Some(UID), vec![gone]);
    let (_, report) = catalog.read(&device(), Language::ZH);
    assert!(
        skipped(&report).contains("lang/zh.json: unreadable: no such asset"),
        "{report}"
    );
    assert_eq!(worded(&catalog, &device(), Language::ZH, "probe"), "Probe");
}

#[test]
fn of_several_files_for_one_language_none_is_read_and_it_is_named_once() {
    let was_read = Arc::new(AtomicBool::new(false));
    // Three for the language the device shows, and two for one it does not.
    let files = [
        ("zh", "探针"),
        ("cs", "Sonda"),
        ("zh", "探头"),
        ("cs", "Sonda 2"),
        ("zh", "探针 3"),
    ]
    .into_iter()
    .map(|(language, translation)| {
        let text = translator_file(&[("probe", "Probe", Some(translation))]);
        let was_read = was_read.clone();
        TranslatorFile::new(language, digest((language, &text)), move || {
            was_read.store(true, Ordering::Relaxed);
            Ok(text.clone().into_bytes())
        })
    })
    .collect();
    let catalog = WidgetCatalog::shared(Some(UID), files);
    let (_, report) = catalog.read(&device(), Language::ZH);
    assert_eq!(
        skipped(&report),
        "lang/cs.json: more than one file for its language, so none of them is read\n\
         lang/zh.json: more than one file for its language, so none of them is read"
    );
    assert_eq!(worded(&catalog, &device(), Language::ZH, "probe"), "Probe");
    assert!(!was_read.load(Ordering::Relaxed), "no file was asked for");
}

#[test]
fn a_country_code_for_a_file_name_is_reported_and_a_language_without_a_pack_is_not() {
    let root = Root::new();
    for name in ["cn.json", "jp.json", "kw.json", "ja.json"] {
        root.write("lang", name, &translator_file(&[]));
    }
    let catalog = catalog_of(&root.path().join("lang"), UID);
    let (_, report) = catalog.read(&device(), Language::ZH);
    let skipped = skipped(&report);
    for country in ["cn.json", "jp.json"] {
        assert!(
            skipped.contains(&format!("{country}: names no language CLDR knows")),
            "{country}: {report}"
        );
    }
    for language in ["kw.json", "ja.json"] {
        assert!(
            !skipped.contains(language),
            "{language} waits for its pack: {report}"
        );
    }
}

/// A package translating `a` and `b` into Chinese,
/// and `a` again for Singapore.
fn regional_package() -> (Root, PathBuf) {
    let (root, lang_dir) = package(&[("a", "A", Some("甲")), ("b", "B", Some("乙"))]);
    root.write(
        "lang",
        "zh-SG.json",
        &translator_file(&[("a", "A", Some("甲（新）"))]),
    );
    (root, lang_dir)
}

#[test]
fn a_regional_file_lies_over_its_parents_entry_by_entry() -> R {
    let (_root, lang_dir) = regional_package();
    let catalog = catalog_of(&lang_dir, UID);
    let packs = regional_over_parent();
    let device = Translations::load(&[profile(), packs.path()]).0;
    let zh_sg = Language::parse("zh-SG")?;
    assert_eq!(
        catalog.format(&device, zh_sg, "a", "A", &Values::new()),
        "甲（新）",
        "its own entry stands over its parent's"
    );
    assert_eq!(
        catalog.format(&device, zh_sg, "b", "B", &Values::new()),
        "乙",
        "an entry it lacks is its parent's"
    );
    Ok(())
}

#[test]
fn a_regional_file_waits_for_the_device_to_have_its_pack() -> R {
    let (_root, lang_dir) = regional_package();
    let catalog = catalog_of(&lang_dir, UID);
    assert_eq!(
        catalog.format(
            &device(),
            Language::parse("zh-SG")?,
            "a",
            "A",
            &Values::new()
        ),
        "甲",
        "the device words Singapore's Chinese from its `zh` pack, and so does the widget"
    );
    Ok(())
}

#[test]
fn one_catalog_words_each_language_asked_of_it() {
    let (_root, lang_dir) = package(&[("probe", "Probe", Some("探针"))]);
    let catalog = catalog_of(&lang_dir, UID);
    let device = device();
    for (language, text) in [
        (Language::ZH, "探针"),
        (Language::EN_GB, "Probe"),
        (Language::ZH, "探针"),
    ] {
        assert_eq!(worded(&catalog, &device, language, "probe"), text);
    }
}

#[test]
fn a_value_reaches_the_translation() {
    let (_root, lang_dir) = package(&[(
        "active",
        "{count, plural, one {{count} probe} other {{count} probes}}",
        Some("{count, plural, other {{count} 个探针}}"),
    )]);
    let catalog = catalog_of(&lang_dir, UID);
    let values = Values::from([("count".to_owned(), Value::Integer(3))]);
    let english = "{count, plural, one {{count} probe} other {{count} probes}}";
    assert_eq!(
        catalog.format(&device(), Language::ZH, "active", english, &values),
        "3 个探针"
    );
    assert_eq!(
        catalog.format(&device(), Language::EN_GB, "active", english, &values),
        "3 probes"
    );
}

#[test]
fn a_widget_outside_a_package_speaks_its_english_with_the_values_in() {
    let catalog = WidgetCatalog::of_no_package();
    let values = Values::from([("count".to_owned(), Value::Integer(1))]);
    let english = "{count, plural, one {{count} probe} other {{count} probes}}";
    for language in [Language::ZH, Language::EN_GB] {
        assert_eq!(
            catalog.format(&device(), language, "active", english, &values),
            "1 probe",
            "{language}"
        );
    }
}

#[test]
fn the_devices_own_messages_lie_under_the_packs_and_the_packages() {
    let packs = Root::new();
    packs.write(
        "zh",
        "system.json",
        &translator_file(&[
            ("of-the-device", "Probe", Some("系统")),
            ("of-the-package", "Probe", Some("系统")),
            ("of-the-pack", "Probe", Some("系统")),
            ("waiting", "Probe", Some("系统")),
        ]),
    );
    packs.write(
        "zh",
        &format!("widgets/{UID}.json"),
        &translator_file(&[("of-the-pack", "Probe", Some("语言包"))]),
    );
    let (device, report) = Translations::load(&[profile(), packs.path()]);
    assert!(report.is_clean(), "{report}");
    let (_root, lang_dir) = package(&[
        ("of-the-package", "Probe", Some("小部件")),
        ("of-the-pack", "Probe", Some("小部件")),
        ("waiting", "Probe", None),
    ]);
    let catalog = catalog_of(&lang_dir, UID);
    for (id, text) in [
        ("of-the-device", "系统"),
        ("of-the-package", "小部件"),
        ("of-the-pack", "语言包"),
        ("waiting", "系统"),
        ("absent", "Probe"),
    ] {
        assert_eq!(worded(&catalog, &device, Language::ZH, id), text, "{id}");
    }
    assert_eq!(
        worded(&catalog, &device, Language::EN_GB, "of-the-device"),
        "Probe",
        "no pack words a built-in English"
    );
    assert_eq!(
        worded(
            &WidgetCatalog::of_no_package(),
            &device,
            Language::ZH,
            "of-the-device"
        ),
        "系统",
        "a widget outside a package reads them too"
    );
}

#[test]
fn a_blank_translation_is_named_and_leaves_the_one_under_it_showing() {
    let packs = Root::new();
    packs.write(
        "zh",
        "system.json",
        &translator_file(&[("of-the-device", "Probe", Some("系统"))]),
    );
    packs.write(
        "zh",
        &format!("widgets/{UID}.json"),
        &translator_file(&[("of-the-package", "Probe", Some(""))]),
    );
    let (device, report) = Translations::load(&[profile(), packs.path()]);
    assert!(
        skipped(&report).contains("`of-the-package` is translated as blank text"),
        "{report}"
    );
    let (_root, lang_dir) = package(&[
        ("of-the-package", "Probe", Some("小部件")),
        ("of-the-device", "Probe", Some(" ")),
    ]);
    let catalog = catalog_of(&lang_dir, UID);
    let (_, report) = catalog.read(&device, Language::ZH);
    assert!(
        skipped(&report).contains("`of-the-device` is translated as blank text"),
        "{report}"
    );
    for (id, text) in [("of-the-package", "小部件"), ("of-the-device", "系统")] {
        assert_eq!(worded(&catalog, &device, Language::ZH, id), text, "{id}");
    }
}

#[test]
fn the_devices_own_messages_word_every_spelling_of_its_language() -> R {
    let packs = Root::new();
    packs.write(
        "zh",
        "system.json",
        &translator_file(&[("of-the-device", "Probe", Some("系统"))]),
    );
    let (device, _) = Translations::load(&[profile(), packs.path()]);
    let catalog = WidgetCatalog::of_no_package();
    for setting in ["zh-Hans", "zh-SG", "zh-CN"] {
        let language = Language::parse(setting)?;
        assert_eq!(
            worded(&catalog, &device, language, "of-the-device"),
            "系统",
            "{setting}"
        );
    }
    Ok(())
}

#[test]
fn a_message_of_the_devices_own_counts_towards_the_cache_and_outlives_its_restart() {
    let packs = Root::new();
    packs.write(
        "zh",
        "system.json",
        &translator_file(&[("of-the-device", "Probe", Some("系统"))]),
    );
    let (device, _) = Translations::load(&[profile(), packs.path()]);
    let catalog = WidgetCatalog::of_no_package();
    let of_the_device = || worded(&catalog, &device, Language::ZH, "of-the-device");
    assert_eq!(of_the_device(), "系统");
    assert_eq!(catalog.parsed(), 1);
    for sent in 0..MAX_PARSED_PATTERNS {
        let english = format!("Pattern {sent}");
        let _ = catalog.format(&device, Language::ZH, &english, &english, &Values::new());
    }
    assert_eq!(catalog.parsed(), 1, "the cache started over");
    assert_eq!(of_the_device(), "系统");
}

#[test]
fn a_widget_outside_a_package_reads_no_package_and_no_pack_of_one() {
    let (_root, lang_dir) = package(&[("probe", "Probe", Some("探针"))]);
    let (packaged, _) = catalog_of(&lang_dir, UID).read(&device(), Language::ZH);
    assert!(
        packaged.contains_locale(Language::ZH.tag()),
        "a packaged widget's catalog holds the language it was read for"
    );

    let catalog = WidgetCatalog::of_no_package();
    let (read, report) = catalog.read(&device(), Language::ZH);
    assert!(
        !read.contains_locale(Language::ZH.tag()),
        "the device has a Chinese pack, and none of it is this widget's"
    );
    assert!(report.is_clean(), "{report:?}");
}

#[test]
fn a_pack_words_a_widget_over_its_package_entry_by_entry() {
    let (_root, lang_dir) = package(&[
        ("probe", "Probe", Some("探针")),
        ("other", "Other", Some("其他")),
    ]);
    let later = Root::new();
    later.write(
        "zh",
        &format!("widgets/{UID}.json"),
        &translator_file(&[("probe", "Probe", Some("探头"))]),
    );
    let (device, report) = Translations::load(&[profile(), later.path()]);
    assert!(report.is_clean(), "{report}");
    let catalog = catalog_of(&lang_dir, UID);
    assert_eq!(
        worded(&catalog, &device, Language::ZH, "probe"),
        "探头",
        "the pack's entry wins"
    );
    assert_eq!(
        worded(&catalog, &device, Language::ZH, "other"),
        "其他",
        "the package's entry stands where the pack has none"
    );
}

#[test]
fn a_package_file_that_does_not_parse_is_named_and_its_widget_speaks_english() {
    let root = Root::new();
    root.write("lang", "zh.json", "[");
    let lang_dir = root.path().join("lang");
    let catalog = catalog_of(&lang_dir, UID);
    let device = device();
    let (_, report) = catalog.read(&device, Language::ZH);
    let [finding] = &report.skipped[..] else {
        panic!("one file, one finding: {report}");
    };
    assert!(
        finding.contains("lang/zh.json: not a JSON object"),
        "{finding}"
    );
    assert_eq!(worded(&catalog, &device, Language::ZH, "probe"), "Probe");
}

/// Multi-byte text ahead of a quoted argument style, at a length formatjs's parser panics on.
/// It takes a count of characters for a byte offset, and another length may not panic.
const PANICS_ON_QUOTED_STYLE: &str = "探探探探探探探{n, number, 'x'}";
/// A multi-byte character after a number skeleton's stem, which its skeleton parser panics on.
const PANICS_ON_SKELETON: &str = "{n, number, ::E探}";

#[test]
fn a_translation_formatjs_panics_on_is_named_and_left_out_alone() {
    let (_root, lang_dir) = package(&[
        ("quoted", "Probe", Some(PANICS_ON_QUOTED_STYLE)),
        ("skeleton", "Probe", Some(PANICS_ON_SKELETON)),
        ("probe", "Probe", Some("探针")),
    ]);
    let catalog = catalog_of(&lang_dir, UID);
    let device = device();
    let (_, report) = catalog.read(&device, Language::ZH);
    let invalid = report.invalid.join("\n");
    for entry in ["quoted", "skeleton"] {
        assert!(
            invalid.contains(&format!("zh.json: `{entry}`: formatjs panicked on it")),
            "{entry}: {report}"
        );
    }
    assert_eq!(worded(&catalog, &device, Language::ZH, "probe"), "探针");
}

#[test]
fn english_formatjs_panics_on_reads_as_written_and_the_widget_keeps_its_words() {
    let (_root, lang_dir) = package(&[("probe", "Probe", Some("探针"))]);
    let catalog = catalog_of(&lang_dir, UID);
    let device = device();
    let values = Values::from([("n".to_owned(), Value::Integer(3))]);
    for english in [PANICS_ON_QUOTED_STYLE, PANICS_ON_SKELETON] {
        assert_eq!(
            catalog.format(&device, Language::ZH, english, english, &values),
            english
        );
    }
    assert_eq!(worded(&catalog, &device, Language::ZH, "probe"), "探针");
}

#[test]
fn a_broken_translation_is_named_and_left_out_alone() {
    let (_root, lang_dir) = package(&[
        ("probe", "Probe", Some("{探针")),
        ("other", "Other", Some("其他")),
    ]);
    let catalog = catalog_of(&lang_dir, UID);
    let device = device();
    let (_, report) = catalog.read(&device, Language::ZH);
    let [finding] = &report.invalid[..] else {
        panic!("one broken entry, one finding: {report}");
    };
    assert!(
        finding.contains("zh.json: `probe`"),
        "the file and the entry: {finding}"
    );
    assert_eq!(worded(&catalog, &device, Language::ZH, "probe"), "Probe");
    assert_eq!(worded(&catalog, &device, Language::ZH, "other"), "其他");
}

#[test]
fn a_widget_translation_short_of_a_plural_branch_is_kept_and_named_as_incomplete() -> R {
    let czech = Language::parse("cs")?;
    let packs = Root::new();
    packs.cldr("cs", &fixture_blob("cs"));
    let device = Translations::load(&[packs.path()]).0;
    let days = "{n, plural, one {{n} day} other {{n} days}}";
    let root = Root::new();
    root.write(
        "lang",
        "cs.json",
        &translator_file(&[(
            "short",
            days,
            Some("{n, plural, one {{n} den} other {{n} dní}}"),
        )]),
    );
    let catalog = catalog_of(&root.path().join("lang"), UID);
    let (_, report) = catalog.read(&device, czech);
    assert_eq!(
        report.incomplete,
        ["lang/cs.json: `short`: the plural on {n} lacks the `few` and `many` branches cs needs"],
        "{report}"
    );
    let values = Values::from([("n".to_owned(), Value::Integer(3))]);
    assert_eq!(
        catalog.format(&device, czech, "short", days, &values),
        "3 dní",
        "kept, its `few` number in the `other` form"
    );
    Ok(())
}

#[test]
fn english_that_does_not_parse_reads_as_the_widget_handed_it_over() {
    let (_root, lang_dir) = package(&[]);
    let catalog = catalog_of(&lang_dir, UID);
    assert_eq!(
        catalog.format(
            &device(),
            Language::ZH,
            "broken",
            "{count, plural",
            &Values::new()
        ),
        "{count, plural"
    );
}

/// What opens one level of a select, in two openers.
const SELECT_OPENING: &str = "{a,select,other{";
const LEVELS_OF_TWO_OPENERS: usize = 32;
const _: () = assert!(
    LEVELS_OF_TWO_OPENERS * 2 == MAX_PATTERN_OPENERS,
    "as many levels as the opener limit admits of a select, or of a tag with its closing one"
);

/// A select inside a select, `levels` deep and closed, the innermost reading `x`.
fn nested_selects(levels: usize) -> String {
    format!("{}x{}", SELECT_OPENING.repeat(levels), "}}".repeat(levels))
}

/// A tag inside a tag, `levels` deep and closed.
fn nested_tags(levels: usize) -> String {
    format!("{}x{}", "<a>".repeat(levels), "</a>".repeat(levels))
}

/// Deep enough to overflow a test thread's stack in the parser.
const OVERFLOWING_LEVELS: usize = 5_000;

/// Whether the parser was handed `pattern` and found it wanting,
/// as opposed to the pattern being kept from it.
fn refused_by_the_parser(pattern: &str) -> bool {
    crate::check_translation(None, pattern).is_err_and(|why| !why.contains("past the"))
}

#[test]
fn nesting_up_to_the_opener_limit_fits_the_stack_closed_or_not() {
    // The parser descends into every opener
    // before it finds the pattern unclosed.
    assert!(refused_by_the_parser(&"<a>".repeat(MAX_PATTERN_OPENERS)));
    assert!(refused_by_the_parser(
        &SELECT_OPENING.repeat(LEVELS_OF_TWO_OPENERS)
    ));

    // Closed, a tag parses into a whole tree,
    // which is then dropped level by level.
    let nested = crate::check_translation(None, &nested_tags(LEVELS_OF_TWO_OPENERS));
    assert!(nested.is_ok(), "{nested:?}");

    let (_root, lang_dir) = package(&[]);
    let catalog = catalog_of(&lang_dir, UID);
    let values = Values::from([("a".to_owned(), Value::String("o".to_owned()))]);
    assert_eq!(
        catalog.format(
            &device(),
            Language::EN_GB,
            "selects",
            &nested_selects(LEVELS_OF_TWO_OPENERS),
            &values
        ),
        "x",
        "parsed and formatted through every level"
    );
}

#[test]
fn english_past_the_opener_limit_is_never_parsed_and_reads_as_written() {
    let (_root, lang_dir) = package(&[]);
    let catalog = catalog_of(&lang_dir, UID);
    let english = "<a>".repeat(MAX_PATTERN_OPENERS + 1);
    assert_eq!(
        catalog.format(&device(), Language::ZH, "busy", &english, &Values::new()),
        english
    );
    assert_eq!(catalog.parsed(), 0, "kept from the parser");
}

#[test]
fn a_translator_file_may_hold_text_longer_than_a_widget_may_send() {
    let help_text = "字".repeat(1_000);
    assert!(help_text.len() > MAX_PATTERN_BYTES_SENT);
    let checked = crate::check_translation(None, &help_text);
    assert!(checked.is_ok(), "{checked:?}");
}

#[test]
fn english_past_the_byte_limit_is_never_parsed_and_reads_as_written() {
    let (_root, lang_dir) = package(&[]);
    let catalog = catalog_of(&lang_dir, UID);
    // No opener in it, so only its length keeps it from the parser.
    let english = "x".repeat(MAX_PATTERN_BYTES_SENT + 1);
    assert_eq!(
        catalog.format(&device(), Language::ZH, "long", &english, &Values::new()),
        english
    );
    assert_eq!(catalog.parsed(), 0, "kept from the parser");
}

#[test]
fn english_past_the_byte_limit_reads_as_written_in_one_part() {
    let (_root, lang_dir) = package(&[]);
    let catalog = catalog_of(&lang_dir, UID);
    let english = format!("<b>{}</b>", "x".repeat(MAX_PATTERN_BYTES_SENT));
    let parts = catalog.format_to_parts(
        &device(),
        Language::ZH,
        "long",
        &english,
        &Values::<String>::new(),
    );
    assert_eq!(parts, [Part::Literal(english)]);
    assert_eq!(catalog.parsed(), 0, "kept from the parser");
}

#[test]
fn a_translation_or_its_source_past_a_limit_is_named_and_left_out() {
    let deep = nested_tags(OVERFLOWING_LEVELS);
    let busy = "<a>".repeat(MAX_PATTERN_OPENERS + 1);
    let (_root, lang_dir) = package(&[
        ("translation", "Deep", Some(&deep)),
        ("source", &deep, Some("探针")),
        ("openers", "Busy", Some(&busy)),
        ("probe", "Probe", Some("探针")),
    ]);
    let catalog = catalog_of(&lang_dir, UID);
    let device = device();
    let (_, report) = catalog.read(&device, Language::ZH);
    let invalid = report.invalid.join("\n");
    let bytes = deep.len();
    for finding in [
        format!("`translation`: it holds {bytes} bytes, past the {MAX_PATTERN_BYTES_FILED} it may"),
        format!(
            "`source`: its source holds {bytes} bytes, past the {MAX_PATTERN_BYTES_FILED} it may"
        ),
        format!(
            "`openers`: it holds {} of `{{` and `<`, past the {MAX_PATTERN_OPENERS} it may",
            MAX_PATTERN_OPENERS + 1
        ),
    ] {
        assert!(invalid.contains(&finding), "{finding}: {report}");
    }
    assert_eq!(worded(&catalog, &device, Language::ZH, "probe"), "探针");
}

#[test]
fn a_shared_catalog_reads_through_the_holder_that_asked_last() {
    const SAME_CONTENT: Digest = [7; 32];
    let text = translator_file(&[("probe", "Probe", Some("探针"))]);
    let old_package_is_there = Arc::new(AtomicBool::new(true));
    let from_the_old_package = {
        let (text, there) = (text.clone(), old_package_is_there.clone());
        TranslatorFile::new("zh", SAME_CONTENT, move || {
            if there.load(Ordering::Relaxed) {
                Ok(text.clone().into_bytes())
            } else {
                Err("its package was removed".to_owned())
            }
        })
    };
    let from_the_new_package =
        TranslatorFile::new("zh", SAME_CONTENT, move || Ok(text.clone().into_bytes()));
    let device = device();

    let old_slot = WidgetCatalog::shared(Some(UID), vec![from_the_old_package]);
    assert_eq!(worded(&old_slot, &device, Language::ZH, "probe"), "探针");
    let new_slot = WidgetCatalog::shared(Some(UID), vec![from_the_new_package]);
    assert!(Arc::ptr_eq(&old_slot, &new_slot));

    old_package_is_there.store(false, Ordering::Relaxed);
    // Another language and back, which reads the package again.
    assert_eq!(
        worded(&old_slot, &device, Language::EN_GB, "probe"),
        "Probe"
    );
    assert_eq!(worded(&old_slot, &device, Language::ZH, "probe"), "探针");
}

#[test]
fn widgets_of_no_uid_and_no_file_share_nothing() {
    let one = WidgetCatalog::shared(None, Vec::new());
    let another = WidgetCatalog::shared(None, Vec::new());
    assert!(!Arc::ptr_eq(&one, &another));
    let (read, report) = one.read(&device(), Language::ZH);
    assert!(
        !read.contains_locale(Language::ZH.tag()),
        "it is of no package, and reads nothing"
    );
    assert!(report.is_clean(), "{report:?}");
}

#[test]
fn every_holder_of_a_package_shares_its_catalog() {
    let text = translator_file(&[("probe", "Probe", Some("探针"))]);
    let package = || vec![file("zh", &text)];
    let first = WidgetCatalog::shared(Some(UID), package());
    assert!(Arc::ptr_eq(
        &first,
        &WidgetCatalog::shared(Some(UID), package())
    ));
    assert!(
        !Arc::ptr_eq(&first, &WidgetCatalog::shared(Some(ANOTHER_UID), package())),
        "a pack files its translations by uid, so another uid is another catalog"
    );
    assert!(
        !Arc::ptr_eq(&first, &WidgetCatalog::shared(None, package())),
        "a widget of no known uid takes nothing from a pack"
    );
    let upgraded = translator_file(&[("probe", "Probe", Some("探头"))]);
    assert!(
        !Arc::ptr_eq(
            &first,
            &WidgetCatalog::shared(Some(UID), vec![file("zh", &upgraded)])
        ),
        "a file of other content is another package's"
    );
    assert!(
        !Arc::ptr_eq(
            &first,
            &WidgetCatalog::shared(Some(UID), vec![file("zh-SG", &text)])
        ),
        "as is the same content for another language"
    );
    let regional = translator_file(&[("probe", "Probe", Some("探头"))]);
    let one_way =
        WidgetCatalog::shared(Some(UID), vec![file("zh", &text), file("zh-SG", &regional)]);
    let the_other =
        WidgetCatalog::shared(Some(UID), vec![file("zh-SG", &regional), file("zh", &text)]);
    assert!(
        Arc::ptr_eq(&one_way, &the_other),
        "the order its files are handed over in tells no package from another"
    );
}

#[test]
fn a_translator_file_past_the_size_limit_is_named_and_never_parsed() {
    const NO_UTF_8: u8 = 0xFF;
    let too_long = MAX_TRANSLATOR_FILE_BYTES + 1;
    let device = device();

    // Bytes no text has: read as text or parsed, the finding would say so.
    let unreadable_if_read =
        TranslatorFile::new("zh", [1; 32], move || Ok(vec![NO_UTF_8; too_long]));
    let catalog = WidgetCatalog::shared(Some(UID), vec![unreadable_if_read]);
    let (_, report) = catalog.read(&device, Language::ZH);
    assert_eq!(
        skipped(&report),
        format!(
            "lang/zh.json: {too_long} bytes, past the {MAX_TRANSLATOR_FILE_BYTES} a translator file may have"
        )
    );
    assert!(report.invalid.is_empty(), "{report}");
    assert_eq!(worded(&catalog, &device, Language::ZH, "probe"), "Probe");

    // A sound file, padded with the whitespace JSON allows after its value.
    let sound = translator_file(&[("probe", "Probe", Some("探针"))]);
    let padded = format!(
        "{sound}{}",
        " ".repeat(MAX_TRANSLATOR_FILE_BYTES - sound.len())
    );
    let longest = WidgetCatalog::shared(Some(UID), vec![file("zh", &padded)]);
    assert_eq!(
        worded(&longest, &device, Language::ZH, "probe"),
        "探针",
        "a file of exactly the limit is parsed"
    );
}

#[test]
fn a_widget_of_no_known_uid_is_worded_by_its_package_and_no_pack() {
    let (_root, lang_dir) = package(&[("probe", "Probe", Some("探针"))]);
    let later = Root::new();
    later.write(
        "zh",
        &format!("widgets/{UID}.json"),
        &translator_file(&[("probe", "Probe", Some("探头"))]),
    );
    let (device, report) = Translations::load(&[profile(), later.path()]);
    assert!(report.is_clean(), "{report}");
    assert_eq!(
        worded(&catalog_of(&lang_dir, UID), &device, Language::ZH, "probe"),
        "探头",
        "the pack's, found by the uid"
    );
    let unknown = WidgetCatalog::shared(None, files_in(&lang_dir));
    assert_eq!(
        worded(&unknown, &device, Language::ZH, "probe"),
        "探针",
        "the package's own"
    );
}

#[test]
fn a_package_is_read_once_until_the_translations_load_again() {
    let (root, lang_dir) = package(&[("probe", "Probe", Some("探针"))]);
    let catalog = catalog_of(&lang_dir, UID);
    let device = device();
    assert_eq!(worded(&catalog, &device, Language::ZH, "probe"), "探针");

    root.write(
        "lang",
        "zh.json",
        &translator_file(&[("probe", "Probe", Some("探头"))]),
    );
    assert_eq!(
        worded(&catalog, &device, Language::ZH, "probe"),
        "探针",
        "no read per message"
    );
    assert_eq!(
        worded(&catalog, &self::device(), Language::ZH, "probe"),
        "探头",
        "a later load of the translations reads the package again"
    );
}

#[test]
fn a_message_kept_from_formatjs_does_not_start_a_full_cache_over() {
    let (_root, lang_dir) = package(&[]);
    let catalog = catalog_of(&lang_dir, UID);
    let device = device();
    let panics = PANICS_ON_SKELETON;
    let _ = catalog.format(&device, Language::ZH, panics, panics, &Values::new());
    // Past the cap once, so the message is kept from formatjs and no longer counted,
    // then up to the cap again.
    for sent in 0..2 * MAX_PARSED_PATTERNS - 1 {
        let english = format!("Pattern {sent}");
        let _ = catalog.format(&device, Language::ZH, &english, &english, &Values::new());
    }
    assert_eq!(catalog.parsed(), MAX_PARSED_PATTERNS, "the cap is reached");
    let _ = catalog.format(&device, Language::ZH, panics, panics, &Values::new());
    assert_eq!(
        catalog.parsed(),
        MAX_PARSED_PATTERNS,
        "asked again, it is turned away without the cache starting over"
    );
}

#[test]
fn the_parse_cache_starts_over_past_its_cap_without_reading_the_package_again() {
    let (root, lang_dir) = package(&[("probe", "Probe", Some("探针"))]);
    let catalog = catalog_of(&lang_dir, UID);
    let device = device();
    assert_eq!(worded(&catalog, &device, Language::ZH, "probe"), "探针");
    root.write("lang", "zh.json", "[");

    for sent in 1..MAX_PARSED_PATTERNS {
        let english = format!("Pattern {sent}");
        let _ = catalog.format(&device, Language::ZH, &english, &english, &Values::new());
    }
    assert_eq!(catalog.parsed(), MAX_PARSED_PATTERNS, "the cap is reached");
    let _ = catalog.format(
        &device,
        Language::ZH,
        "one more",
        "One more",
        &Values::new(),
    );
    assert_eq!(catalog.parsed(), 1, "the cache started over");
    assert_eq!(
        worded(&catalog, &device, Language::ZH, "probe"),
        "探针",
        "the messages read before are kept"
    );
}
