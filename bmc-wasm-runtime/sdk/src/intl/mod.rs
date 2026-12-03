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
//! file for the widget laid over them, and English under both.
//!
//! Natively the same `bmc_intl` words it, so a native test reads what the device shows.
//! It finds the pack's file by the uid of the crate's `manifest.json`, and none without one.
//!
//! On the device a handle words by every file its widget registered,
//! natively by its own: several widgets share one native thread.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::BTreeSet;

pub use bmc_wasm_protocol::message::Value;
use bmc_wasm_protocol::message::{REQUEST_MAX_LEN, Request, encode_request};

use crate::Translation;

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

    /// The message in the device language, or its English pattern
    /// as written where the request is too long to send.
    #[doc(hidden)]
    #[must_use]
    pub fn __format(
        &self,
        id: &str,
        default_message: &str,
        values: &[(&str, Value<'_>)],
    ) -> String {
        let request = Request {
            id: Cow::Borrowed(id),
            default_message: Cow::Borrowed(default_message),
            values: values
                .iter()
                .map(|(name, value)| (Cow::Borrowed(*name), value.clone()))
                .collect(),
        };
        let Some(sent) = encode_request(&request).filter(|sent| sent.len() <= REQUEST_MAX_LEN)
        else {
            report_too_long(id);
            return default_message.to_owned();
        };
        self.0.word(&sent, request)
    }
}

impl core::fmt::Debug for Intl {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Intl").finish_non_exhaustive()
    }
}

/// What a message's placeholder takes.
pub trait MessageValue {
    fn message_value(&self) -> Value<'_>;
}

impl MessageValue for str {
    fn message_value(&self) -> Value<'_> {
        Value::Text(Cow::Borrowed(self))
    }
}

impl MessageValue for String {
    fn message_value(&self) -> Value<'_> {
        Value::Text(Cow::Borrowed(self))
    }
}

impl<T: MessageValue + ?Sized> MessageValue for &T {
    fn message_value(&self) -> Value<'_> {
        (**self).message_value()
    }
}

macro_rules! integer_values {
    ($($integer:ty),*) => {$(
        impl MessageValue for $integer {
            fn message_value(&self) -> Value<'_> {
                Value::Integer(i64::from(*self))
            }
        }
    )*};
}

integer_values!(i8, i16, i32, i64, u8, u16, u32);

impl MessageValue for usize {
    fn message_value(&self) -> Value<'_> {
        Value::Unsigned(u64::try_from(*self).expect("BUG: a usize is at most 64 bits"))
    }
}

impl MessageValue for u64 {
    fn message_value(&self) -> Value<'_> {
        Value::Unsigned(*self)
    }
}

impl MessageValue for isize {
    fn message_value(&self) -> Value<'_> {
        Value::Integer(i64::try_from(*self).expect("BUG: an isize is at most 64 bits"))
    }
}

impl MessageValue for Cow<'_, str> {
    fn message_value(&self) -> Value<'_> {
        Value::Text(Cow::Borrowed(self))
    }
}

impl MessageValue for f64 {
    fn message_value(&self) -> Value<'_> {
        Value::Number(*self)
    }
}

impl MessageValue for bool {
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
