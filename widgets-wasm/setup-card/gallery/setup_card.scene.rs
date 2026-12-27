//! The setup card at every tile a widget is placed in, on Wi-Fi and off it.

use bmc_gallery::prelude::*;
use bmc_wasm_sdk::{ViewportShape, WidgetViewport};
use setup_card::Params;
use setup_card::view::{Card, card_view};

scene_meta! { title: "Widgets / Setup card" }

const TILES: [((u32, u32), &str); 4] = [
    ((1_280, 480), "Fullscreen"),
    ((638, 480), "Large"),
    ((638, 238), "Medium"),
    ((317, 238), "Small"),
];

const ROUND_DIAMETER: u32 = 480;

const NAMES: [&str; 2] = [
    "Weather",
    "A widget with a name far too long for a medium tile",
];

fn params(ctx: &mut SceneCtx) -> Params {
    ctx.group("Card");
    let name = NAMES[ctx.select("Widget name", &NAMES, 0).get()];
    Params {
        widget_name: name.to_owned(),
        link_path: "/w/0b6f3c52-9d1e-4f7a-8c2b-5e4d3a2f1b0c".to_owned(),
        scan_hint: "Scan to set up".to_owned(),
        scan_hint_compact: "Scan on the Deck's Wi-Fi".to_owned(),
        network_hint: "Use a phone on the same Wi-Fi".to_owned(),
        offline_hint: "Connect the Deck to Wi-Fi first".to_owned(),
    }
}

fn only_tile(ctx: &mut SceneCtx) -> Option<usize> {
    let labels: Vec<&str> = ["All"]
        .into_iter()
        .chain(TILES.iter().map(|(_, label)| *label))
        .collect();
    ctx.select("Size", &labels, 0).get().checked_sub(1)
}

fn tiles(ctx: &mut SceneCtx, ui: &mut Ui, station_ip: &'static str) {
    let only = only_tile(ctx);
    let params = params(ctx);
    ctx.wrapping_flow(
        ui,
        TILES
            .into_iter()
            .enumerate()
            .filter(|(at, _)| only.is_none_or(|wanted| wanted == *at))
            .map(|(_, ((width, height), label))| {
                let params = params.clone();
                titled(label, (width, height), move || {
                    let viewport = WidgetViewport {
                        width,
                        height,
                        shape: ViewportShape::Rectangular,
                    };
                    card_view(&Card::new(viewport, &params, station_ip))
                })
            }),
    );
}

#[scene(default)]
fn online(ctx: &mut SceneCtx, ui: &mut Ui) {
    tiles(ctx, ui, "192.168.100.200");
}

#[scene]
fn offline(ctx: &mut SceneCtx, ui: &mut Ui) {
    tiles(ctx, ui, "");
}

#[scene]
fn round(ctx: &mut SceneCtx, ui: &mut Ui) {
    let offline = ctx.toggle("Offline", false).get();
    let params = params(ctx);
    let diameter =
        usize::try_from(ROUND_DIAMETER).expect("BUG: a round frame is a few hundred pixels");
    ctx.node_stage(ui, Round(diameter), move || {
        let viewport = WidgetViewport {
            width: ROUND_DIAMETER,
            height: ROUND_DIAMETER,
            shape: ViewportShape::Round,
        };
        card_view(&Card::new(
            viewport,
            &params,
            if offline { "" } else { "192.168.100.200" },
        ))
    });
}
