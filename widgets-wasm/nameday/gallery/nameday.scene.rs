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

//! Each state at every design size,
//! and on the two panels that have no bucket of their own.

use bmc_gallery::prelude::*;
use bmc_wasm_sdk::WidgetSize;
use nameday::intl;
use nameday::screens::{Names, fixtures, nameday_view};

scene_meta! { title: "Widgets / Nameday" }

const FRAMES: [((u32, u32), &str); 6] = [
    ((1_280, 480), "Fullscreen"),
    ((638, 480), "Large"),
    ((638, 238), "Medium"),
    ((317, 238), "Small"),
    ((480, 320), "BMM101"),
    ((320, 240), "BMM100"),
];

const STATES: [&str; 3] = ["Names", "No data", "Loading"];

fn pick_names(ctx: &mut SceneCtx) -> Names {
    match ctx.select("State", &STATES, 0).get() {
        1 => Names::Missing,
        2 => Names::Loading,
        _ => Names::Known("Adam a Eva".to_owned()),
    }
}

#[scene(default)]
fn sizes(ctx: &mut SceneCtx, ui: &mut Ui) {
    let names = pick_names(ctx);
    let show_date = ctx.toggle("Show date", true).get();
    system_settings(ctx);
    ctx.wrapping_flow(
        ui,
        FRAMES.into_iter().map(|((width, height), label)| {
            let mut view =
                fixtures::czechia(WidgetSize::from_dimensions(width, height), names.clone());
            if !show_date {
                view.date = None;
            }
            titled(label, (width, height), move || nameday_view(&intl(), &view))
        }),
    );
}
