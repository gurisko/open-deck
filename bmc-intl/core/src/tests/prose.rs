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

use bmc_ui::{
    FontWeight, GRAY_40, LiveText, RelTimeBreaks, RelTimeClamp, RelTimeFormat, RelTimeLength,
    RelTimeSegments, Span, WHITE,
};

use crate::{Language, format_message, formatter};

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

#[test]
fn a_live_value_is_a_span_of_its_own() {
    let intl = formatter(Language::EN);
    let spans = format_message!(
        intl.prose(),
        default_message: "Last refresh {ago}",
        values: { ago: AGO },
    );
    assert_eq!(spans, [Span::plain("Last refresh "), Span::live(AGO)]);
}

#[test]
fn a_tag_styles_the_live_value_it_wraps() {
    let intl = formatter(Language::EN);
    let spans = format_message!(
        intl.prose(),
        default_message: "<b>{ago}</b> since the refresh",
        values: { ago: AGO, b: bold },
    );
    assert_eq!(
        spans,
        [bold(Span::live(AGO)), Span::plain(" since the refresh")]
    );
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

#[test]
fn where_nested_tags_set_one_field_the_inner_tags_style_wins() {
    let intl = formatter(Language::EN);
    let spans = format_message!(
        intl.prose(),
        default_message: "<dim>Last payout <v>{amount}</v></dim>",
        values: { amount: "42", dim: dim, v: highlit },
    );
    assert_eq!(
        spans,
        [dim(Span::plain("Last payout ")), highlit(Span::plain("42"))]
    );
}

#[test]
fn a_span_value_keeps_its_own_style_and_may_be_lent() {
    let intl = formatter(Language::EN);
    let price = dim(Span::plain("42"));
    let spans = format_message!(
        intl.prose(),
        default_message: "{price} today",
        values: { price: &price },
    );
    assert_eq!(spans, [price, Span::plain(" today")]);
}

#[test]
fn a_tag_styles_only_what_a_span_value_leaves_unset() {
    let intl = formatter(Language::EN);
    let price = dim(Span::plain("42"));
    let spans = format_message!(
        intl.prose(),
        default_message: "<v>{price}</v> today",
        values: { price: &price, v: highlit },
    );
    assert_eq!(spans, [bold(price), Span::plain(" today")]);
}

#[test]
fn a_text_value_joins_the_text_around_it() {
    let intl = formatter(Language::EN);
    let spans = format_message!(
        intl.prose(),
        default_message: "Connect to {ssid} now",
        values: { ssid: "deck" },
    );
    assert_eq!(spans, [Span::plain("Connect to deck now")]);
}
