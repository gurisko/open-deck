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

//! The readings' names that several faces draw.

use bmc_wasm_sdk::{Intl, format_message};

pub(super) fn hashrate(intl: &Intl) -> String {
    format_message!(
        intl,
        default_message: "Hashrate",
        description: "Miner Info widgets, the label of the miner's hashrate; about 130 pixels wide at most",
    )
}

pub(super) fn current_hashrate(intl: &Intl) -> String {
    format_message!(
        intl,
        default_message: "Current Hashrate",
        description: "Miner Info widgets, a line in the list of readings, its value to the right: the hashrate the miner runs at now",
    )
}

pub(super) fn temperature(intl: &Intl) -> String {
    format_message!(
        intl,
        default_message: "Temperature",
        description: "Miner Info widgets, the label of the miner's temperature; about 130 pixels wide at most",
    )
}

pub(super) fn power_consumption(intl: &Intl) -> String {
    format_message!(
        intl,
        default_message: "Power Consumption",
        description: "Miner Info widgets, a line in the list of readings, its value to the right: the power the miner draws",
    )
}

/// For a block of the Info Overload grid.
pub(super) fn power_consumption_in_block(intl: &Intl) -> String {
    format_message!(
        intl,
        default_message: "Power Consump.",
        description: "Miner Info widgets, the label above the power the miner draws, shortened to fit about 130 pixels",
    )
}

/// For a quadrant of the round gauge.
pub(super) fn power_consumption_in_quadrant(intl: &Intl) -> String {
    format_message!(
        intl,
        default_message: "Power Cons.",
        description: "Miner Info widgets, the label under the power the miner draws, shortened to fit a quarter of a round screen",
    )
}

pub(super) fn mcr(intl: &Intl) -> String {
    format_message!(
        intl,
        default_message: "MCR",
        description: "Miner Info widgets, the label of a percentage: the miner's real hashrate as a share of the nominal one. An abbreviation people in Bitcoin mining use, usually kept as it is",
    )
}

pub(super) fn fan_speed(intl: &Intl) -> String {
    format_message!(
        intl,
        default_message: "Fan Speed",
        description: "Miner Info widgets, the label of the speed of the miner's fan; about 130 pixels wide at most",
    )
}

pub(super) fn uptime(intl: &Intl) -> String {
    format_message!(
        intl,
        default_message: "Miner Uptime",
        description: "Miner Info widgets, the label of how long the miner has been running; about 130 pixels wide at most",
    )
}

pub(super) fn btc_price(intl: &Intl) -> String {
    format_message!(
        intl,
        default_message: "BTC Price",
        description: "Miner Info widgets, the label of the price of one bitcoin; about 130 pixels wide at most",
    )
}

pub(super) fn btc_change(intl: &Intl) -> String {
    format_message!(
        intl,
        default_message: "Bitcoin (24h)",
        description: "Miner Info widgets, the label above how much the price of bitcoin changed over the last 24 hours, a percentage; about 130 pixels wide at most",
    )
}

pub(super) fn block_height(intl: &Intl) -> String {
    format_message!(
        intl,
        default_message: "Block Height",
        description: "Miner Info widgets, the label above the number of the latest Bitcoin block; about 130 pixels wide at most",
    )
}

pub(super) fn estimated_adjustment(intl: &Intl) -> String {
    format_message!(
        intl,
        default_message: "Est. Diff. Adjust.",
        description: "Miner Info widgets, the label above the estimated next adjustment of Bitcoin's mining difficulty, a percentage; shortened to fit about 130 pixels",
    )
}

pub(super) fn previous_adjustment(intl: &Intl) -> String {
    format_message!(
        intl,
        default_message: "Prev. Diff. Adjust.",
        description: "Miner Info widgets, the label above the previous adjustment of Bitcoin's mining difficulty, a percentage; shortened to fit about 130 pixels",
    )
}

pub(super) fn fees(intl: &Intl) -> String {
    format_message!(
        intl,
        default_message: "Fees (144 Blocks)",
        description: "Miner Info widgets, the label above the share of the block reward that transaction fees made over the last 144 blocks, a count of blocks, not a time span; about 130 pixels wide at most",
    )
}

pub(super) fn hashvalue(intl: &Intl) -> String {
    format_message!(
        intl,
        default_message: "Hashvalue",
        description: "Miner Info widgets, the label above what a terahash per second earns in a day, such as 70 sat/TH/d; about 130 pixels wide at most",
    )
}
