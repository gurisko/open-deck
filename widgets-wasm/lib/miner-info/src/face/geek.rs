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

//! The Geek face on the rectangular panels: one miner's readings beside the
//! BTC price, in the titled list the BMM101 frame draws; the small panel gets
//! the same list at its own type size.

use bmc_wasm_sdk::{Intl, Node, format_message};

use super::{hashrate, icons, ip_line, label, power, text_line, titled_lines};
use crate::format::{self, Reading};
use crate::layout::{self, Panel};
use crate::model::{MinerData, PublicData};

#[must_use]
pub fn geek(intl: &Intl, panel: Panel, miner: &MinerData, public: &PublicData) -> Node {
    let sizes = layout::list_layout(panel).text;
    let line = |name: String, value: Reading| text_line(intl, name, value, sizes);
    let title = format_message!(
        intl,
        default_message: "Miner Info - Geek",
        description: "Miner Info widgets, the title over the Geek variant's readings: the widget's name and the variant's, as the web app names them",
    );
    titled_lines(
        panel,
        &icons::GEEK,
        &title,
        vec![
            line(label::current_hashrate(intl), hashrate(miner)),
            line(
                label::temperature(intl),
                format::temperature(miner.temperature),
            ),
            line(label::power_consumption(intl), power(miner)),
            line(label::uptime(intl), format::uptime(miner.uptime)),
            ip_line(intl, miner, sizes),
            line(
                label::btc_price(intl),
                format::money(public.btc_price).whole(intl),
            ),
        ],
    )
}
