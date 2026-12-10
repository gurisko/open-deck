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

//! The copy several layouts draw alike.

use bmc_wasm_sdk::{Intl, format_message};

#[must_use]
pub(super) fn low_temperature(intl: &Intl) -> String {
    format_message!(
        intl,
        default_message: "Low T.",
        description: "Weather widget, the caption over today's lowest temperature, after a down arrow; English abbreviates Temperature; at most 74 px at 20 px type",
    )
}

#[must_use]
pub(super) fn high_temperature(intl: &Intl) -> String {
    format_message!(
        intl,
        default_message: "High T.",
        description: "Weather widget, the caption over today's highest temperature, after an up arrow; English abbreviates Temperature; at most 74 px at 20 px type",
    )
}

#[must_use]
pub(super) fn sunrise(intl: &Intl) -> String {
    format_message!(
        intl,
        default_message: "Sunrise",
        description: "Weather widget, the caption over the time the sun rises today, after a sun icon; at most 70 px at 20 px type",
    )
}

#[must_use]
pub(super) fn sunset(intl: &Intl) -> String {
    format_message!(
        intl,
        default_message: "Sunset",
        description: "Weather widget, the caption over the time the sun sets today, after a sun icon; at most 70 px at 20 px type",
    )
}

#[must_use]
pub(super) fn today(intl: &Intl) -> String {
    format_message!(
        intl,
        default_message: "Today",
        description: "Weather widget, the first day of the forecast, above the names of the weekdays that follow; at most 120 px at 20 px type",
    )
}
