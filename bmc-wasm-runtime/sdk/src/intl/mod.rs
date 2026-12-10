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

//! A widget's copy in the device language.
//!
//! The widget declares a message with [`format_message!`](crate::format_message)
//! and the host words it: by the widget's own translator files, a language pack's
//! file for the widget laid over them, the device's own messages under both,
//! and English under those.
//!
//! Natively the same `bmc_intl` words it, so a native test reads what the device shows.
//! It finds the pack's file by the uid of the crate's `manifest.json`, and none without one.
//!
//! On the device a handle words by every file its widget registered,
//! natively by its own: several widgets share one native thread.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::BTreeSet;

use crate::message::{Part, REQUEST_MAX_LEN, Request, Value, encode_request};
use crate::{LiveText, Span, Translation};

#[cfg(not(target_arch = "wasm32"))]
mod native;
#[cfg(target_arch = "wasm32")]
mod wasm;

#[cfg(not(target_arch = "wasm32"))]
use native::Wording;
#[cfg(target_arch = "wasm32")]
use wasm::Wording;

/// What a widget words its copy through,
/// passed first to the code that words it.
///
/// A widget keeps one, from [`intl_handle!`](crate::intl_handle!),
/// and on the widget trait takes it as `me.intl()` through `#[widget(intl)]`.
/// A library takes the widget's, never registering files of its own.
///
/// The frame a change of language draws may replay the last one's words,
/// so a widget with copy asks for its own in `on_system_update`.
#[derive(Clone)]
pub struct Intl(Wording);

impl Intl {
    /// A handle wording by `files`, on the device
    /// registered with the host as it is made.
    /// `uid` finds a language pack's file for the widget natively,
    /// where the device's host has it from the widget's manifest.
    #[doc(hidden)]
    #[must_use]
    pub fn __with_files(files: &'static [Translation], uid: Option<&'static str>) -> Self {
        Self(Wording::with_files(files, uid))
    }

    /// For the SDK's own copy, which the device translates
    /// among its own messages and no widget's files do.
    pub(crate) fn of_the_sdk() -> Self {
        Self::__with_files(&[], None)
    }

    /// A text of the widget's manifest, which needs no extracting here:
    /// `intl extract` takes it from the manifest, under the same `id`.
    ///
    /// `english` is an ICU pattern without arguments.
    #[doc(hidden)]
    #[must_use]
    pub fn manifest_text(&self, id: &str, english: &str) -> String {
        self.__format(id, english, &[])
    }

    /// This handle, wording each message as the spans of one paragraph.
    ///
    /// ```ignore
    /// let spans = format_message!(intl.prose(),
    ///     default_message: "Last refresh <b>{ago}</b>",
    ///     description: "…; <b> marks the time, drawn bold, and may go wherever the sentence needs it",
    ///     values: { b: |span| Span { weight: Some(FontWeight::BOLD), ..span }, ago: refreshed });
    /// ```
    #[must_use]
    pub fn prose(&self) -> Prose<'_> {
        Prose(self)
    }
}

/// Word a [`Message`](crate::Message) declared elsewhere with
/// [`message_descriptor!`](crate::message_descriptor), as `format_message!` would where it stands.
///
/// ```ignore
/// const LOADING: Message = message_descriptor!(
///     default_message: "Loading…",
///     description: "Weather widget, shown until the first forecast arrives",
/// );
/// let text = format_lazy(intl, &LOADING);
/// ```
#[must_use]
pub fn format_lazy(intl: &Intl, message: &crate::Message) -> String {
    intl.__format(message.id, message.default_message, &[])
}

impl core::fmt::Debug for Intl {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Intl").finish_non_exhaustive()
    }
}

/// An [`Intl`] that [`format_message!`](crate::format_message)
/// words into the spans of one paragraph.
#[derive(Clone, Copy, Debug)]
pub struct Prose<'a>(&'a Intl);

/// What [`format_message!`](crate::format_message) words
/// a message through, its values and its result depending
/// on whether the receiver is an [`Intl`] or its [`Prose`].
#[doc(hidden)]
pub trait __Format {
    type Arg<'a>;
    type Output;

    fn __format(
        &self,
        id: &str,
        default_message: &str,
        values: &[(&str, Self::Arg<'_>)],
    ) -> Self::Output;
}

/// The message in the device language, or its English pattern
/// as written where the request is too long to send.
impl __Format for Intl {
    type Arg<'a> = Value<'a>;
    type Output = String;

    fn __format(&self, id: &str, default_message: &str, values: &[(&str, Value<'_>)]) -> String {
        let request = request(id, default_message, values.iter().cloned());
        match sendable(&request) {
            Some(sent) => self.0.word(&sent, request),
            None => default_message.to_owned(),
        }
    }
}

/// The message's spans in the device language, or its English pattern as written,
/// one span, where the request is too long to send or the answer does not fit it.
impl __Format for Prose<'_> {
    type Arg<'a> = ProseArg<'a>;
    type Output = Vec<Span>;

    fn __format(
        &self,
        id: &str,
        default_message: &str,
        values: &[(&str, ProseArg<'_>)],
    ) -> Vec<Span> {
        let request = request(
            id,
            default_message,
            values.iter().map(|(name, arg)| (*name, arg.sent())),
        );
        sendable(&request)
            .and_then(|sent| self.0.0.word_parts(&sent, request))
            .and_then(|parts| spans(parts, values))
            .unwrap_or_else(|| vec![Span::plain(default_message)])
    }
}

fn request<'a>(
    id: &'a str,
    default_message: &'a str,
    values: impl Iterator<Item = (&'a str, Value<'a>)>,
) -> Request<'a> {
    Request {
        id: Cow::Borrowed(id),
        default_message: Cow::Borrowed(default_message),
        values: values
            .map(|(name, value)| (Cow::Borrowed(name), value))
            .collect(),
    }
}

/// `request` encoded, or `None`, reported once, where it is too long to send.
fn sendable(request: &Request<'_>) -> Option<Vec<u8>> {
    let sent = encode_request(request).filter(|sent| sent.len() <= REQUEST_MAX_LEN);
    if sent.is_none() {
        report_too_long(&request.id);
    }
    sent
}

/// `parts` as spans, each styled by the tags around it, the inner tag's style
/// winning a field both set, and each slot the spans its value holds,
/// their own fields outranking any tag's; `None` where
/// a part names a value of the wrong kind or none, or the tags do not close as they open.
fn spans(parts: Vec<Part<'_>>, values: &[(&str, ProseArg<'_>)]) -> Option<Vec<Span>> {
    let mut styles: Vec<&dyn Fn(Span) -> Span> = Vec::new();
    let mut spans = Vec::with_capacity(parts.len());
    for part in parts {
        match part {
            Part::Text(text) => spans.push(styled(&styles, Span::plain(text))),
            Part::Slot(index) => match values.get(index)?.1 {
                ProseArg::Spans(slot) => {
                    spans.extend(slot.iter().map(|span| placed(&styles, span.clone())));
                }
                ProseArg::Live(live) => spans.push(placed(&styles, Span::live(live))),
                ProseArg::Value(_) | ProseArg::Tag(_) => return None,
            },
            Part::Open(index) => {
                let ProseArg::Tag(style) = values.get(index)?.1 else {
                    return None;
                };
                styles.push(style);
            }
            Part::Close => {
                styles.pop()?;
            }
        }
    }
    styles.is_empty().then_some(spans)
}

fn styled(styles: &[&dyn Fn(Span) -> Span], span: Span) -> Span {
    styles.iter().fold(span, |span, style| style(span))
}

/// A value's span under the tags around it: the tags style
/// only what the span leaves unset, so a figure keeps its own colours.
fn placed(styles: &[&dyn Fn(Span) -> Span], own: Span) -> Span {
    let tagged = styled(styles, own.clone());
    own.or_style(&tagged)
}

/// A value as [`Prose`] takes it.
#[doc(hidden)]
#[derive(Clone, Copy)]
pub enum ProseArg<'a> {
    Value(&'a dyn MessageValue),
    Spans(&'a [Span]),
    Live(LiveText),
    Tag(&'a dyn Fn(Span) -> Span),
}

impl<'a> ProseArg<'a> {
    /// What the host is told of it.
    fn sent(self) -> Value<'a> {
        match self {
            Self::Value(value) => value.message_value(),
            Self::Tag(_) => Value::Tag,
            Self::Spans(_) | Self::Live(_) => Value::Slot,
        }
    }
}

impl core::fmt::Debug for ProseArg<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Value(value) => f
                .debug_tuple("Value")
                .field(&value.message_value())
                .finish(),
            Self::Spans(spans) => f.debug_tuple("Spans").field(spans).finish(),
            Self::Live(live) => f.debug_tuple("Live").field(live).finish(),
            Self::Tag(_) => f.write_str("Tag(<style>)"),
        }
    }
}

/// A [`format_message!`](crate::format_message) value,
/// as the receiver's [`__Format::Arg`].
#[doc(hidden)]
pub trait __Arg<'a, T> {
    fn __arg(&'a self) -> T;
}

impl<'a, M: MessageValue + ?Sized> __Arg<'a, Value<'a>> for M {
    fn __arg(&'a self) -> Value<'a> {
        self.message_value()
    }
}

impl<'a, M: MessageValue> __Arg<'a, ProseArg<'a>> for M {
    fn __arg(&'a self) -> ProseArg<'a> {
        ProseArg::Value(self)
    }
}

impl<'a> __Arg<'a, ProseArg<'a>> for Span {
    fn __arg(&'a self) -> ProseArg<'a> {
        ProseArg::Spans(core::slice::from_ref(self))
    }
}

impl<'a> __Arg<'a, ProseArg<'a>> for &Span {
    fn __arg(&'a self) -> ProseArg<'a> {
        ProseArg::Spans(core::slice::from_ref(*self))
    }
}

impl<'a> __Arg<'a, ProseArg<'a>> for Vec<Span> {
    fn __arg(&'a self) -> ProseArg<'a> {
        ProseArg::Spans(self)
    }
}

impl<'a> __Arg<'a, ProseArg<'a>> for &Vec<Span> {
    fn __arg(&'a self) -> ProseArg<'a> {
        ProseArg::Spans(self)
    }
}

impl<'a> __Arg<'a, ProseArg<'a>> for &[Span] {
    fn __arg(&'a self) -> ProseArg<'a> {
        ProseArg::Spans(self)
    }
}

impl<'a, const N: usize> __Arg<'a, ProseArg<'a>> for [Span; N] {
    fn __arg(&'a self) -> ProseArg<'a> {
        ProseArg::Spans(self)
    }
}

impl<'a, const N: usize> __Arg<'a, ProseArg<'a>> for &[Span; N] {
    fn __arg(&'a self) -> ProseArg<'a> {
        ProseArg::Spans(*self)
    }
}

impl<'a> __Arg<'a, ProseArg<'a>> for LiveText {
    fn __arg(&'a self) -> ProseArg<'a> {
        ProseArg::Live(*self)
    }
}

/// A tag's value: its style, applied to every span it wraps.
#[doc(hidden)]
pub struct __Tag<F>(pub(crate) F);

impl<F> core::fmt::Debug for __Tag<F> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("__Tag(<style>)")
    }
}

impl<'a, F: Fn(Span) -> Span> __Arg<'a, ProseArg<'a>> for __Tag<F> {
    fn __arg(&'a self) -> ProseArg<'a> {
        ProseArg::Tag(&self.0)
    }
}

/// What a message's placeholder takes:
/// text as `str`, `String` or `Cow<str>`,
/// an integer of up to 64 bits, an `f64` or a `bool`.
/// A plural or a number argument takes an integer, never an `f64`.
///
/// Sealed, so a kind of value can be added without breaking a widget.
/// A widget's own type goes in as the text or number it holds.
pub trait MessageValue: sealed::Sent {}

impl<T: sealed::Sent + ?Sized> MessageValue for T {}

mod sealed {
    use super::Value;

    pub trait Sent {
        fn message_value(&self) -> Value<'_>;
    }
}

impl sealed::Sent for str {
    fn message_value(&self) -> Value<'_> {
        Value::Text(Cow::Borrowed(self))
    }
}

impl sealed::Sent for String {
    fn message_value(&self) -> Value<'_> {
        Value::Text(Cow::Borrowed(self))
    }
}

impl<T: sealed::Sent + ?Sized> sealed::Sent for &T {
    fn message_value(&self) -> Value<'_> {
        (**self).message_value()
    }
}

macro_rules! integer_values {
    ($($integer:ty),*) => {$(
        impl sealed::Sent for $integer {
            fn message_value(&self) -> Value<'_> {
                Value::Integer(i64::from(*self))
            }
        }
    )*};
}

integer_values!(i8, i16, i32, i64, u8, u16, u32);

impl sealed::Sent for usize {
    fn message_value(&self) -> Value<'_> {
        Value::Unsigned(u64::try_from(*self).expect("BUG: a usize is at most 64 bits"))
    }
}

impl sealed::Sent for u64 {
    fn message_value(&self) -> Value<'_> {
        Value::Unsigned(*self)
    }
}

impl sealed::Sent for isize {
    fn message_value(&self) -> Value<'_> {
        Value::Integer(i64::try_from(*self).expect("BUG: an isize is at most 64 bits"))
    }
}

impl sealed::Sent for Cow<'_, str> {
    fn message_value(&self) -> Value<'_> {
        Value::Text(Cow::Borrowed(self))
    }
}

impl sealed::Sent for f64 {
    fn message_value(&self) -> Value<'_> {
        Value::Number(*self)
    }
}

impl sealed::Sent for bool {
    fn message_value(&self) -> Value<'_> {
        Value::Flag(*self)
    }
}

fn report_too_long(id: &str) {
    std::thread_local!(static REPORTED: RefCell<BTreeSet<String>> = const { RefCell::new(BTreeSet::new()) });
    if REPORTED.with(|reported| reported.borrow_mut().insert(id.to_owned())) {
        crate::log_warn!(
            "message `{}` is too long to send to the host, so it shows its English pattern",
            id
        );
    }
}

#[cfg(test)]
mod tests;
