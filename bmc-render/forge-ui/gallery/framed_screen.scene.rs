//! A widget's screenshot drawn as the Deck's screen, loaded and late.

use bmc_forge_ui::framed_screen::FramedScreen;
use bmc_forge_ui::spacing::{BLOCK_GAP, GAP_SMALL, SCREEN_MARGIN};
use bmc_forge_ui::{Theme, TypeRole};
use bmc_gallery::prelude::*;

scene_meta! { title: "Forge UI / Framed Screen" }

/// A mostly black widget, whose own edge vanishes on the surface without the frame.
const SCREENSHOT: Bitmap = include_bitmap!("app-store/screenshots/widget-formula-1/race.png");

/// Half the Deck's screen, as the store's widget page shows it.
const SCREEN: (f32, f32) = (640.0, 240.0);

fn captioned(theme: &Theme, caption: &str, frame: Node) -> Node {
    col(
        props!(gap: GAP_SMALL, cross_align: CrossAlign::Start),
        [
            text(
                caption,
                TypeRole::CAPTION_SMALL.style(theme.scheme.on_surface_variant),
            ),
            frame,
        ],
    )
}

#[scene(default)]
fn framed_screen(ctx: &mut SceneCtx, ui: &mut Ui) {
    let theme = Theme::default();
    ctx.node_stage(ui, Full, move || {
        let screenshot = ensure_bitmap_registered(&SCREENSHOT);
        let frame = |bitmap| {
            FramedScreen {
                bitmap,
                width: SCREEN.0,
                height: SCREEN.1,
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
                captioned(&theme, "screenshot", frame(screenshot)),
                captioned(&theme, "late", frame(None)),
            ],
        )
    });
}
