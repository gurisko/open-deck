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

use std::borrow::Cow;

use strum::IntoEnumIterator;

use super::{
    Part, PartDiscriminants as PartName, Request, Value, ValueDiscriminants as ValueName,
    decode_parts, decode_request, encode_parts, encode_request,
};

const LONGEST_TEXT: usize = u16::MAX as usize;
const LONGEST_NAME: usize = u8::MAX as usize;
const MOST_VALUES: usize = u8::MAX as usize;

fn request<'a>(values: Vec<(&'a str, Value<'a>)>) -> Request<'a> {
    Request {
        id: "probe".into(),
        default_message: "Probe {n}".into(),
        values: values
            .into_iter()
            .map(|(name, value)| (Cow::Borrowed(name), value))
            .collect(),
    }
}

/// The samples of every name of an enum.
/// The exhaustive match in `samples` proves every name has an arm,
/// but not that the arm is non-empty or that its samples carry that name.
fn sampled<Name, Sample>(samples: impl Fn(Name) -> Vec<Sample>) -> Vec<Sample>
where
    Name: IntoEnumIterator + Copy + PartialEq + std::fmt::Debug + for<'a> From<&'a Sample>,
    Sample: std::fmt::Debug,
{
    Name::iter()
        .flat_map(|name| {
            let listed = samples(name);
            assert!(!listed.is_empty(), "{name:?} has no sample");
            for sample in &listed {
                assert_eq!(
                    Name::from(sample),
                    name,
                    "{sample:?} is listed under {name:?} instead of its own name"
                );
            }
            listed
        })
        .collect()
}

/// A request holding every kind of value the layout has.
fn every_kind() -> Request<'static> {
    request(sampled(|name| match name {
        ValueName::Text => vec![("text", Value::Text("探针".into()))],
        ValueName::Integer => vec![("integer", Value::Integer(i64::MIN))],
        ValueName::Unsigned => vec![("unsigned", Value::Unsigned(u64::MAX))],
        ValueName::Number => vec![("number", Value::Number(-0.5))],
        ValueName::Flag => vec![("yes", Value::Flag(true)), ("no", Value::Flag(false))],
        ValueName::Tag => vec![("b", Value::Tag)],
        ValueName::Slot => vec![("ago", Value::Slot)],
    }))
}

impl From<&(&str, Value<'_>)> for ValueName {
    fn from((_, value): &(&str, Value<'_>)) -> Self {
        value.into()
    }
}

fn encoded(request: &Request<'_>) -> Vec<u8> {
    encode_request(request).expect("BUG: every text and count is within its prefix")
}

#[test]
fn a_request_reads_back_as_it_was_written() {
    for written in [every_kind(), request(vec![])] {
        assert_eq!(decode_request(&encoded(&written)), Some(written));
    }
}

#[test]
fn a_request_keeps_its_bytes() {
    let written = Request {
        id: "ab".into(),
        default_message: "c".into(),
        values: vec![
            ("t".into(), Value::Text("é".into())),
            ("i".into(), Value::Integer(-2)),
            // A tenth is not a number a narrower float holds.
            ("n".into(), Value::Number(0.1)),
            ("y".into(), Value::Flag(true)),
            ("f".into(), Value::Flag(false)),
            ("u".into(), Value::Unsigned(1 << 63)),
            ("b".into(), Value::Tag),
            ("s".into(), Value::Slot),
        ],
    };
    // Every byte written out:
    // a tag, a width or a byte order changed on both sides at once shows here.
    let bytes = [
        &[2, 0][..],
        b"ab",
        &[1, 0],
        b"c",
        &[8],
        &[1, b't', 0, 2, 0, 0xC3, 0xA9],
        &[1, b'i', 1, 0xFE, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF],
        &[1, b'n', 2, 0x9A, 0x99, 0x99, 0x99, 0x99, 0x99, 0xB9, 0x3F],
        &[1, b'y', 3, 1],
        &[1, b'f', 3, 0],
        &[1, b'u', 4, 0, 0, 0, 0, 0, 0, 0, 0x80],
        &[1, b'b', 5],
        &[1, b's', 6],
    ]
    .concat();
    assert_eq!(encoded(&written), bytes);
    assert_eq!(decode_request(&bytes), Some(written));
}

#[test]
fn a_number_that_is_no_quantity_still_decodes() {
    for number in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let decoded = decode_request(&encoded(&request(vec![("n", Value::Number(number))])))
            .expect("BUG: decoding checks a number's bytes and not its sense");
        let [(_, Value::Number(read))] = decoded.values.as_slice() else {
            panic!("one number was written, and {:?} was read", decoded.values);
        };
        assert_eq!(read.to_bits(), number.to_bits());
    }
}

#[test]
fn text_and_counts_are_carried_up_to_what_their_prefixes_count() {
    let longest = "x".repeat(LONGEST_TEXT);
    let name = "n".repeat(LONGEST_NAME);
    let mut written = Request {
        id: longest.as_str().into(),
        default_message: longest.as_str().into(),
        values: vec![(name.as_str().into(), Value::Text(longest.as_str().into()))],
    };
    written
        .values
        .resize(MOST_VALUES, ("n".into(), Value::Flag(true)));
    assert_eq!(decode_request(&encoded(&written)), Some(written));
}

#[test]
fn text_or_a_count_past_its_prefix_is_not_written() {
    let too_long = "x".repeat(LONGEST_TEXT + 1);
    let name = "n".repeat(LONGEST_NAME + 1);
    let unwritable = [
        Request {
            id: too_long.as_str().into(),
            ..request(vec![])
        },
        Request {
            default_message: too_long.as_str().into(),
            ..request(vec![])
        },
        request(vec![("n", Value::Text(too_long.as_str().into()))]),
        request(vec![(name.as_str(), Value::Flag(true))]),
        request(vec![("n", Value::Flag(true)); MOST_VALUES + 1]),
    ];
    for (which, request) in unwritable.iter().enumerate() {
        assert_eq!(encode_request(request), None, "case {which}");
    }
}

#[test]
fn bytes_cut_short_anywhere_are_refused() {
    let whole = encoded(&every_kind());
    for kept in 0..whole.len() {
        assert_eq!(decode_request(&whole[..kept]), None, "{kept} bytes kept");
    }
}

#[test]
fn bytes_left_over_are_refused() {
    let mut bytes = encoded(&every_kind());
    bytes.push(0);
    assert_eq!(decode_request(&bytes), None);
}

/// A request of one value, its tag and what follows given as bytes.
fn with_value_bytes(value: &[u8]) -> Vec<u8> {
    let mut bytes = encoded(&request(vec![]));
    bytes.pop();
    bytes.extend_from_slice(&[1, 1, b'n']);
    bytes.extend_from_slice(value);
    bytes
}

#[test]
fn a_value_of_a_kind_the_layout_does_not_have_is_refused() {
    const UNKNOWN_KIND: u8 = 7;
    let bodies_it_could_be_read_with: [(&str, &[u8]); 4] = [
        ("nothing", &[]),
        ("an empty text", &[0, 0]),
        ("an integer or a number", &[0; 8]),
        ("a set flag", &[1]),
    ];
    for (body_of, body) in bodies_it_could_be_read_with {
        let value = [&[UNKNOWN_KIND], body].concat();
        assert_eq!(
            decode_request(&with_value_bytes(&value)),
            None,
            "followed by {body_of}"
        );
    }
}

#[test]
fn a_flag_that_is_neither_set_nor_clear_is_refused() {
    const FLAG: u8 = 3;
    assert_eq!(
        decode_request(&with_value_bytes(&[FLAG, 1])),
        Some(request(vec![("n", Value::Flag(true))]))
    );
    assert_eq!(decode_request(&with_value_bytes(&[FLAG, 2])), None);
}

#[test]
fn text_that_is_not_utf_8_is_refused() {
    const TEXT: u8 = 0;
    const FLAG: u8 = 3;
    assert_eq!(
        decode_request(&with_value_bytes(&[TEXT, 1, 0, b'x'])),
        Some(request(vec![("n", Value::Text("x".into()))]))
    );
    assert_eq!(decode_request(&with_value_bytes(&[TEXT, 1, 0, 0xFF])), None);

    let mut named = encoded(&request(vec![]));
    named.pop();
    let flag_named = |name: u8| [&named[..], &[1, 1, name, FLAG, 1]].concat();
    assert_eq!(
        decode_request(&flag_named(b'n')),
        Some(request(vec![("n", Value::Flag(true))]))
    );
    assert_eq!(decode_request(&flag_named(0xFF)), None);
}

fn every_part() -> Vec<Part<'static>> {
    sampled(|name| match name {
        PartName::Text => vec![Part::Text("Then ".into()), Part::Text("探针".into())],
        PartName::Open => vec![Part::Open(0)],
        PartName::Close => vec![Part::Close],
        PartName::Slot => vec![Part::Slot(LONGEST_NAME)],
    })
}

fn encoded_parts(parts: &[Part<'_>]) -> Vec<u8> {
    encode_parts(parts).expect("BUG: every index is within its byte")
}

#[test]
fn parts_read_back_as_they_were_written() {
    for written in [every_part(), vec![]] {
        assert_eq!(decode_parts(&encoded_parts(&written)), Some(written));
    }
}

#[test]
fn parts_keep_their_bytes() {
    let written = vec![
        Part::Text("é".into()),
        Part::Open(1),
        Part::Close,
        Part::Slot(2),
    ];
    let bytes = [
        &[4, 0, 0, 0][..],
        &[0, 2, 0, 0, 0, 0xC3, 0xA9],
        &[1, 1],
        &[2],
        &[3, 2],
    ]
    .concat();
    assert_eq!(encoded_parts(&written), bytes);
    assert_eq!(decode_parts(&bytes), Some(written));
}

#[test]
fn a_part_naming_a_value_past_a_byte_is_not_written() {
    for part in [Part::Open(MOST_VALUES + 1), Part::Slot(MOST_VALUES + 1)] {
        assert_eq!(encode_parts(std::slice::from_ref(&part)), None, "{part:?}");
    }
}

#[test]
fn parts_cut_short_anywhere_are_refused() {
    let whole = encoded_parts(&every_part());
    for kept in 0..whole.len() {
        assert_eq!(decode_parts(&whole[..kept]), None, "{kept} bytes kept");
    }
}

#[test]
fn parts_with_bytes_left_over_are_refused() {
    let mut bytes = encoded_parts(&every_part());
    bytes.push(2);
    assert_eq!(decode_parts(&bytes), None);
}

#[test]
fn a_part_of_a_kind_the_layout_does_not_have_is_refused() {
    const UNKNOWN_KIND: u8 = 4;
    assert_eq!(decode_parts(&[1, 0, 0, 0, UNKNOWN_KIND]), None);
}

#[test]
fn a_part_whose_text_is_not_utf_8_is_refused() {
    const TEXT: u8 = 0;
    assert_eq!(
        decode_parts(&[1, 0, 0, 0, TEXT, 1, 0, 0, 0, b'x']),
        Some(vec![Part::Text("x".into())])
    );
    assert_eq!(decode_parts(&[1, 0, 0, 0, TEXT, 1, 0, 0, 0, 0xFF]), None);
}

#[test]
fn a_count_of_parts_the_bytes_cannot_hold_is_refused() {
    assert_eq!(decode_parts(&[0xFF, 0xFF, 0xFF, 0xFF, 2]), None);
}
