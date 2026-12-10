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

use crate::model::LaunchData;

#[must_use]
pub(super) fn next_launch(intl: &Intl) -> String {
    format_message!(
        intl,
        default_message: "Next Launch",
        description: "SpaceX Launch widget, the title, after the name Space X; at most 400 px at 24 px type",
    )
}

#[must_use]
pub(super) fn mission_caption(intl: &Intl) -> String {
    format_message!(
        intl,
        default_message: "Mission name",
        description: "SpaceX Launch widget, the caption under the name of the next launch's mission; at most 400 px at 24 px type",
    )
}

/// The mission's name, or that it has none yet.
#[must_use]
pub(super) fn mission(intl: &Intl, data: &LaunchData) -> String {
    data.mission_name.clone().unwrap_or_else(|| {
        format_message!(
            intl,
            default_message: "Unknown Mission",
            description: "SpaceX Launch widget, in place of the name of the next launch's mission, when it is not known; at most 260 px at 20 px type",
        )
    })
}

/// A value the launch may do without.
#[must_use]
pub(super) fn not_available(intl: &Intl) -> String {
    format_message!(
        intl,
        default_message: "N/A",
        description: "SpaceX Launch widget, in place of the value of a labelled row, Booster, Payload or Spacecraft, when the launch has none or it is not known; at most 100 px at 16 px type",
    )
}
