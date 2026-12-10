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

//! The copy several screens draw alike.

use bmc_wasm_sdk::{Intl, format_message};

use crate::screens::reading;
use crate::summary::DeviceStatus;

#[must_use]
pub fn device_count(intl: &Intl, count: usize) -> String {
    format_message!(
        intl,
        default_message: "{count, plural, one {{shown} Device} other {{shown} Devices}}",
        description: "Fleet Management widget, in the header after the name of the fleet or of one miner model, how many miners it has; count picks the plural and shown is that count as written, such as 1 043; one line, about 90 pixels wide at 14 pixels high",
        values: { count: count, shown: reading::count(count) },
    )
}

#[must_use]
pub fn auth_failures(intl: &Intl, count: usize) -> String {
    format_message!(
        intl,
        default_message: "{count, plural, one {{shown} Auth failure} other {{shown} Auth failures}}",
        description: "Fleet Management widget, in red in the Fleet Status tile, how many miners the widget cannot read for want of a working account, whether they refuse its login or it has none for them; count picks the plural and shown is that count as written, such as 12; about 220 pixels wide at most, at 14 pixels high",
        values: { count: count, shown: reading::count(count) },
    )
}

#[must_use]
pub fn status(intl: &Intl, status: DeviceStatus) -> String {
    match status {
        DeviceStatus::Ok => format_message!(
            intl,
            default_message: "OK",
            description: "Fleet Management widget, the state of a miner that runs as it should; about 180 pixels wide at most, at 22 pixels high",
        ),
        DeviceStatus::Degraded => format_message!(
            intl,
            default_message: "Degraded",
            description: "Fleet Management widget, the state of a miner that runs with far less hashrate than it should; about 180 pixels wide at most, at 22 pixels high",
        ),
        DeviceStatus::Unreachable => format_message!(
            intl,
            default_message: "Unreachable",
            description: "Fleet Management widget, the state of a miner that does not answer on the network; about 180 pixels wide at most, at 22 pixels high",
        ),
        DeviceStatus::ApiError => format_message!(
            intl,
            default_message: "API error",
            description: "Fleet Management widget, the state of a miner that answers with an error in place of its readings; about 180 pixels wide at most, at 22 pixels high",
        ),
        DeviceStatus::AuthError => format_message!(
            intl,
            default_message: "Login rejected",
            description: "Fleet Management widget, the state of a miner that refuses the login of the account the widget uses; about 180 pixels wide at most, at 22 pixels high",
        ),
        DeviceStatus::AccountUnusable => format_message!(
            intl,
            default_message: "Check account",
            description: "Fleet Management widget, the state of a miner whose account is missing from the widget's settings or cannot be used, so the operator is to check it; about 180 pixels wide at most, at 22 pixels high",
        ),
    }
}

#[must_use]
pub fn fleet_status(intl: &Intl) -> String {
    format_message!(
        intl,
        default_message: "Fleet Status",
        description: "Fleet Management widget, the label of the tile that counts the miners running well, running badly and off; about 220 pixels wide at most, at 16 pixels high",
    )
}

#[must_use]
pub fn hashrate(intl: &Intl) -> String {
    format_message!(
        intl,
        default_message: "Hashrate",
        description: "Fleet Management widget, the label of the hashrate of the fleet, a model or one miner, over a chart and as a table's column heading; about 120 pixels wide at most, at 20 pixels high",
    )
}

#[must_use]
pub fn efficiency(intl: &Intl) -> String {
    format_message!(
        intl,
        default_message: "Efficiency",
        description: "Fleet Management widget, the label of the energy spent per hash, in J/TH, in a tile and as a table's column heading; about 120 pixels wide at most, at 20 pixels high",
    )
}

#[must_use]
pub fn power(intl: &Intl) -> String {
    format_message!(
        intl,
        default_message: "Power",
        description: "Fleet Management widget, the label of the electric power consumed, in W, in a tile and as a table's column heading; about 100 pixels wide at most, at 20 pixels high",
    )
}

#[must_use]
pub fn average_temperature(intl: &Intl) -> String {
    format_message!(
        intl,
        default_message: "Avg",
        description: "Fleet Management widget, the label of the average temperature, beside a thermometer icon and as a table's column heading; about 60 pixels wide at most, at 20 pixels high",
    )
}

#[must_use]
pub fn lowest_temperature(intl: &Intl) -> String {
    format_message!(
        intl,
        default_message: "Min",
        description: "Fleet Management widget, the label of the lowest temperature, beside a thermometer icon; about 60 pixels wide at most, at 20 pixels high",
    )
}

#[must_use]
pub fn highest_temperature(intl: &Intl) -> String {
    format_message!(
        intl,
        default_message: "Max",
        description: "Fleet Management widget, the label of the highest temperature, beside a thermometer icon; about 60 pixels wide at most, at 20 pixels high",
    )
}

#[must_use]
pub fn model(intl: &Intl) -> String {
    format_message!(
        intl,
        default_message: "Model",
        description: "Fleet Management widget, the heading of the table column that names each miner model; about 100 pixels wide at most, at 14 pixels high",
    )
}

#[must_use]
pub fn hostname(intl: &Intl) -> String {
    format_message!(
        intl,
        default_message: "Hostname",
        description: "Fleet Management widget, the heading of the table column that names each miner by its name on the network; about 100 pixels wide at most, at 14 pixels high",
    )
}

#[must_use]
pub fn miner_state(intl: &Intl) -> String {
    format_message!(
        intl,
        default_message: "State",
        description: "Fleet Management widget, the label of the tile that says whether one miner runs well, above a word such as Degraded; about 200 pixels wide at most, at 16 pixels high",
    )
}

#[must_use]
pub fn addresses(intl: &Intl) -> String {
    format_message!(
        intl,
        default_message: "IP/MAC",
        description: "Fleet Management widget, the label of the tile with one miner's IP address and its MAC address below; about 200 pixels wide at most, at 16 pixels high",
    )
}

#[must_use]
pub fn searching(intl: &Intl) -> String {
    format_message!(
        intl,
        default_message: "Searching for miners…",
        description: "Fleet Management widget, across the empty widget while it looks for miners on the network; one line, about 440 pixels wide at most, at 20 pixels high",
    )
}

/// What the empty fleet asks of the user, on every device.
#[must_use]
pub fn searching_hint(intl: &Intl) -> String {
    format_message!(
        intl,
        default_message: "Make sure miners are on this network and their accounts are picked in the widget settings",
        description: "Fleet Management widget, under “Searching for miners…” on the empty widget; wraps at about 360 pixels wide on the BMM 101, at 14 pixels high",
    )
}
