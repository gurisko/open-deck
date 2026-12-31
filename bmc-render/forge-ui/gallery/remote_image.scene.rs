//! A fetched picture at a shelf card's size and a list row's, loaded, late, pressed and outlined.

use std::time::Duration;

use bmc_forge_ui::motion::Ripple;
use bmc_forge_ui::remote_image::RemoteImage;
use bmc_forge_ui::shape::{RADIUS_LARGE, RADIUS_SMALL};
use bmc_forge_ui::spacing::{BLOCK_GAP, GAP_SMALL, SCREEN_MARGIN};
use bmc_forge_ui::{Theme, TypeRole};
use bmc_gallery::prelude::*;

scene_meta! { title: "Forge UI / Remote Image" }

/// A widget's screenshot, at the card's shape though four times its size.
const CARD_PICTURE: Bitmap = include_bitmap!("assets/mock-widget-previews/weather-full.png");

const CARD: (f32, f32) = (320.0, 120.0);
const THUMB: (f32, f32) = (128.0, 48.0);

fn captioned(theme: &Theme, caption: &str, image: Node) -> Node {
    col(
        props!(gap: GAP_SMALL, cross_align: CrossAlign::Start),
        [
            text(
                caption,
                TypeRole::CAPTION_SMALL.style(theme.scheme.on_surface_variant),
            ),
            image,
        ],
    )
}

#[scene(default)]
fn remote_image(ctx: &mut SceneCtx, ui: &mut Ui) {
    let pressed_ms = ctx
        .slider("Pressed for (ms)", 300.0, 0.0, 700.0, 10.0)
        .get();
    let theme = Theme::default();
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the slider steps through whole, positive milliseconds"
    )]
    let ripple = Ripple::from_hit(
        TouchHit {
            x: 60.0,
            y: 40.0,
            width: CARD.0,
            height: CARD.1,
        },
        Duration::ZERO,
    )
    .sample(Duration::from_millis(pressed_ms as u64));
    ctx.node_stage(ui, Full, move || {
        let picture = ensure_bitmap_registered(&CARD_PICTURE);
        let image = |bitmap, (width, height), radius, ripple| {
            RemoteImage {
                bitmap,
                width,
                height,
                radius,
                ripple,
                outlined: false,
            }
            .view(&theme)
        };
        let outlined = |bitmap| {
            RemoteImage {
                bitmap,
                width: CARD.0,
                height: CARD.1,
                radius: RADIUS_LARGE,
                ripple: None,
                outlined: true,
            }
            .view(&theme)
        };
        row(
            props!(
                padding: SCREEN_MARGIN,
                gap: 2.0 * BLOCK_GAP,
                wrap: true,
                background: theme.scheme.surface,
                flex: 1,
            ),
            [
                captioned(&theme, "card", image(picture, CARD, RADIUS_LARGE, None)),
                captioned(&theme, "card, late", image(None, CARD, RADIUS_LARGE, None)),
                captioned(
                    &theme,
                    "card, pressed",
                    image(picture, CARD, RADIUS_LARGE, ripple),
                ),
                captioned(
                    &theme,
                    "row thumbnail",
                    image(picture, THUMB, RADIUS_SMALL, None),
                ),
                captioned(
                    &theme,
                    "row thumbnail, late",
                    image(None, THUMB, RADIUS_SMALL, None),
                ),
                captioned(&theme, "outlined", outlined(picture)),
                captioned(&theme, "outlined, late", outlined(None)),
            ],
        )
    });
}
