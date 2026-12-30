//! The progress ring a button turns into: a share done at a few widths, and turning with none to show.

use std::time::Duration;

use bmc_forge_ui::motion::Spin;
use bmc_forge_ui::progress_ring::ProgressRing;
use bmc_forge_ui::spacing::{BLOCK_GAP, GAP_SMALL, SCREEN_MARGIN};
use bmc_forge_ui::{PillButton, Theme, TypeRole};
use bmc_gallery::prelude::*;

scene_meta! { title: "Forge UI / Progress Ring" }

/// The width of the widget page's Install button, which the ring stands in for.
const PAGE_BUTTON: f32 = 360.0;

fn captioned(theme: &Theme, caption: &str, control: Node) -> Node {
    col(
        props!(gap: GAP_SMALL, cross_align: CrossAlign::Start),
        [
            text(
                caption,
                TypeRole::CAPTION_SMALL.style(theme.scheme.on_surface_variant),
            ),
            control,
        ],
    )
}

#[scene(default)]
fn progress_ring(ctx: &mut SceneCtx, ui: &mut Ui) {
    let share = ctx.slider("Done", 0.4, 0.0, 1.0, 0.05).get();
    let turned_ms = ctx
        .slider("Turned for (ms)", 300.0, 0.0, 1_200.0, 10.0)
        .get();
    let theme = Theme::default();
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the slider steps through whole, positive milliseconds"
    )]
    let turn = Spin::new(Duration::ZERO).turn(Duration::from_millis(turned_ms as u64));
    ctx.node_stage(ui, Full, move || {
        let ring = |width, share, key| {
            ProgressRing {
                width,
                share,
                turn,
                key,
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
                captioned(
                    &theme,
                    "the button it replaces",
                    PillButton::new("Update", "update").view(&theme),
                ),
                captioned(
                    &theme,
                    "round, share done",
                    ring(0.0, Some(share), "round share"),
                ),
                captioned(&theme, "round, turning", ring(0.0, None, "round turning")),
                captioned(
                    &theme,
                    "page button, share done",
                    ring(PAGE_BUTTON, Some(share), "page share"),
                ),
                captioned(
                    &theme,
                    "page button, turning",
                    ring(PAGE_BUTTON, None, "page turning"),
                ),
            ],
        )
    });
}
