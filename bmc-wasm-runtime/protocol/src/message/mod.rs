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

//! A message a widget asks its host to word,
//! as it crosses to the host: a [`Request`].
//!
//! The answer is text and needs no layout.
//!
//! The bytes of each type are laid out once, in its `Wire` impl,
//! which writes them and reads them back
//! through the primitives of [`bmc_ui::wire`]:
//!
//! - the id and the English are each a two-byte length, then their UTF-8;
//! - the values are a count byte, then each as its name and what it holds;
//! - a name is a length byte, then its UTF-8;
//! - what a value holds is a tag byte, then what the tag names:
//!   - `0`, text, laid out as the id is;
//!   - `1`, an integer in eight bytes, signed as two's complement;
//!   - `2`, a number in eight bytes, as IEEE 754 binary64;
//!   - `3`, a flag in one byte, one where it is set and zero where it is not;
//!   - `4`, an unsigned integer in eight bytes.
//!
//! Every length, integer and number is little-endian.
//!
//! Decoding refuses a tag it does not know, a flag that is neither,
//! bytes cut short and bytes left over.
//! It refuses what the types cannot hold as well: text that is not UTF-8.
//!
//! It checks the shape and not the sense: English that is no pattern,
//! a name the pattern does not have, a name given twice,
//! a number that is no quantity and a value of the wrong kind all decode,
//! and are the formatter's to refuse.
//! Of a name given twice, a host words the later value.
//!
//! The layout bounds a message only by what its prefixes carry,
//! and a host reads none longer than [`REQUEST_MAX_LEN`].
//!
//! The layout does not grow in place.
//! A peer built before a new kind of value refuses each message that carries one.
//! One built before a new field misreads or refuses each message
//! that carries the field's type, whichever the bytes after it happen to allow.
//! So a change to it bumps the protocol minor, and the host keeps reading
//! and writing the earlier layout for a widget built against an older version.

use std::borrow::Cow;

use bmc_ui::wire::{Reader, Writer};

use crate::wire::{Text, Wire, decode, encode};

/// The longest encoded request a host copies
/// out of a widget's memory, one wasm page.
///
/// The layout itself carries some 16.9 MB, in 257 texts of 65,535 bytes,
/// and the copy is the host's work, which no widget's fuel pays for.
/// Nor does fuel pay for the answer, which is longer than its request
/// where a pattern places one value many times.
pub const REQUEST_MAX_LEN: usize = 65_536;

/// A message for the host to word in the device language.
#[derive(Clone, Debug, PartialEq)]
pub struct Request<'a> {
    /// What a translator file knows the message by.
    pub id: Cow<'a, str>,
    /// Its English, an ICU MessageFormat pattern,
    /// which stands where no translation does.
    pub default_message: Cow<'a, str>,
    /// Each by the name the pattern has for it.
    pub values: Vec<(Cow<'a, str>, Value<'a>)>,
}

/// What a pattern's argument is given.
#[derive(Clone, Debug, PartialEq)]
pub enum Value<'a> {
    /// Text, put into the message as it is.
    /// A date or a figure comes as text too,
    /// already written by the language.
    Text(Cow<'a, str>),
    /// A whole number, such as the count a plural reads.
    Integer(i64),
    /// A whole number of a type with no sign, carried whole past what `Integer` holds.
    Unsigned(u64),
    Number(f64),
    /// What a `select` branches on, by `true` and `false`.
    /// Placed on its own it prints `true`, or nothing where it is clear.
    Flag(bool),
}

#[cfg(feature = "host")]
impl From<Value<'_>> for bmc_intl::Value {
    fn from(value: Value<'_>) -> Self {
        match value {
            Value::Text(text) => Self::String(text.into_owned()),
            Value::Integer(integer) => Self::Integer(integer),
            Value::Unsigned(unsigned) => Self::Unsigned(unsigned),
            Value::Number(number) => Self::Number(number),
            Value::Flag(flag) => Self::Boolean(flag),
        }
    }
}

/// `None` for an id, English or text past 65,535 bytes,
/// a name past 255, or more than 255 values.
#[must_use]
pub fn encode_request(request: &Request<'_>) -> Option<Vec<u8>> {
    encode(request)
}

/// `None` for bytes that are not a request's, cut short or left over.
#[must_use]
pub fn decode_request(bytes: &[u8]) -> Option<Request<'static>> {
    decode(bytes)
}

/// A message's id, its English or a value that
/// is text: two length bytes, then its UTF-8.
struct LongText<'a>(Cow<'a, str>);

impl<'a> From<&'a Cow<'_, str>> for LongText<'a> {
    fn from(text: &'a Cow<'_, str>) -> Self {
        Self(Cow::Borrowed(text))
    }
}

impl<'a> From<LongText<'a>> for Cow<'a, str> {
    fn from(text: LongText<'a>) -> Self {
        text.0
    }
}

impl Wire for LongText<'_> {
    fn put(&self, out: &mut Writer<'_>) {
        out.str(
            &self.0,
            "a message's text is longer than its two length bytes count",
        );
    }

    fn take(bytes: &mut Reader<'_>) -> Option<Self> {
        bytes.prefixed_string().ok().map(Cow::Owned).map(Self)
    }
}

impl Wire for Request<'_> {
    fn put(&self, out: &mut Writer<'_>) {
        LongText::from(&self.id).put(out);
        LongText::from(&self.default_message).put(out);
        out.count_u8(
            self.values.len(),
            "a message has more values than a byte counts",
        );
        for (name, value) in &self.values {
            Text::from(name.as_ref()).put(out);
            value.put(out);
        }
    }

    fn take(bytes: &mut Reader<'_>) -> Option<Self> {
        let id = LongText::take(bytes)?.into();
        let default_message = LongText::take(bytes)?.into();
        let values = (0..bytes.u8().ok()?)
            .map(|_| {
                let name = String::from(Text::take(bytes)?);
                Some((name.into(), Value::take(bytes)?))
            })
            .collect::<Option<_>>()?;
        Some(Self {
            id,
            default_message,
            values,
        })
    }
}

impl Wire for Value<'_> {
    fn put(&self, out: &mut Writer<'_>) {
        match self {
            Self::Text(text) => {
                out.u8(0);
                LongText::from(text).put(out);
            }
            Self::Integer(integer) => {
                out.u8(1);
                out.i64(*integer);
            }
            Self::Number(number) => {
                out.u8(2);
                out.f64(*number);
            }
            Self::Flag(flag) => {
                out.u8(3);
                out.u8(u8::from(*flag));
            }
            Self::Unsigned(unsigned) => {
                out.u8(4);
                out.u64(*unsigned);
            }
        }
    }

    fn take(bytes: &mut Reader<'_>) -> Option<Self> {
        match bytes.u8().ok()? {
            0 => LongText::take(bytes).map(|text| Self::Text(text.into())),
            1 => bytes.i64().ok().map(Self::Integer),
            2 => bytes.f64().ok().map(Self::Number),
            3 => match bytes.u8().ok()? {
                0 => Some(Self::Flag(false)),
                1 => Some(Self::Flag(true)),
                _ => None,
            },
            4 => bytes.u64().ok().map(Self::Unsigned),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests;
