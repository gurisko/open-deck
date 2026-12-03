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

use crate::{Intl, format_message, wasm_test};

fn no_files() -> Intl {
    Intl::__with_files(&[], None)
}

#[wasm_test]
fn a_message_takes_its_values() {
    let worded = format_message!(no_files(), default_message: "Probe {name} at {count}",
        values: { name: "Sonda", count: 3 });
    assert_eq!(worded, "Probe Sonda at 3");
}

#[wasm_test]
fn a_whole_number_past_what_a_signed_one_holds_is_worded_whole() {
    let worded = format_message!(no_files(), default_message: "{n} hashes and {len} bytes",
        values: { n: u64::MAX, len: usize::MAX });
    assert_eq!(
        worded,
        format!("{} hashes and {} bytes", u64::MAX, usize::MAX)
    );
}

#[wasm_test]
fn a_value_comes_in_any_type_a_widget_holds_one_in() {
    let height: u64 = 840_000;
    let name: std::borrow::Cow<'_, str> = "Sonda".into();
    let worded = format_message!(no_files(), default_message: "{name} at {height}",
        values: { name: name, height: height });
    assert_eq!(worded, "Sonda at 840000");
}

#[wasm_test]
fn a_plural_reads_its_count() {
    let worded = |count: usize| {
        format_message!(no_files(),
            default_message: "{count, plural, one {{count} probe} other {{count} probes}}",
            values: { count: count })
    };
    assert_eq!(worded(1), "1 probe");
    assert_eq!(worded(2), "2 probes");
}

#[wasm_test]
fn an_answer_longer_than_the_first_room_is_read_whole() {
    let long = "探针".repeat(20);
    let worded = format_message!(no_files(), default_message: "{long}", values: { long: &long });
    assert_eq!(
        worded, long,
        "120 bytes, past the 64 the host is first given"
    );
}

#[cfg(target_arch = "wasm32")]
#[wasm_test]
fn the_host_takes_each_translator_file_a_handle_registers() {
    const FILES: &[crate::Translation] =
        crate::__macros::include_translator_files!(crate, "tests/fixtures/lang");
    let _registering = Intl::__with_files(FILES, None);
    assert_eq!(
        super::wasm::answers(),
        (FILES.len(), 0),
        "each file taken, none refused"
    );
}

#[cfg(target_arch = "wasm32")]
#[wasm_test]
fn the_host_words_a_registered_file_in_the_device_language() {
    const FILES: &[crate::Translation] =
        crate::__macros::include_translator_files!(crate, "tests/fixtures/lang");
    let intl = Intl::__with_files(FILES, None);
    crate::system::set_current(crate::system::SnapshotBuilder::new().language("zh").build());
    let worded = format_message!(intl, id: "sdk.probe.greeting", default_message: "Probe {name}",
        values: { name: "Sonda" });
    assert_eq!(worded, "探针 Sonda");
}

#[wasm_test]
fn a_request_whose_parts_fit_but_whole_does_not_shows_its_english_pattern() {
    let half = "x".repeat(40_000);
    let worded = format_message!(no_files(), default_message: "Probe {a} {b}",
        values: { a: &half, b: &half });
    assert_eq!(worded, "Probe {a} {b}");
}

#[wasm_test]
fn a_request_too_long_to_send_shows_its_english_pattern() {
    let long = "x".repeat(70_000);
    let worded =
        format_message!(no_files(), default_message: "Probe {long}", values: { long: long });
    assert_eq!(worded, "Probe {long}");
}

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use std::path::Path;
    use std::sync::{Mutex, MutexGuard, PoisonError};

    use bmc_intl::Translations;

    use crate::system::{Snapshot, SnapshotBuilder};
    use crate::{Intl, format_message};

    /// Held by a test for as long as it relies on the translations it installed:
    /// they are the process's, and plain `cargo test` runs tests as its threads.
    static TRANSLATIONS: Mutex<()> = Mutex::new(());

    /// The profile's packs and Chinese, until dropped:
    /// a later test on the thread speaks English with no packs again.
    struct SpeakingChinese(
        #[expect(dead_code, reason = "held for its lock")] MutexGuard<'static, ()>,
    );

    impl Drop for SpeakingChinese {
        fn drop(&mut self) {
            crate::system::set_current(Snapshot::empty());
            Translations::install(Translations::load(&[]).0);
        }
    }

    fn speaking_chinese() -> SpeakingChinese {
        let installed = TRANSLATIONS.lock().unwrap_or_else(PoisonError::into_inner);
        let profile =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/intl/profile-languages");
        Translations::install(Translations::load(&[profile]).0);
        crate::system::set_current(SnapshotBuilder::new().language("zh").build());
        SpeakingChinese(installed)
    }

    fn greeting(intl: &Intl) -> String {
        format_message!(intl, id: "sdk.probe.greeting", default_message: "Probe {name}",
            values: { name: "Sonda" })
    }

    #[test]
    fn a_package_file_words_its_message() {
        const FILES: &[crate::Translation] =
            crate::__macros::include_translator_files!(crate, "tests/fixtures/lang");
        let _chinese = speaking_chinese();
        assert_eq!(greeting(&Intl::__with_files(FILES, None)), "探针 Sonda");
    }

    /// The uid the fixture pack files a widget's translations under.
    const PACKED_UID: &str = "550e8400-e29b-41d4-a716-4466554402ff";

    #[test]
    fn a_pack_file_under_the_widgets_uid_words_over_its_own() {
        const FILES: &[crate::Translation] =
            crate::__macros::include_translator_files!(crate, "tests/fixtures/lang");
        let _chinese = speaking_chinese();
        let packed = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/packs");
        let profile =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/intl/profile-languages");
        let (translations, report) = Translations::load(&[profile, packed]);
        assert!(report.is_clean(), "{report}");
        Translations::install(translations);
        assert_eq!(
            greeting(&Intl::__with_files(FILES, Some(PACKED_UID))),
            "探头 Sonda",
            "the pack's entry wins over the widget's own"
        );
        assert_eq!(
            greeting(&Intl::__with_files(FILES, None)),
            "探针 Sonda",
            "with no uid, only the widget's own file"
        );
    }

    #[test]
    fn a_crate_with_no_manifest_gives_no_uid() {
        let uid: Option<&str> = crate::__macros::widget_uid!();
        assert_eq!(uid, None);
    }
}
