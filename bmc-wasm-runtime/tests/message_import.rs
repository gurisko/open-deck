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

//! The message import, asked by a probe widget
//! for each case and checked inside it.

use core::fmt::Write;
use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};

use bmc_intl::{Language, Translations};
use bmc_ui::{
    DisplayShape, PackageAssetId, PackageAssetKind, PackageAssetRef, TranslatorAsset, ViewportShape,
};
use bmc_wasm_assets::package_asset_id;
use bmc_wasm_protocol::message::{
    Part, REQUEST_MAX_LEN, Request, Value, encode_parts, encode_request,
};
use bmc_wasm_protocol::{PROTOCOL_VERSION, version_pack};
use bmc_wasm_runtime::{
    PackageAssetStore, RuntimeConfig, RuntimeDisplayInfo, SystemSettings, SystemSnapshot,
    WasmWidgetRuntime,
};
use indoc::{formatdoc, writedoc};

const UID: &str = "0b5f6a3e-7c2d-4b91-a8e4-5f1c3d9b2a60";
const PAGE: usize = 65_536;
/// Where the import leaves its answer.
const OUT: usize = 0;
/// The room the answer is given there.
const OUT_ROOM: usize = 1_024;

const PROBES: &str = "{count, plural, one {{count} probe} other {{count} probes}}";

/// One call of an import, and the bytes it must leave
/// at `OUT`, or `None` for a refusal.
struct Case {
    what: &'static str,
    call: Call,
    request: Vec<u8>,
    expected: Option<Vec<u8>>,
}

/// Which import a case asks.
#[derive(Clone, Copy)]
enum Call {
    /// `host_format_message`, answering text.
    Message,
    /// `host_format_message_parts`, answering encoded parts.
    Parts,
}

impl Call {
    fn func(self) -> &'static str {
        match self {
            Self::Message => "$message",
            Self::Parts => "$parts",
        }
    }
}

fn encoded(id: &str, english: &str, values: Vec<(&str, Value<'_>)>) -> Vec<u8> {
    let request = Request {
        id: id.into(),
        default_message: english.into(),
        values: values
            .into_iter()
            .map(|(name, value)| (name.into(), value))
            .collect(),
    };
    encode_request(&request).expect("BUG: the case fits its prefixes")
}

fn asking(
    what: &'static str,
    id: &str,
    english: &str,
    values: Vec<(&str, Value<'_>)>,
    expected: &'static str,
) -> Case {
    Case {
        what,
        call: Call::Message,
        request: encoded(id, english, values),
        expected: Some(expected.as_bytes().to_vec()),
    }
}

fn asking_parts(
    what: &'static str,
    id: &str,
    english: &str,
    values: Vec<(&str, Value<'_>)>,
    expected: &[Part<'_>],
) -> Case {
    Case {
        what,
        call: Call::Parts,
        request: encoded(id, english, values),
        expected: Some(encode_parts(expected).expect("BUG: the parts fit their prefixes")),
    }
}

fn data(wat: &mut String, at: usize, bytes: &[u8]) {
    if bytes.is_empty() {
        return;
    }
    let mut escaped = String::new();
    for byte in bytes {
        write!(escaped, "\\{byte:02x}").expect("BUG: writing to a String");
    }
    writeln!(wat, r#"(data (i32.const {at}) "{escaped}")"#).expect("BUG: writing to a String");
}

/// A widget with one export per case, answering 1
/// where the import left what the case expects.
fn probe_wat(cases: &[Case]) -> String {
    probe_wat_registering(&[], cases)
}

/// As [`probe_wat`], with an export `register` that hands the host each of `files`,
/// a language and its asset, and answers how many it refused.
fn probe_wat_registering(files: &[(&str, PackageAssetId)], cases: &[Case]) -> String {
    let mut body = String::new();
    let mut at = OUT + OUT_ROOM;
    let mut registrations = String::new();
    for (language, asset) in files {
        let reference = PackageAssetRef::new(PackageAssetKind::TranslatorFile, *asset);
        let (language_at, reference_at) = (at, at + language.len());
        data(&mut body, language_at, language.as_bytes());
        data(&mut body, reference_at, reference.as_bytes());
        at = reference_at + reference.as_bytes().len();
        writedoc!(
            registrations,
            "
            (local.set $refused (i32.sub (local.get $refused)
              (call $register (i32.const {language_at}) (i32.const {len}) (i32.const {reference_at}))))
            ",
            len = language.len()
        )
        .expect("BUG: writing to a String");
    }
    writedoc!(
        body,
        "
        (func (export \"register\") (result i32) (local $refused i32)
        {registrations}(local.get $refused))
        "
    )
    .expect("BUG: writing to a String");
    for (index, case) in cases.iter().enumerate() {
        let request_at = at;
        data(&mut body, request_at, &case.request);
        at += case.request.len();
        let call = formatdoc!(
            "
            (call {func} (i32.const {request_at}) (i32.const {len})
                (i32.const {OUT}) (i32.const {OUT_ROOM}))",
            func = case.call.func(),
            len = case.request.len()
        );
        let check = match &case.expected {
            Some(answer) => {
                let expected_at = at;
                data(&mut body, expected_at, answer);
                at += answer.len();
                formatdoc!(
                    "
                    (if (result i32) (i32.eq (local.get $len) (i32.const {len}))
                      (then (call $same (i32.const {OUT}) (i32.const {expected_at}) (i32.const {len})))
                      (else (i32.const 0)))",
                    len = answer.len()
                )
            }
            None => "(i32.eq (local.get $len) (i32.const -1))".to_owned(),
        };
        writedoc!(
            body,
            "
            (func (export \"case_{index}\") (result i32) (local $len i32)
              (local.set $len {call})
              {check})
            "
        )
        .expect("BUG: writing to a String");
    }
    formatdoc!(
        r#"
        (module
          (import "env" "host_format_message"
            (func $message (param i32 i32 i32 i32) (result i32)))
          (import "env" "host_format_message_parts"
            (func $parts (param i32 i32 i32 i32) (result i32)))
          (import "env" "host_register_translator_file"
            (func $register (param i32 i32 i32) (result i32)))

          (memory (export "memory") {pages})

          (func (export "__bmc_sdk_init") (result i64)
            i64.const {protocol})

          (func (export "render") (param i32))

          (func $same (param $a i32) (param $b i32) (param $len i32) (result i32)
            (block $differ
              (loop $next
                (if (i32.eqz (local.get $len)) (then (return (i32.const 1))))
                (br_if $differ
                  (i32.ne (i32.load8_u (local.get $a)) (i32.load8_u (local.get $b))))
                (local.set $a (i32.add (local.get $a) (i32.const 1)))
                (local.set $b (i32.add (local.get $b) (i32.const 1)))
                (local.set $len (i32.sub (local.get $len) (i32.const 1)))
                (br $next)))
            i32.const 0)
        {body})
        "#,
        pages = at.div_ceil(PAGE),
        protocol = version_pack(PROTOCOL_VERSION),
    )
}

/// A widget of `package`, or one run outside any, as a runtime's default config has it.
fn runtime(wat: &str, package: Option<&Package>, language: Language) -> WasmWidgetRuntime {
    let mut config = RuntimeConfig {
        system: SystemSnapshot {
            settings: SystemSettings {
                language,
                ..SystemSettings::default()
            },
            ..SystemSnapshot::default()
        },
        ..RuntimeConfig::default()
    };
    if let Some(package) = package {
        config.widget_uid = Some(UID.parse().expect("BUG: the probe's uid is canonical"));
        config.package_assets = Some(PackageAssetStore::new(package.root.path()));
    }
    let wasm = wat::parse_str(wat).expect("BUG: probe WAT must parse");
    WasmWidgetRuntime::new(
        &wasm,
        480,
        480,
        ViewportShape::Rectangular,
        RuntimeDisplayInfo {
            width: 480,
            height: 480,
            shape: DisplayShape::Rectangular,
            dpi: 220,
        },
        chrono::Local::now().fixed_offset(),
        config,
    )
    .expect("BUG: the probe must instantiate")
}

fn assert_each_case_holds(cases: &[Case], runtime: &mut WasmWidgetRuntime) {
    for (index, case) in cases.iter().enumerate() {
        assert_eq!(
            runtime.call_export_i32(&format!("case_{index}")),
            Some(1),
            "{}",
            case.what
        );
    }
}

/// Held by a test for as long as it relies on the translations it installed:
/// they are the process's, and plain `cargo test` runs tests as its threads.
static TRANSLATIONS: Mutex<()> = Mutex::new(());

fn install_the_profiles_languages() -> MutexGuard<'static, ()> {
    let installed = TRANSLATIONS.lock().unwrap_or_else(PoisonError::into_inner);
    let profile = bmc_intl::packs::profile_root(&Path::new(env!("CARGO_MANIFEST_DIR")).join(".."));
    Translations::install(Translations::load(&[profile]).0);
    installed
}

/// A package's asset store, laid out as the extraction tool lays one out,
/// and the translator files the widget names, each a language and its asset.
struct Package {
    root: tempfile::TempDir,
    files: Vec<(&'static str, PackageAssetId)>,
}

/// A translator file translating `PROBES` into Chinese under the id `active`.
fn chinese() -> String {
    format!(
        r#"{{"active": {{"source": "{PROBES}", "translation": "{{count, plural, other {{{{count}} 个探针}}}}"}}}}"#
    )
}

/// A package of `files`, each the language the widget names it by,
/// the language its asset carries, and the file.
fn package_of(files: &[(&'static str, &str, String)]) -> Package {
    let root = tempfile::tempdir().expect("BUG: a temporary directory");
    let kind = PackageAssetKind::TranslatorFile;
    let dir = root.path().join("v1").join(kind.as_str());
    std::fs::create_dir_all(&dir).expect("BUG: the root was just made");
    let files = files
        .iter()
        .map(|(named, carried, file)| {
            let bytes = TranslatorAsset {
                language: carried,
                file: file.as_bytes(),
            }
            .to_bytes()
            .expect("BUG: the language fits its length");
            let asset = package_asset_id(kind, &bytes);
            std::fs::write(dir.join(format!("{asset}.asset")), &bytes)
                .expect("BUG: the directory was just made");
            (*named, asset)
        })
        .collect();
    Package { root, files }
}

/// A package translating `PROBES` into Chinese.
fn package() -> Package {
    package_of(&[("zh", "zh", chinese())])
}

/// A probe of `package` and `cases`, its files handed to the host.
fn registered(package: &Package, cases: &[Case], language: Language) -> WasmWidgetRuntime {
    let mut runtime = runtime(
        &probe_wat_registering(&package.files, cases),
        Some(package),
        language,
    );
    assert_eq!(
        runtime.call_export_i32("register"),
        Some(0),
        "the host takes every file"
    );
    runtime
}

#[test]
fn a_widget_reads_its_message_in_the_device_language() {
    let _installed = install_the_profiles_languages();
    let package = package();
    let cases = [
        asking(
            "a message its package translates",
            "active",
            PROBES,
            vec![("count", Value::Integer(1))],
            "1 个探针",
        ),
        asking(
            "a message nothing translates",
            "named",
            "Probe {name}",
            vec![("name", Value::Text("x7".into()))],
            "Probe x7",
        ),
    ];
    let mut runtime = registered(&package, &cases, Language::ZH);
    assert_each_case_holds(&cases, &mut runtime);
}

#[test]
fn a_packs_file_under_the_widgets_uid_words_over_its_package() {
    let _installed = TRANSLATIONS.lock().unwrap_or_else(PoisonError::into_inner);
    let packed = tempfile::tempdir().expect("BUG: a temporary directory");
    let widgets = packed.path().join("zh").join("widgets");
    std::fs::create_dir_all(&widgets).expect("BUG: the root was just made");
    std::fs::write(
        widgets.join(format!("{UID}.json")),
        format!(
            r#"{{"active": {{"source": "{PROBES}", "translation": "{{count, plural, other {{{{count}} 个探头}}}}"}}}}"#
        ),
    )
    .expect("BUG: the directory was just made");
    let profile = bmc_intl::packs::profile_root(&Path::new(env!("CARGO_MANIFEST_DIR")).join(".."));
    let (translations, report) = Translations::load(&[profile, packed.path().to_owned()]);
    assert!(report.is_clean(), "{report}");
    Translations::install(translations);
    let cases = [asking(
        "a message both the pack and the package translate",
        "active",
        PROBES,
        vec![("count", Value::Integer(1))],
        "1 个探头",
    )];
    let mut runtime = registered(&package(), &cases, Language::ZH);
    assert_each_case_holds(&cases, &mut runtime);
}

#[test]
fn a_widget_outside_a_package_reads_its_english() {
    let _installed = install_the_profiles_languages();
    let cases = [asking(
        "a message with a count",
        "active",
        PROBES,
        vec![("count", Value::Integer(1))],
        "1 probe",
    )];
    let mut runtime = runtime(&probe_wat(&cases), None, Language::ZH);
    assert_each_case_holds(&cases, &mut runtime);
}

#[test]
fn a_whole_number_past_what_a_signed_one_holds_reaches_the_message_whole() {
    let _installed = install_the_profiles_languages();
    let cases = [asking(
        "a value no signed integer holds",
        "hashes",
        "{n} hashes",
        vec![("n", Value::Unsigned(u64::MAX))],
        "18446744073709551615 hashes",
    )];
    let mut runtime = runtime(&probe_wat(&cases), None, Language::EN);
    assert_each_case_holds(&cases, &mut runtime);
}

#[test]
fn a_file_registered_twice_still_translates() {
    let _installed = install_the_profiles_languages();
    let cases = [asking(
        "a message its file translates",
        "active",
        PROBES,
        vec![("count", Value::Integer(1))],
        "1 个探针",
    )];
    let mut twice = package();
    twice.files.push(twice.files[0]);
    let mut runtime = registered(&twice, &cases, Language::ZH);
    assert_each_case_holds(&cases, &mut runtime);
}

#[test]
fn a_file_whose_asset_is_for_another_language_is_not_read() {
    let _installed = install_the_profiles_languages();
    let cases = [asking(
        "a message its only file would translate",
        "active",
        PROBES,
        vec![("count", Value::Integer(1))],
        "1 probe",
    )];
    // Named `zh` by the widget, and its bytes are the file for `zh-SG`.
    let mislabelled = package_of(&[("zh", "zh-SG", chinese())]);
    let mut runtime = registered(&mislabelled, &cases, Language::ZH);
    assert_each_case_holds(&cases, &mut runtime);
}

#[test]
fn a_registration_of_no_translator_file_or_no_language_is_refused() {
    const LANGUAGE_AT: usize = 1_024;
    const REFERENCE_AT: usize = 1_032;
    const FILE_AT: usize = 1_088;
    const NO_UTF_8_AT: usize = 1_136;
    let icon = PackageAssetRef::new(PackageAssetKind::Svg, PackageAssetId::from_bytes([1; 32]));
    let file = PackageAssetRef::new(
        PackageAssetKind::TranslatorFile,
        PackageAssetId::from_bytes([1; 32]),
    );
    let mut segments = String::new();
    data(&mut segments, LANGUAGE_AT, b"zh");
    data(&mut segments, REFERENCE_AT, icon.as_bytes());
    data(&mut segments, FILE_AT, file.as_bytes());
    data(&mut segments, NO_UTF_8_AT, b"\xFF\xFE");
    let wat = formatdoc!(
        r#"
        (module
          (import "env" "host_register_translator_file"
            (func $register (param i32 i32 i32) (result i32)))
          (memory (export "memory") 1)
          (func (export "__bmc_sdk_init") (result i64)
            i64.const {protocol})
          (func (export "render") (param i32))
        {segments}
          (func (export "an_icon") (result i32)
            (call $register (i32.const {LANGUAGE_AT}) (i32.const 2) (i32.const {REFERENCE_AT})))
          (func (export "past_the_end") (result i32)
            (call $register (i32.const {LANGUAGE_AT}) (i32.const 2) (i32.const {PAGE})))
          (func (export "a_language_past_the_end") (result i32)
            (call $register (i32.const {language_at_the_end}) (i32.const 2) (i32.const {FILE_AT})))
          (func (export "a_language_that_is_no_text") (result i32)
            (call $register (i32.const {NO_UTF_8_AT}) (i32.const 2) (i32.const {FILE_AT})))
          (func (export "a_language_of_no_bytes") (result i32)
            (call $register (i32.const {LANGUAGE_AT}) (i32.const 0) (i32.const {FILE_AT})))
          (func (export "a_sound_one") (result i32)
            (call $register (i32.const {LANGUAGE_AT}) (i32.const 2) (i32.const {FILE_AT}))))
        "#,
        protocol = version_pack(PROTOCOL_VERSION),
        language_at_the_end = PAGE - 1,
    );
    let mut runtime = runtime(&wat, None, Language::EN_GB);
    let refused = [
        ("an_icon", "a reference to an asset of another kind"),
        ("past_the_end", "a reference past the end of memory"),
        (
            "a_language_past_the_end",
            "a language past the end of memory",
        ),
        ("a_language_that_is_no_text", "a language that is not UTF-8"),
        ("a_language_of_no_bytes", "a language of no bytes"),
    ];
    for (export, what) in refused {
        assert_eq!(runtime.call_export_i32(export), Some(-1), "{what}");
    }
    assert_eq!(
        runtime.call_export_i32("a_sound_one"),
        Some(0),
        "the same file and language, sound"
    );
}

#[test]
fn a_widget_whose_slot_has_no_asset_store_reads_its_english() {
    let _installed = install_the_profiles_languages();
    let cases = [asking(
        "a message its file would translate",
        "active",
        PROBES,
        vec![("count", Value::Integer(1))],
        "1 probe",
    )];
    let package = package();
    // Its files named to the host, and no store to load them from.
    let mut runtime = runtime(
        &probe_wat_registering(&package.files, &cases),
        None,
        Language::ZH,
    );
    assert_eq!(
        runtime.call_export_i32("register"),
        Some(0),
        "taken, and no trap"
    );
    assert_each_case_holds(&cases, &mut runtime);
}

#[test]
fn a_language_longer_than_a_translator_asset_carries_is_refused() {
    const REFERENCE_AT: usize = 1_024;
    const LANGUAGE_AT: usize = 2_048;
    let file = PackageAssetRef::new(
        PackageAssetKind::TranslatorFile,
        PackageAssetId::from_bytes([1; 32]),
    );
    let longest = TranslatorAsset::MAX_LANGUAGE_LEN;
    let mut segments = String::new();
    data(&mut segments, REFERENCE_AT, file.as_bytes());
    data(
        &mut segments,
        LANGUAGE_AT,
        "x".repeat(longest + 1).as_bytes(),
    );
    let register = |len: usize| {
        format!(
            "(call $register (i32.const {LANGUAGE_AT}) (i32.const {len}) (i32.const {REFERENCE_AT}))"
        )
    };
    let wat = formatdoc!(
        r#"
        (module
          (import "env" "host_register_translator_file"
            (func $register (param i32 i32 i32) (result i32)))
          (memory (export "memory") 1)
          (func (export "__bmc_sdk_init") (result i64)
            i64.const {protocol})
          (func (export "render") (param i32))
        {segments}
          (func (export "longest") (result i32) {at_the_limit})
          (func (export "too_long") (result i32) {past_it}))
        "#,
        protocol = version_pack(PROTOCOL_VERSION),
        at_the_limit = register(longest),
        past_it = register(longest + 1),
    );
    let mut runtime = runtime(&wat, None, Language::EN_GB);
    assert_eq!(runtime.call_export_i32("longest"), Some(0), "taken");
    assert_eq!(
        runtime.call_export_i32("too_long"),
        Some(-1),
        "one byte more"
    );
}

#[test]
fn a_message_is_worded_in_the_language_of_the_call() {
    let _installed = install_the_profiles_languages();
    let package = package();
    let count = || vec![("count", Value::Integer(1))];
    let cases = [
        asking("started in English", "active", PROBES, count(), "1 probe"),
        asking("set to Chinese", "active", PROBES, count(), "1 个探针"),
    ];
    let mut runtime = registered(&package, &cases, Language::EN_GB);
    assert_eq!(
        runtime.call_export_i32("case_0"),
        Some(1),
        "{}",
        cases[0].what
    );

    runtime.deliver_system_update(SystemSnapshot {
        settings: SystemSettings {
            language: Language::ZH,
            ..SystemSettings::default()
        },
        ..SystemSnapshot::default()
    });
    assert_eq!(
        runtime.call_export_i32("case_1"),
        Some(1),
        "{}",
        cases[1].what
    );
}

#[test]
fn an_answer_longer_than_its_room_gets_what_fits_and_the_length_to_ask_for() {
    const REQUEST_AT: usize = 1_024;
    const ROOM: usize = 2;
    const ANSWER: &str = "Probe x7";
    let asked = asking(
        "an answer longer than its room",
        "named",
        "Probe {name}",
        vec![("name", Value::Text("x7".into()))],
        ANSWER,
    );
    let mut request = String::new();
    data(&mut request, REQUEST_AT, &asked.request);
    let wat = formatdoc!(
        r#"
        (module
          (import "env" "host_format_message"
            (func $message (param i32 i32 i32 i32) (result i32)))
          (memory (export "memory") 1)
          (func (export "__bmc_sdk_init") (result i64)
            i64.const {protocol})
          (func (export "render") (param i32))
        {request}
          (func (export "asked") (result i32)
            (call $message (i32.const {REQUEST_AT}) (i32.const {len})
              (i32.const {OUT}) (i32.const {ROOM})))
          (func (export "in_the_room") (result i32)
            (i32.load16_u (i32.const {OUT})))
          (func (export "after_the_room") (result i32)
            (i32.load8_u (i32.const {after}))))
        "#,
        protocol = version_pack(PROTOCOL_VERSION),
        len = asked.request.len(),
        after = OUT + ROOM,
    );
    let mut runtime = runtime(&wat, None, Language::EN_GB);
    assert_eq!(
        runtime.call_export_i32("asked"),
        i32::try_from(ANSWER.len()).ok(),
        "the whole answer's length, for the widget to ask again with"
    );
    let fits = ANSWER.as_bytes().first_chunk::<ROOM>().copied();
    assert_eq!(
        runtime.call_export_i32("in_the_room"),
        fits.map(u16::from_le_bytes).map(i32::from),
        "what fits is written"
    );
    assert_eq!(
        runtime.call_export_i32("after_the_room"),
        Some(0),
        "nothing is written past the room"
    );
}

#[test]
fn of_two_values_of_one_name_the_later_is_worded() {
    let cases = [asking(
        "a name given twice",
        "twice",
        "{n}",
        vec![("n", Value::Integer(1)), ("n", Value::Integer(2))],
        "2",
    )];
    let mut runtime = runtime(&probe_wat(&cases), None, Language::EN_GB);
    assert_each_case_holds(&cases, &mut runtime);
}

#[test]
fn a_flag_picks_a_select_branch_and_prints_true_or_nothing_on_its_own() {
    const BRANCHING: &str = "{on, select, true {set} false {clear} other {neither}}";
    let flag = |on| vec![("on", Value::Flag(on))];
    let cases = [
        asking("set, in a select", "select", BRANCHING, flag(true), "set"),
        asking(
            "clear, in a select",
            "select",
            BRANCHING,
            flag(false),
            "clear",
        ),
        asking("set, on its own", "bare", "[{on}]", flag(true), "[true]"),
        asking("clear, on its own", "bare", "[{on}]", flag(false), "[]"),
    ];
    let mut runtime = runtime(&probe_wat(&cases), None, Language::EN_GB);
    assert_each_case_holds(&cases, &mut runtime);
}

#[test]
fn bytes_that_are_no_request_are_refused() {
    const UNKNOWN_KIND: u8 = 6;
    let sound = asking(
        "a flag, sound",
        "x",
        "ok",
        vec![("n", Value::Flag(true))],
        "ok",
    );
    let mut unknown_tag = sound.request.clone();
    let tag = unknown_tag.len() - 2;
    unknown_tag[tag] = UNKNOWN_KIND;
    let cases = [
        sound,
        Case {
            what: "the same with a tag no value has",
            call: Call::Message,
            request: unknown_tag,
            expected: None,
        },
        Case {
            what: "a request cut short",
            call: Call::Message,
            request: vec![0],
            expected: None,
        },
    ];
    let mut runtime = runtime(&probe_wat(&cases), None, Language::EN_GB);
    assert_each_case_holds(&cases, &mut runtime);
}

#[test]
fn a_request_past_the_end_of_memory_is_refused() {
    const LEN: usize = 64;
    /// As many zero bytes as a sound request of nothing is long:
    /// a read cut to what memory holds would be answered, and not refused.
    const SOUND_IF_CUT: usize = 5;
    let of_nothing = encode_request(&Request {
        id: "".into(),
        default_message: "".into(),
        values: Vec::new(),
    });
    assert_eq!(
        of_nothing.as_deref(),
        Some(&[0; SOUND_IF_CUT][..]),
        "BUG: the bytes memory ends on are no longer a sound request"
    );
    let wat = formatdoc!(
        r#"
        (module
          (import "env" "host_format_message"
            (func $message (param i32 i32 i32 i32) (result i32)))
          (memory (export "memory") 1)
          (func (export "__bmc_sdk_init") (result i64)
            i64.const {protocol})
          (func (export "render") (param i32))
          (func (export "asked") (result i32)
            (call $message (i32.const {at}) (i32.const {LEN})
              (i32.const {OUT}) (i32.const {OUT_ROOM}))))
        "#,
        protocol = version_pack(PROTOCOL_VERSION),
        at = PAGE - SOUND_IF_CUT,
    );
    let mut runtime = runtime(&wat, None, Language::EN_GB);
    assert_eq!(
        runtime.call_export_i32("asked"),
        Some(-1),
        "a refusal, and the widget lives"
    );
}

/// A sound request of `len` bytes, most of them
/// a value its English does not use.
fn request_of(len: usize) -> Vec<u8> {
    let with_text = |text: &str| {
        let request = Request {
            id: "long".into(),
            default_message: "ok".into(),
            values: vec![("unused".into(), Value::Text(text.into()))],
        };
        encode_request(&request).expect("BUG: the text fits its prefix")
    };
    let overhead = with_text("").len();
    let request = with_text(&"x".repeat(len - overhead));
    assert_eq!(request.len(), len, "BUG: the padding misses the length");
    request
}

#[test]
fn a_request_longer_than_a_host_reads_is_refused() {
    let cases = [
        Case {
            what: "the longest a host reads",
            call: Call::Message,
            request: request_of(REQUEST_MAX_LEN),
            expected: Some(b"ok".to_vec()),
        },
        Case {
            what: "one byte more",
            call: Call::Message,
            request: request_of(REQUEST_MAX_LEN + 1),
            expected: None,
        },
    ];
    let mut runtime = runtime(&probe_wat(&cases), None, Language::EN_GB);
    assert_each_case_holds(&cases, &mut runtime);
}

#[test]
fn each_message_is_worded_by_the_translations_in_effect() {
    let _installed = install_the_profiles_languages();
    let package = package();
    let count = || vec![("count", Value::Integer(1))];
    let cases = [
        asking("with the pack", "active", PROBES, count(), "1 个探针"),
        asking("without it", "active", PROBES, count(), "1 probe"),
    ];
    let mut runtime = registered(&package, &cases, Language::ZH);
    assert_eq!(
        runtime.call_export_i32("case_0"),
        Some(1),
        "{}",
        cases[0].what
    );

    Translations::install(Translations::load(&[]).0);
    assert_eq!(
        runtime.call_export_i32("case_1"),
        Some(1),
        "{}",
        cases[1].what
    );
}

const SWIPE: &str = "Then <b>swipe</b>";

fn tagged_and_slotted() -> Vec<(&'static str, Value<'static>)> {
    vec![("b", Value::Tag), ("ago", Value::Slot)]
}

#[test]
fn a_message_drawn_as_one_paragraph_is_answered_in_parts() {
    let cases = [asking_parts(
        "a tag and a slot",
        "parts",
        "Then <b>swipe</b> {ago}",
        tagged_and_slotted(),
        &[
            Part::Text("Then ".into()),
            Part::Open(0),
            Part::Text("swipe".into()),
            Part::Close,
            Part::Text(" ".into()),
            Part::Slot(1),
        ],
    )];
    let mut runtime = runtime(&probe_wat(&cases), None, Language::EN_GB);
    assert_each_case_holds(&cases, &mut runtime);
}

#[test]
fn a_translation_moves_the_parts_a_tag_wraps() {
    let _installed = install_the_profiles_languages();
    let file = format!(r#"{{"swipe": {{"source": "{SWIPE}", "translation": "<b>滑动</b>即可"}}}}"#);
    let package = package_of(&[("zh", "zh", file)]);
    let cases = [asking_parts(
        "a tag its package moves",
        "swipe",
        SWIPE,
        vec![("b", Value::Tag)],
        &[
            Part::Open(0),
            Part::Text("滑动".into()),
            Part::Close,
            Part::Text("即可".into()),
        ],
    )];
    let mut runtime = registered(&package, &cases, Language::ZH);
    assert_each_case_holds(&cases, &mut runtime);
}

#[test]
fn a_tag_or_a_slot_asked_for_as_text_is_refused() {
    let as_text = |what, values| Case {
        what,
        call: Call::Message,
        request: encoded("parts", "Then <b>swipe</b> {ago}", values),
        expected: None,
    };
    let cases = [
        as_text("a tag and a slot", tagged_and_slotted()),
        as_text("a slot alone", vec![("ago", Value::Slot)]),
    ];
    let mut runtime = runtime(&probe_wat(&cases), None, Language::EN_GB);
    assert_each_case_holds(&cases, &mut runtime);
}

#[test]
fn bytes_that_are_no_request_are_refused_parts_too() {
    let cases = [Case {
        what: "a request cut short",
        call: Call::Parts,
        request: vec![0],
        expected: None,
    }];
    let mut runtime = runtime(&probe_wat(&cases), None, Language::EN_GB);
    assert_each_case_holds(&cases, &mut runtime);
}
