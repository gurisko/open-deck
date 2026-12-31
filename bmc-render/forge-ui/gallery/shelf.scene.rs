//! Two shelves as the store's Discover screen stacks them: one longer than the screen,
//! scrolled as far as the knob says, and one it shows whole.

use std::time::Duration;

use bmc_forge_ui::Theme;
use bmc_forge_ui::motion::{Ripple, RippleSample};
use bmc_forge_ui::shelf::{Shelf, ShelfCard, ShelfGeometry};
use bmc_forge_ui::spacing::BLOCK_GAP;
use bmc_gallery::prelude::*;

scene_meta! { title: "Forge UI / Shelf" }

const CARD_PICTURES: [Bitmap; 2] = [
    include_bitmap!("assets/mock-widget-previews/weather-full.png"),
    include_bitmap!("assets/mock-widget-previews/weather-medium.png"),
];
/// A 320 × 120 picture inside the tile's padding.
const CARD_WIDTH: f32 = 336.0;
const PICTURE_HEIGHT: f32 = 120.0;
const FEATURED: [(&str, &str); 7] = [
    ("Formula 1", "Sport"),
    ("Nameday", "Installed"),
    ("SpaceX launch", "Space"),
    ("Ticker", "Finance"),
    ("ISS position", "Space"),
    ("Moon", "Space"),
    ("Weather radar", "Weather"),
];
const SPACE: [(&str, &str); 2] = [("ISS position", "Space"), ("SpaceX launch", "Space")];

fn shelf_of(
    theme: &Theme,
    title: &str,
    cards: &[(&str, &str)],
    offset: f32,
    pressed: Option<(usize, RippleSample)>,
) -> Node {
    let geometry = ShelfGeometry {
        width: 1_280.0,
        card_width: CARD_WIDTH,
        count: cards.len(),
    };
    let offset = offset.clamp(0.0, geometry.max_offset());
    let label = format!("{} / {}", geometry.page(offset) + 1, geometry.page_count());
    let pictures = CARD_PICTURES.each_ref().map(ensure_bitmap_registered);
    Shelf {
        title,
        page_label: (geometry.page_count() > 1).then_some(label.as_str()),
        geometry,
        card_height: ShelfCard::height(PICTURE_HEIGHT),
        offset,
        key: title,
    }
    .view(theme, |index| {
        let (name, supporting) = cards[index];
        ShelfCard {
            // Every fourth card still loading its picture.
            image: if index % 4 == 3 {
                None
            } else {
                pictures[index % 2]
            },
            width: CARD_WIDTH,
            image_height: PICTURE_HEIGHT,
            title: name,
            supporting,
            lit: supporting == "Installed",
            ripple: pressed.and_then(|(card, ripple)| (card == index).then_some(ripple)),
        }
        .view(theme)
    })
}

#[scene(default)]
fn shelf(ctx: &mut SceneCtx, ui: &mut Ui) {
    let scrolled = ctx.slider("Scrolled (cards)", 0.0, 0.0, 4.0, 0.1).get();
    let pressed_ms = ctx.slider("Pressed for (ms)", 0.0, 0.0, 700.0, 10.0).get();
    let theme = Theme::default();
    let pitch = CARD_WIDTH + BLOCK_GAP;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the slider steps through whole, positive milliseconds"
    )]
    let ripple = Ripple::from_hit(
        TouchHit {
            x: 100.0,
            y: 50.0,
            width: CARD_WIDTH,
            height: PICTURE_HEIGHT,
        },
        Duration::ZERO,
    )
    .sample(Duration::from_millis(pressed_ms as u64))
    .filter(|_| pressed_ms > 0.0);
    ctx.node_stage(ui, Full, move || {
        col(
            props!(gap: BLOCK_GAP, background: theme.scheme.surface, flex: 1),
            [
                shelf_of(&theme, "Featured", &FEATURED, scrolled * pitch, None),
                shelf_of(
                    &theme,
                    "Space",
                    &SPACE,
                    0.0,
                    ripple.map(|ripple| (0, ripple)),
                ),
            ],
        )
    });
}
