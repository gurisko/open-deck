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

//! View tree for the ISS widget: size dispatch plus loading/error states.

pub mod globe;
pub mod panels;

use bmc_wasm_sdk::*;

use crate::model::IssData;

/// Why no position could be loaded.
#[derive(Clone, Copy, Debug)]
pub enum Failure {
    Network,
    Status(u32),
}

pub(crate) const TITLE: Message = message_descriptor!(
    default_message: "ISS Position",
    description: "ISS Position widget, the title; ISS is the International Space Station; at most 280 px at 18 px type on the smallest size, with more room where it is drawn larger",
);

#[must_use]
pub fn current_view(
    intl: &Intl,
    data: &IssData,
    size: WidgetSize,
    now_unix_secs: f64,
    transition_ms: u32,
) -> Node {
    match size.variant {
        // The globe needs a TLE to draw the orbital track and propagate the
        // live subpoint; without one, fall back to the table-only large view
        // rather than show a bare, drifting globe.
        SizeVariant::Full if data.tle.is_some() => {
            panels::full(intl, data, now_unix_secs, transition_ms)
        }
        SizeVariant::Full | SizeVariant::Large => panels::large(intl, data),
        SizeVariant::Medium => panels::medium(intl, data),
        SizeVariant::Small => panels::small(intl, data),
    }
}

/// Centered loading message.
#[must_use]
pub fn loading_view(intl: &Intl) -> Node {
    let loading = format_message!(
        intl,
        default_message: "Loading…",
        description: "ISS Position widget, shown alone while the station's position loads; at most 250 px at 24 px type",
    );
    col(
        props!(padding: 32.0, background: BLACK),
        [text(loading, style!(size: 24, color: GRAY_30))],
    )
}

/// Title plus an error banner with the failure detail.
#[must_use]
pub fn error_view(intl: &Intl, failure: Failure) -> Node {
    let failed = format_message!(
        intl,
        default_message: "Failed to load data",
        description: "ISS Position widget, the title of the error in place of the station's position; the cause follows below",
    );
    let detail = match failure {
        Failure::Network => format_message!(
            intl,
            default_message: "Network error",
            description: "ISS Position widget, under Failed to load data: the device could not reach the server",
        ),
        Failure::Status(status) => format_message!(
            intl,
            default_message: "API request failed ({status})",
            description: "ISS Position widget, under Failed to load data: the server sent no position; status is an HTTP status code such as 503",
            values: { status: status },
        ),
    };
    col(
        props!(padding: 32.0, gap: 16.0, background: BLACK),
        [
            text(
                format_lazy(intl, &TITLE),
                style!(size: 24, weight: FontWeight::BOLD),
            ),
            notification(NotificationKind::Error, failed, detail),
        ],
    )
}
