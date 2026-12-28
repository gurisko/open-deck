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

//! Copy worded as the spans of one paragraph, through [`Intl::prose`]:
//! a message's tags style the text they wrap, and a value may be a span
//! of its own, [`LiveText`] included, so a coherent sentence stays
//! one message a translation can reorder.

use std::fmt;
use std::sync::Arc;

use bmc_ui::{LiveText, Span};
use formatjs_icu_messageformat::{DateTimeValue, Part, Value, Values};

use crate::{Intl, Message};

/// An [`Intl`] that `format_message!` words into the spans of one paragraph.
///
/// ```
/// use bmc_ui::{FontWeight, Span};
///
/// let intl = bmc_intl::formatter(bmc_intl::Language::EN);
/// let spans = bmc_intl::format_message!(
///     intl.prose(),
///     default_message: "Then <b>swipe down</b>",
///     values: { b: |span| Span { weight: Some(FontWeight::BOLD), ..span } },
/// );
/// assert_eq!(spans[1].text(), Some("swipe down"));
/// assert_eq!(spans[1].weight, Some(FontWeight::BOLD));
/// ```
///
/// A plain [`Intl`] words into a `String`, which has nowhere to put a style:
///
/// ```compile_fail
/// use bmc_ui::Span;
///
/// let intl = bmc_intl::formatter(bmc_intl::Language::EN);
/// bmc_intl::format_message!(intl, default_message: "Then <b>swipe down</b>", values: { b: |span: Span| span });
/// ```
#[derive(Clone, Copy, Debug)]
pub struct Prose<'a>(&'a Intl);

impl Intl {
    /// This formatter, wording each message
    /// as the spans of one paragraph.
    #[must_use]
    pub fn prose(&self) -> Prose<'_> {
        Prose(self)
    }
}

/// What `format_message!` words a message through, its values'
/// objects and its result depending on whether the receiver
/// is an [`Intl`] or its [`Prose`].
#[doc(hidden)]
pub trait __Format {
    type Object;
    type Output;

    fn __format(&self, message: Message, values: &Values<Self::Object>) -> Self::Output;
}

impl __Format for Intl {
    type Object = String;
    type Output = String;

    fn __format(&self, message: Message, values: &Values<String>) -> String {
        self.format_message_to_string_or_default(descriptor(message), values)
    }
}

impl __Format for Prose<'_> {
    type Object = __Piece;
    type Output = Vec<Span>;

    fn __format(&self, message: Message, values: &Values<__Piece>) -> Vec<Span> {
        let mut styles: Vec<Style> = Vec::new();
        let mut spans = Vec::new();
        for part in self
            .0
            .format_message_to_parts_or_default(descriptor(message).as_ref(), values)
        {
            match part {
                Part::Literal(text) => spans.push(styled(&styles, Span::plain(text))),
                Part::Object(__Piece::Span(own)) => {
                    let tagged = styled(&styles, own.clone());
                    spans.push(own.or_style(&tagged));
                }
                Part::Object(__Piece::Open(style)) => styles.push(style),
                Part::Object(__Piece::Close) => {
                    styles.pop();
                }
            }
        }
        spans
    }
}

/// Outermost first, so where two set one field the inner tag's wins.
fn styled(styles: &[Style], span: Span) -> Span {
    styles.iter().fold(span, |span, style| style(span))
}

type Style = Arc<dyn Fn(Span) -> Span + Send + Sync>;

/// What a message worded through [`Prose`] is made of before its spans are styled.
#[doc(hidden)]
#[derive(Clone)]
pub enum __Piece {
    Span(Span),
    Open(Style),
    Close,
}

impl fmt::Debug for __Piece {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Span(span) => f.debug_tuple("Span").field(span).finish(),
            Self::Open(_) => f.write_str("Open(<style>)"),
            Self::Close => f.write_str("Close"),
        }
    }
}

fn descriptor(message: Message) -> formatjs_intl::MessageDescriptor {
    formatjs_intl::MessageDescriptor {
        id: message.id,
        default_message: message.default_message,
        description: message.description,
    }
}

/// A `format_message!` value, as the receiver's [`__Format::Object`] takes it.
#[doc(hidden)]
pub trait __IntoValue<T> {
    fn __into_value(self) -> Value<T>;
}

macro_rules! plain_values {
    ($($plain:ty),*) => {$(
        impl<T> __IntoValue<T> for $plain {
            fn __into_value(self) -> Value<T> {
                Value::from(self)
            }
        }
    )*};
}
plain_values!(String, &str, f64, i64, u64, bool, DateTimeValue);

impl<T> __IntoValue<T> for usize {
    fn __into_value(self) -> Value<T> {
        Value::from(self as u64)
    }
}

impl __IntoValue<__Piece> for Span {
    fn __into_value(self) -> Value<__Piece> {
        Value::Object(__Piece::Span(self))
    }
}

impl __IntoValue<__Piece> for &Span {
    fn __into_value(self) -> Value<__Piece> {
        Value::Object(__Piece::Span(self.clone()))
    }
}

impl __IntoValue<__Piece> for LiveText {
    fn __into_value(self) -> Value<__Piece> {
        Value::Object(__Piece::Span(Span::live(self)))
    }
}

/// A tag's value: its style, applied to every span it wraps.
#[doc(hidden)]
#[derive(Debug)]
pub struct __Tag(Value<__Piece>);

impl __IntoValue<__Piece> for __Tag {
    fn __into_value(self) -> Value<__Piece> {
        self.0
    }
}

/// The role checks `__check_message_value!` names,
/// a tag's value the style of each span it wraps.
#[doc(hidden)]
pub mod __argument_types {
    pub use bmc_intl_message::__argument_types::{Number, number};
    pub use formatjs_intl::__argument_types::{datetime, select};

    use super::{__Piece, __Tag, Part, Span, Style, Value};

    pub fn tag(style: impl Fn(Span) -> Span + Send + Sync + 'static) -> __Tag {
        let style: Style = std::sync::Arc::new(style);
        __Tag(Value::tag(move |children: Vec<Part<__Piece>>| {
            let mut parts = Vec::with_capacity(children.len() + 2);
            parts.push(Part::Object(__Piece::Open(style.clone())));
            parts.extend(children);
            parts.push(Part::Object(__Piece::Close));
            Ok(parts)
        }))
    }
}

/// Word a message declared where it is used, its arguments
/// checked against the English at compile time: into a `String`
/// through an [`Intl`], or into the spans of one paragraph
/// through its [`Prose`].
///
/// A value is a string, a number, a `DateTimeValue` or a bool;
/// through [`Prose`] also a [`Span`], a [`LiveText`],
/// or for a tag, the style it gives the spans it wraps,
/// `Fn(Span) -> Span + Send + Sync + 'static`;
/// where nested tags set one field, the inner tag's wins,
/// and a value's own style outranks both.
#[macro_export]
macro_rules! format_message {
    (
        $intl:expr,
        $(id: $id:literal,)?
        default_message: $default_message:literal
        $(, description: $description:literal)?
        , values: { $($name:ident : $value:expr),+ $(,)? }
        $(,)?
    ) => {{
        use $crate::__Format as _;
        let message = $crate::message_descriptor!(
            $(id: $id,)?
            default_message: $default_message
            $(, description: $description)?
            , arguments: [$($name),+]
        );
        let values = ::std::collections::HashMap::from([
            $(
                (
                    ::std::string::String::from(::core::stringify!($name)),
                    $crate::__IntoValue::__into_value(
                        $crate::__check_message_value!($crate; $default_message; $name; $value),
                    ),
                ),
            )+
        ]);
        $intl.__format(message, &values)
    }};
    (
        $intl:expr,
        $(id: $id:literal,)?
        default_message: $default_message:literal
        $(, description: $description:literal)?
        $(,)?
    ) => {{
        use $crate::__Format as _;
        let message = $crate::message_descriptor!(
            $(id: $id,)?
            default_message: $default_message
            $(, description: $description)?
        );
        $intl.__format(message, &::std::collections::HashMap::new())
    }};
}
