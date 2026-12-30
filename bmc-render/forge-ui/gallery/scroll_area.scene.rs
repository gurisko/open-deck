//! Shelves stacked taller than the screen in a scroll area under a fixed top bar,
//! as the store's Discover screen holds them, scrolled as far as the knob says.

use bmc_forge_ui::pill_button::{Emphasis, HEIGHT as BUTTON_HEIGHT};
use bmc_forge_ui::scroll_area::ScrollArea;
use bmc_forge_ui::shelf::{Shelf, ShelfCard, ShelfGeometry};
use bmc_forge_ui::spacing::{BLOCK_GAP, GAP_SMALL, SCREEN_MARGIN};
use bmc_forge_ui::{PillButton, Theme};
use bmc_gallery::prelude::*;

scene_meta! { title: "Forge UI / Scroll Area" }

const CARD_PICTURE: Bitmap = include_bitmap!("assets/mock-widget-previews/weather-full.png");
const WIDTH: f32 = 1_280.0;
const TOP_BAR: f32 = BUTTON_HEIGHT + 2.0 * GAP_SMALL;
const CARD_WIDTH: f32 = 320.0;
const PICTURE_HEIGHT: f32 = 120.0;
const SHELVES: [(&str, usize); 4] = [("Featured", 6), ("Space", 3), ("Sport", 4), ("Finance", 2)];

fn shelves(theme: &Theme, area: &ScrollArea<'_>) -> Node {
    let card_height = ShelfCard::height(PICTURE_HEIGHT);
    let pitch = Shelf::height(card_height) + BLOCK_GAP;
    let picture = ensure_bitmap_registered(&CARD_PICTURE);
    let mut top = 0.0;
    let mut blocks = Vec::new();
    for (title, count) in SHELVES {
        // What is out of view is left out, as a long Discover list would need.
        if area.shows(top, pitch) {
            let geometry = ShelfGeometry {
                width: WIDTH,
                card_width: CARD_WIDTH,
                count,
            };
            blocks.push(col(
                props!(inset_top: top, inset_left: 0.0),
                [Shelf {
                    title,
                    page_label: None,
                    geometry,
                    card_height,
                    offset: 0.0,
                    key: title,
                }
                .view(theme, |_| {
                    ShelfCard {
                        image: picture,
                        width: CARD_WIDTH,
                        image_height: PICTURE_HEIGHT,
                        title: "Weather",
                        supporting: title,
                        lit: false,
                        ripple: None,
                    }
                    .view(theme)
                })],
            ));
        }
        top += pitch;
    }
    col(props!(width: WIDTH, height: top), blocks)
}

/// How tall the shelves stand together.
fn content_height() -> f32 {
    let pitch = Shelf::height(ShelfCard::height(PICTURE_HEIGHT)) + BLOCK_GAP;
    pitch * 4.0
}

fn top_bar(theme: &Theme) -> Node {
    row(
        props!(
            inset_top: 0.0,
            inset_left: 0.0,
            width: WIDTH,
            height: TOP_BAR,
            padding: GAP_SMALL,
            gap: GAP_SMALL,
            background: theme.scheme.surface,
            cross_align: CrossAlign::Center,
        ),
        [
            col(props!(width: SCREEN_MARGIN - GAP_SMALL), []),
            PillButton {
                emphasis: Emphasis::Filled,
                ..PillButton::new("Discover", "discover")
            }
            .view(theme),
            PillButton::new("Installed", "installed").view(theme),
            PillButton::new("Updates", "updates").view(theme),
        ],
    )
}

#[scene(default)]
fn scroll_area(ctx: &mut SceneCtx, ui: &mut Ui) {
    let scrolled = ctx.slider("Scrolled (px)", 120.0, 0.0, 600.0, 10.0).get();
    let indicator = ctx.toggle("Indicator", true).get();
    let theme = Theme::default();
    ctx.node_stage(ui, Full, move || {
        let mut area = ScrollArea {
            width: WIDTH,
            height: 480.0 - TOP_BAR,
            content_height: content_height(),
            offset: 0.0,
            indicator,
            key: "shelves",
        };
        area.offset = scrolled.clamp(0.0, area.max_offset());
        col(
            props!(background: theme.scheme.surface, flex: 1),
            [
                col(
                    props!(inset_top: TOP_BAR, inset_left: 0.0),
                    [area.view(&theme, shelves(&theme, &area))],
                ),
                // After the area, so the shelves scrolled up pass under it.
                top_bar(&theme),
            ],
        )
    });
}
