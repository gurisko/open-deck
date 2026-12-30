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
//! The answer is text and needs no layout,
//! or for a message drawn as one paragraph, its [`Part`]s.
//!
//! The bytes of each type are laid out once, in its `Wire` impl,
//! which writes them and reads them back
//! through the primitives of [`bmc_ui::wire`]:
//!
//! - the id and the English are each a two-byte length, then their UTF-8;
//! - the values are a count byte, then each as its name and what it holds;
//! - a name is a length byte, then its UTF-8;
//! - what a value holds is a kind byte, then what the kind names:
//!   - `0`, text, laid out as the id is;
//!   - `1`, an integer in eight bytes, signed as two's complement;
//!   - `2`, a number in eight bytes, as IEEE 754 binary64;
//!   - `3`, a flag in one byte, one where it is set and zero where it is not;
//!   - `4`, an unsigned integer in eight bytes;
//!   - `5`, a tag's, and `6`, a slot's, with nothing after it.
//!
//! The parts are a four-byte count, then each
//! as a kind byte and what the kind names:
//!
//! - `0`, text, a four-byte length, then its UTF-8;
//! - `1`, a tag opening, and `3`, a slot, each the byte indexing its value in the request;
//! - `2`, the innermost open tag closing, with nothing after it.
//!
//! Every length, integer and number is little-endian.
//!
//! Decoding refuses a kind it does not know, a flag that is neither,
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
#[cfg_attr(
    test,
    derive(strum::EnumDiscriminants),
    strum_discriminants(derive(strum::EnumIter))
)]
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
    /// A tag's: the parts it wraps come
    /// between its opening and its close.
    Tag,
    /// What the widget places itself,
    /// such as a live time, as a [`Part::Slot`].
    Slot,
}

/// A stretch of a message worded as one paragraph,
/// naming a value by its index in the request.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    test,
    derive(strum::EnumDiscriminants),
    strum_discriminants(derive(strum::EnumIter))
)]
pub enum Part<'a> {
    Text(Cow<'a, str>),
    Open(usize),
    /// The innermost open tag ends.
    Close,
    Slot(usize),
}

/// A value only [`Request::word_parts`] has a place for.
#[cfg(feature = "host")]
enum Placed {
    Tag,
    Slot,
}

#[cfg(feature = "host")]
impl Value<'_> {
    /// As formatjs takes it.
    fn plain<T>(self) -> Result<bmc_intl::Value<T>, Placed> {
        match self {
            Value::Text(text) => Ok(bmc_intl::Value::String(text.into_owned())),
            Value::Integer(integer) => Ok(bmc_intl::Value::Integer(integer)),
            Value::Unsigned(unsigned) => Ok(bmc_intl::Value::Unsigned(unsigned)),
            Value::Number(number) => Ok(bmc_intl::Value::Number(number)),
            Value::Flag(flag) => Ok(bmc_intl::Value::Boolean(flag)),
            Value::Tag => Err(Placed::Tag),
            Value::Slot => Err(Placed::Slot),
        }
    }
}

#[cfg(feature = "host")]
impl Request<'_> {
    /// Worded by `catalog` in `language`, or `None` where a value
    /// is a tag's or a slot's, which text has no place for.
    #[must_use]
    pub fn word(
        self,
        catalog: &bmc_intl::WidgetCatalog,
        translations: &bmc_intl::Translations,
        language: bmc_intl::Language,
    ) -> Option<String> {
        let values = self
            .values
            .into_iter()
            .map(|(name, value)| Some((name.into_owned(), value.plain().ok()?)))
            .collect::<Option<_>>()?;
        Some(catalog.format(
            translations,
            language,
            &self.id,
            &self.default_message,
            &values,
        ))
    }

    /// Worded by `catalog` in `language` as one paragraph's parts.
    #[must_use]
    pub fn word_parts(
        self,
        catalog: &bmc_intl::WidgetCatalog,
        translations: &bmc_intl::Translations,
        language: bmc_intl::Language,
    ) -> Vec<Part<'static>> {
        let values = self
            .values
            .into_iter()
            .enumerate()
            .map(|(index, (name, value))| {
                let value = value.plain().unwrap_or_else(|placed| match placed {
                    Placed::Tag => bmc_intl::Value::tag(move |children| {
                        let mut parts = Vec::with_capacity(children.len() + 2);
                        parts.push(bmc_intl::Part::Object(Part::Open(index)));
                        parts.extend(children);
                        parts.push(bmc_intl::Part::Object(Part::Close));
                        Ok(parts)
                    }),
                    Placed::Slot => bmc_intl::Value::Object(Part::Slot(index)),
                });
                (name.into_owned(), value)
            })
            .collect();
        catalog
            .format_to_parts(
                translations,
                language,
                &self.id,
                &self.default_message,
                &values,
            )
            .into_iter()
            .map(|part| match part {
                bmc_intl::Part::Literal(text) => Part::Text(Cow::Owned(text)),
                bmc_intl::Part::Object(part) => part,
            })
            .collect()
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

/// `None` for a part naming a value past what its byte indexes,
/// or more parts or longer text than four bytes count.
#[must_use]
pub fn encode_parts(parts: &[Part<'_>]) -> Option<Vec<u8>> {
    encode(&Parts(Cow::Borrowed(parts)))
}

/// `None` for bytes that are not parts, cut short or left over.
#[must_use]
pub fn decode_parts(bytes: &[u8]) -> Option<Vec<Part<'static>>> {
    decode::<Parts<'static>>(bytes).map(|parts| parts.0.into_owned())
}

struct Parts<'a>(Cow<'a, [Part<'a>]>);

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
            Self::Tag => out.u8(5),
            Self::Slot => out.u8(6),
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
            5 => Some(Self::Tag),
            6 => Some(Self::Slot),
            _ => None,
        }
    }
}

impl Wire for Parts<'_> {
    fn put(&self, out: &mut Writer<'_>) {
        out.count_u32(
            self.0.len(),
            "a message has more parts than four bytes count",
        );
        for part in self.0.iter() {
            part.put(out);
        }
    }

    fn take(bytes: &mut Reader<'_>) -> Option<Self> {
        let count = bytes.u32().ok()?;
        // Pushed one by one: a count the bytes cannot hold reserves nothing.
        let mut parts = Vec::new();
        for _ in 0..count {
            parts.push(Part::take(bytes)?);
        }
        Some(Self(Cow::Owned(parts)))
    }
}

impl Wire for Part<'_> {
    fn put(&self, out: &mut Writer<'_>) {
        const PAST_A_BYTE: &str = "a part names a value past what a byte indexes";
        match self {
            Self::Text(text) => {
                out.u8(0);
                out.count_u32(text.len(), "a part's text is longer than four bytes count");
                out.bytes(text.as_bytes());
            }
            Self::Open(index) => {
                out.u8(1);
                out.count_u8(*index, PAST_A_BYTE);
            }
            Self::Close => out.u8(2),
            Self::Slot(index) => {
                out.u8(3);
                out.count_u8(*index, PAST_A_BYTE);
            }
        }
    }

    fn take(bytes: &mut Reader<'_>) -> Option<Self> {
        match bytes.u8().ok()? {
            0 => {
                let len = usize::try_from(bytes.u32().ok()?).ok()?;
                let text = std::str::from_utf8(bytes.bytes(len).ok()?).ok()?;
                Some(Self::Text(Cow::Owned(text.to_owned())))
            }
            1 => Some(Self::Open(usize::from(bytes.u8().ok()?))),
            2 => Some(Self::Close),
            3 => Some(Self::Slot(usize::from(bytes.u8().ok()?))),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests;
