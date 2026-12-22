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

use bmc_wasm_protocol::message::Part;

use super::{ProseArg, spans};
use crate::{
    FontWeight, GRAY_40, Intl, LiveText, RelTimeBreaks, RelTimeClamp, RelTimeFormat, RelTimeLength,
    RelTimeSegments, Span, WHITE, format_message, wasm_test,
};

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

#[cfg(target_arch = "wasm32")]
#[wasm_test]
fn the_host_words_a_lazy_message_by_its_id() {
    const FILES: &[crate::Translation] =
        crate::__macros::include_translator_files!(crate, "tests/fixtures/lang");
    const TITLE: crate::Message =
        crate::message_descriptor!(id: "sdk.probe.title", default_message: "Probe");
    let intl = Intl::__with_files(FILES, None);
    crate::system::set_current(crate::system::SnapshotBuilder::new().language("zh").build());
    assert_eq!(crate::format_lazy(&intl, &TITLE), "探针");
}

#[wasm_test]
fn a_manifest_text_no_file_translates_shows_its_english() {
    let worded = no_files().manifest_text("sdk.probe.label", "It''s '{left}'");
    assert_eq!(worded, "It's {left}");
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

const AGO: LiveText = LiveText::RelTime {
    anchor: 1_700_000_000,
    format: RelTimeFormat {
        length: RelTimeLength::Short,
        segments: RelTimeSegments::Single,
        breaks: RelTimeBreaks::Anywhere,
    },
    clamp: RelTimeClamp::ElapsedOnly,
};

fn bold(span: Span) -> Span {
    Span {
        weight: Some(FontWeight::BOLD),
        ..span
    }
}

fn dim(span: Span) -> Span {
    Span {
        color: Some(GRAY_40),
        ..span
    }
}

fn highlit(span: Span) -> Span {
    Span {
        color: Some(WHITE),
        ..bold(span)
    }
}

#[wasm_test]
fn a_tag_styles_the_spans_it_wraps() {
    let spans = format_message!(no_files().prose(), default_message: "Then <b>swipe down</b>",
        values: { b: bold });
    assert_eq!(
        spans,
        [Span::plain("Then "), bold(Span::plain("swipe down"))]
    );
}

#[wasm_test]
fn a_live_value_takes_its_place_in_the_sentence_styled_by_its_tag() {
    let spans = format_message!(no_files().prose(), default_message: "Last refresh <b>{ago}</b>",
        values: { ago: AGO, b: bold });
    assert_eq!(spans, [Span::plain("Last refresh "), bold(Span::live(AGO))]);
}

#[wasm_test]
fn a_span_value_keeps_its_own_style_and_may_be_lent() {
    let price = dim(Span::plain("42"));
    let spans = format_message!(no_files().prose(), default_message: "{price} today",
        values: { price: &price });
    assert_eq!(spans, [price, Span::plain(" today")]);
}

#[wasm_test]
fn a_tag_styles_only_what_each_span_of_a_value_leaves_unset() {
    let figure = vec![dim(Span::plain("500,0")), Span::plain(" PH/s")];
    let spans = format_message!(no_files().prose(), default_message: "Now <hl>{hashrate}</hl>",
        values: { hashrate: &figure, hl: |span| bold(Span { color: Some(WHITE), ..span }) });
    assert_eq!(
        spans,
        [
            Span::plain("Now "),
            bold(figure[0].clone()),
            bold(Span {
                color: Some(WHITE),
                ..figure[1].clone()
            }),
        ]
    );
}

#[wasm_test]
fn a_value_may_be_an_array_of_spans() {
    let spans = format_message!(no_files().prose(), default_message: "{figure}!",
        values: { figure: [dim(Span::plain("7")), Span::plain(" GH/s")] });
    assert_eq!(
        spans,
        [
            dim(Span::plain("7")),
            Span::plain(" GH/s"),
            Span::plain("!")
        ]
    );
}

#[wasm_test]
fn where_nested_tags_set_one_field_the_inner_tags_style_wins() {
    let spans = format_message!(no_files().prose(),
        default_message: "<dim>Last payout <v>{amount}</v></dim>",
        values: { amount: "42", dim: dim, v: highlit });
    assert_eq!(
        spans,
        [dim(Span::plain("Last payout ")), highlit(Span::plain("42"))]
    );
}

#[wasm_test]
fn a_parts_answer_longer_than_the_first_room_is_read_whole() {
    let long = "探针".repeat(20);
    let spans = format_message!(no_files().prose(), default_message: "{long} <b>x</b>",
        values: { long: &long, b: bold });
    assert_eq!(
        spans,
        [Span::plain(format!("{long} ")), bold(Span::plain("x"))],
        "past the 64 bytes the host is first given"
    );
}

#[wasm_test]
fn a_text_value_joins_the_text_around_it() {
    let spans = format_message!(no_files().prose(), default_message: "Connect to {ssid} now",
        values: { ssid: "deck" });
    assert_eq!(spans, [Span::plain("Connect to deck now")]);
}

#[wasm_test]
fn a_prose_request_too_long_to_send_shows_its_english_pattern_as_one_span() {
    let long = "x".repeat(70_000);
    let spans = format_message!(no_files().prose(), default_message: "<b>{long}</b>",
        values: { long: long, b: bold });
    assert_eq!(spans, [Span::plain("<b>{long}</b>")]);
}

#[wasm_test]
fn an_answer_naming_a_value_of_another_kind_or_none_reads_as_no_spans() {
    let style = |span| span;
    let values = [("b", ProseArg::Tag(&style)), ("ago", ProseArg::Live(AGO))];
    let wrong = [
        ("a slot naming a tag", vec![Part::Slot(0)]),
        ("a tag opened by a slot", vec![Part::Open(1), Part::Close]),
        ("a value past the request's", vec![Part::Slot(2)]),
    ];
    for (what, parts) in wrong {
        assert_eq!(spans(parts, &values), None, "{what}");
    }
}

#[wasm_test]
fn an_answer_whose_tags_do_not_close_as_they_open_reads_as_no_spans() {
    let style = |span| span;
    let values = [("b", ProseArg::Tag(&style))];
    assert_eq!(spans(vec![Part::Open(0)], &values), None, "left open");
    assert_eq!(spans(vec![Part::Close], &values), None, "closed unopened");
}

#[cfg(target_arch = "wasm32")]
#[wasm_test]
fn the_host_words_a_registered_file_as_parts_in_the_device_language() {
    const FILES: &[crate::Translation] =
        crate::__macros::include_translator_files!(crate, "tests/fixtures/lang");
    let intl = Intl::__with_files(FILES, None);
    crate::system::set_current(crate::system::SnapshotBuilder::new().language("zh").build());
    let spans = format_message!(intl.prose(), id: "sdk.probe.swipe",
        default_message: "Then <b>swipe down</b>", values: { b: bold });
    assert_eq!(spans, [bold(Span::plain("向下滑动")), Span::plain("即可")]);
}

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use std::path::Path;
    use std::sync::{Mutex, MutexGuard, PoisonError};

    use bmc_intl::Translations;

    use crate::system::{Snapshot, SnapshotBuilder};
    use crate::{Intl, Span, format_message};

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
            bmc_intl::packs::profile_root(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."));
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

    #[test]
    fn a_package_file_words_a_lazy_message_by_its_id() {
        const FILES: &[crate::Translation] =
            crate::__macros::include_translator_files!(crate, "tests/fixtures/lang");
        const TITLE: crate::Message =
            crate::message_descriptor!(id: "sdk.probe.title", default_message: "Probe");
        let _chinese = speaking_chinese();
        assert_eq!(
            crate::format_lazy(&Intl::__with_files(FILES, None), &TITLE),
            "探针"
        );
    }

    #[test]
    fn a_translation_puts_a_tag_where_its_language_wants_it() {
        const FILES: &[crate::Translation] =
            crate::__macros::include_translator_files!(crate, "tests/fixtures/lang");
        let _chinese = speaking_chinese();
        let intl = Intl::__with_files(FILES, None);
        let spans = format_message!(intl.prose(), id: "sdk.probe.swipe",
            default_message: "Then <b>swipe down</b>", values: { b: super::bold });
        assert_eq!(
            spans,
            [super::bold(Span::plain("向下滑动")), Span::plain("即可")]
        );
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
            bmc_intl::packs::profile_root(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."));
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
