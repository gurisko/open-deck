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

use bmc_wasm_protocol::message::{Part, Request, decode_parts};

use crate::Translation;

#[link(wasm_import_module = "env")]
unsafe extern "C" {
    fn host_format_message(
        request_ptr: *const u8,
        request_len: u32,
        out_ptr: *mut u8,
        out_len: u32,
    ) -> i32;
    fn host_format_message_parts(
        request_ptr: *const u8,
        request_len: u32,
        out_ptr: *mut u8,
        out_len: u32,
    ) -> i32;
    fn host_register_translator_file(
        language_ptr: *const u8,
        language_len: u32,
        reference_ptr: *const u8,
    ) -> i32;
}

/// Fits most messages in one host call,
/// and a longer one costs a second.
const READ_HINT: usize = 64;

#[cfg(test)]
std::thread_local!(static ANSWERS: core::cell::Cell<(usize, usize)> = const { core::cell::Cell::new((0, 0)) });

/// How many registrations the host has taken
/// and refused on this thread.
#[cfg(test)]
pub(super) fn answers() -> (usize, usize) {
    ANSWERS.get()
}

#[derive(Clone)]
pub(super) struct Wording;

impl Wording {
    /// The host keeps each file once,
    /// however often a handle registers it.
    pub(super) fn with_files(files: &'static [Translation], _uid: Option<&'static str>) -> Self {
        for file in files {
            let language = file.language;
            // SAFETY: both stay borrowed for the call,
            //         which only reads their bytes.
            let refused = unsafe {
                host_register_translator_file(
                    language.as_ptr(),
                    crate::ffi_u32(language.len()),
                    file.source.package_ref().as_bytes().as_ptr(),
                )
            } != 0;
            if refused {
                crate::log_warn!("the host refused the translator file for `{}`", language);
            }
            #[cfg(test)]
            ANSWERS.set(match ANSWERS.get() {
                (taken, refusals) if refused => (taken, refusals + 1),
                (taken, refusals) => (taken + 1, refusals),
            });
        }
        Self
    }

    #[expect(
        clippy::unused_self,
        reason = "the host holds the catalog here, and natively the handle does, so both take it"
    )]
    pub(super) fn word(&self, sent: &[u8], request: Request<'_>) -> String {
        // SAFETY: the host reads `sent` and writes
        // at most `out_len` bytes at `out_ptr`.
        crate::read_host_string(READ_HINT, |out_ptr, out_len| unsafe {
            host_format_message(sent.as_ptr(), crate::ffi_u32(sent.len()), out_ptr, out_len)
        })
        .unwrap_or_else(|| request.default_message.into_owned())
    }

    #[expect(
        clippy::unused_self,
        reason = "the host holds the catalog here, and natively the handle does, so both take it"
    )]
    pub(super) fn word_parts(
        &self,
        sent: &[u8],
        _request: Request<'_>,
    ) -> Option<Vec<Part<'static>>> {
        // SAFETY: the host reads `sent` and writes
        // at most `out_len` bytes at `out_ptr`.
        let answer = crate::read_host_bytes(READ_HINT, |out_ptr, out_len| unsafe {
            host_format_message_parts(sent.as_ptr(), crate::ffi_u32(sent.len()), out_ptr, out_len)
        })?;
        decode_parts(&answer)
    }
}
