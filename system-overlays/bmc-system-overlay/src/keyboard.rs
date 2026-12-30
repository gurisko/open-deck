//! What the on-screen keyboard needs from an overlay's renderer and touches.

use std::fmt;

use bmc_forge_ui::keyboard::{KeyboardIcons, MeasureText};
use bmc_render::interaction::Stroke;
use bmc_render::renderer::Renderer;
use bmc_render::ui::{TextSpan, TextStyle};

use crate::register_icon;

/// Measures the keyboard's text as `renderer` shapes it.
pub struct RendererWidths<'a>(pub &'a mut dyn Renderer);

impl fmt::Debug for RendererWidths<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RendererWidths").finish_non_exhaustive()
    }
}

impl MeasureText for RendererWidths<'_> {
    fn width(&mut self, style: &TextStyle, text: &str) -> f32 {
        self.0
            .measure_paragraph(style, &[TextSpan::new(text)], None)
            .0
    }
}

/// The keyboard's icons, registered with `renderer`.
pub fn register_keyboard_icons(renderer: &mut dyn Renderer) -> KeyboardIcons {
    KeyboardIcons::register(|icon| {
        register_icon(icon.name, || {
            renderer.register_svg(icon.name, icon.source.data())
        })
    })
}

/// The frame's strokes, as the keyboard takes them.
#[must_use]
pub fn keyboard_strokes(strokes: &[Stroke]) -> Vec<bmc_forge_ui::keyboard::Stroke> {
    strokes
        .iter()
        .map(|stroke| bmc_forge_ui::keyboard::Stroke {
            key: stroke.key.clone(),
            bounds: bmc_forge_ui::keyboard::Rect {
                x: stroke.bounds.x,
                y: stroke.bounds.y,
                w: stroke.bounds.w,
                h: stroke.bounds.h,
            },
            began: stroke.began,
            path: stroke.path.clone(),
            end: match stroke.end {
                bmc_render::interaction::StrokeEnd::Held => bmc_forge_ui::keyboard::StrokeEnd::Held,
                bmc_render::interaction::StrokeEnd::LiftedOn => {
                    bmc_forge_ui::keyboard::StrokeEnd::LiftedOn
                }
                bmc_render::interaction::StrokeEnd::LiftedOff => {
                    bmc_forge_ui::keyboard::StrokeEnd::LiftedOff
                }
                bmc_render::interaction::StrokeEnd::Cancelled => {
                    bmc_forge_ui::keyboard::StrokeEnd::Cancelled
                }
            },
        })
        .collect()
}
