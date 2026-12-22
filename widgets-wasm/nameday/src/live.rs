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

//! The entry points the host calls.

use bmc_wasm_sdk::prelude::*;
use bmc_wasm_sdk::*;

use crate::manifest_params;
use crate::screens::{DATE_UNKNOWN, Names, ViewData, nameday_view};
use crate::source::{self, NamedayData, NamedaySource, is_today};

struct Nameday {
    intl: Intl,
    source: source::Names,
    /// The last accepted day's names, shown only on that day.
    names: Option<NamedayData>,
}

impl Nameday {
    fn on_names(&mut self, names: NamedayData) {
        self.names = Some(names);
        request_frame();
    }

    /// Names from a past day now read as loading.
    #[expect(clippy::unused_self, reason = "the SDK calls this as a method")]
    fn on_day_change(&mut self, (): ()) {
        request_frame();
    }
}

#[widget(intl)]
impl Widget for Nameday {
    fn init(me: &Building<Self>) -> Self {
        Self {
            intl: me.intl(),
            source: NamedaySource::new(
                Notify::new(me, Self::on_names),
                Notify::new(me, Self::on_day_change),
            ),
            names: None,
        }
    }

    fn render(&mut self, _delta_ms: u32) {
        let ws = widget_size();
        let params = manifest_params::Params::current();
        // A past day's names are wrong, not stale. Checked per frame,
        // so a frame drawn before the day check fires hides them too.
        let today = self
            .names
            .as_ref()
            .filter(|names| is_today(&names.fetched_at));

        let names = match today {
            None => Names::Loading,
            Some(today) => today
                .names_for(params.country)
                .map_or(Names::Missing, |names| Names::Known(names.to_owned())),
        };
        let date = params.show_date.then(|| {
            today
                .and_then(|today| {
                    today.fetched_at.time.format_date(
                        Some(&today.fetched_at.tz),
                        DateShape::Numeric,
                        NameWidth::Abbreviated,
                    )
                })
                .unwrap_or_else(|| DATE_UNKNOWN.to_owned())
        });

        let view = ViewData {
            size: ws,
            country: params.country,
            names,
            date,
        };
        let _ = render_ui(ws.width, ws.height, nameday_view(&self.intl, &view));
    }

    fn on_params_update(&mut self) {
        // Names for all supported countries are cached in the state, so a country
        // change (or any other param change) only needs a re-render, never a fetch.
        request_frame();
    }

    fn on_system_update(&mut self) {
        // A new timezone may move today to another date.
        self.source.with_mut(NamedaySource::check_day);
        request_frame();
    }
}
