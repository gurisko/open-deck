//! What a button turns into while its action runs, such as the store's Install while the widget installs:
//! a tonal body of the button's height, with a ring at its middle.
//!
//! The ring fills clockwise from the top with the share done; with no share to show,
//! a quarter of it turns, at the [`Spin`](crate::motion::Spin) the caller samples.

use std::f32::consts::TAU;

use bmc_ui::{ArcCap, ArcSegments, Draw, Node, props, touchable};

use crate::Theme;
use crate::paint::rounded_rect;
use crate::pill_button::HEIGHT;
use crate::shape::{Radii, pill};

/// The ring's radius, to the middle of its stroke, and the stroke's width.
const RING_RADIUS: f32 = 13.0;
const RING_WIDTH: f32 = 4.0;
/// How much of the ring turns while no share is known.
const TURNING_SHARE: f32 = 0.25;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ProgressRing<'a> {
    /// The button's width it stands in for, at least as wide as it is tall:
    /// a round button for a button whose width only the host knows.
    pub width: f32,
    /// The share done, clamped to 0 to 1; `None` when there is none to show.
    pub share: Option<f32>,
    /// How far round the turning ring is, from the caller's `Spin`, while `share` is `None`.
    pub turn: f32,
    /// Its touch area: a tap shows the action is under way, and does nothing else.
    pub key: &'a str,
}

impl ProgressRing<'_> {
    #[must_use]
    pub fn view(&self, theme: &Theme) -> Node {
        let width = self.width.max(HEIGHT);
        let centre = (width / 2.0, HEIGHT / 2.0);
        let mut draws = rounded_rect(
            0.0,
            0.0,
            width,
            HEIGHT,
            Radii::new(pill(HEIGHT)),
            theme.scheme.surface_container_highest,
        );
        draws.push(Draw::arc(
            centre.0,
            centre.1,
            RING_RADIUS,
            0.0,
            TAU,
            RING_WIDTH,
            theme.scheme.surface_container,
            ArcSegments::Continuous,
            ArcCap::Butt,
        ));
        let (start, sweep) = match self.share {
            Some(share) => (0.0, TAU * share.clamp(0.0, 1.0)),
            None => (TAU * self.turn, TAU * TURNING_SHARE),
        };
        if sweep > 0.0 {
            draws.push(Draw::arc(
                centre.0,
                centre.1,
                RING_RADIUS,
                start,
                start + sweep,
                RING_WIDTH,
                theme.accent.primary_container,
                ArcSegments::Continuous,
                ArcCap::Round,
            ));
        }
        touchable(self.key, props!(width: width, height: HEIGHT), draws)
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::TAU;

    use bmc_ui::{ArcFill, Draw, interaction_keys};

    use super::{ProgressRing, TURNING_SHARE};
    use crate::Theme;
    use crate::pill_button::HEIGHT;
    use crate::test_support::canvases;

    fn ring(share: Option<f32>, turn: f32) -> ProgressRing<'static> {
        ProgressRing {
            width: 200.0,
            share,
            turn,
            key: "install",
        }
    }

    /// The accent arc's start and end angles.
    fn arc(ring: ProgressRing<'_>) -> Option<(f32, f32)> {
        let accent = ArcFill::Solid(Theme::default().accent.primary_container);
        canvases(&ring.view(&Theme::default()))
            .into_iter()
            .flat_map(|(_, draws)| draws)
            .find_map(|draw| {
                if let Draw::Arc {
                    start_angle,
                    end_angle,
                    fill,
                    ..
                } = draw
                    && fill == accent
                {
                    Some((start_angle, end_angle))
                } else {
                    None
                }
            })
    }

    #[test]
    fn the_ring_fills_the_share_done_from_the_top() {
        let (start, end) = arc(ring(Some(0.4), 0.0)).expect("BUG: a share shows an arc");
        assert!(start.abs() < 1e-5 && (end - 0.4 * TAU).abs() < 1e-5);
    }

    #[test]
    fn nothing_done_shows_the_bare_track() {
        assert_eq!(arc(ring(Some(0.0), 0.0)), None);
    }

    #[test]
    fn more_than_all_done_fills_the_ring_once() {
        let (_, end) = arc(ring(Some(3.0), 0.0)).expect("BUG: a share shows an arc");
        assert!((end - TAU).abs() < 1e-5);
    }

    #[test]
    fn with_no_share_a_quarter_turns_with_the_spin() {
        let (start, end) = arc(ring(None, 0.5)).expect("BUG: a turning ring shows an arc");
        assert!((start - 0.5 * TAU).abs() < 1e-5);
        assert!((end - start - TURNING_SHARE * TAU).abs() < 1e-5);
    }

    #[test]
    fn a_ring_for_a_button_of_unknown_width_is_round() {
        let narrow = ProgressRing {
            width: 0.0,
            ..ring(None, 0.0)
        };
        let (props, _) = canvases(&narrow.view(&Theme::default()))
            .into_iter()
            .next()
            .expect("BUG: a ring is one canvas");
        assert!((props.width - HEIGHT).abs() < f32::EPSILON);
    }

    #[test]
    fn the_ring_answers_to_its_key() {
        assert_eq!(
            interaction_keys(&ring(None, 0.0).view(&Theme::default())),
            ["install"]
        );
    }
}
