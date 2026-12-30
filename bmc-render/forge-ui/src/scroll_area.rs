//! An upright area whose content is taller than it, scrolled by a finger:
//! a stack of shelves, or the store's lists of updates and installed widgets.
//!
//! A widget cannot measure its layout, so the caller adds up its content's height
//! from the components' fixed heights. One touch area lies over the content:
//! the caller reads the finger off it into a [`Pan`](crate::motion::Pan),
//! moves a [`Scroll`](crate::motion::Scroll) up to [`ScrollArea::max_offset`],
//! and places a tap in the content with [`ScrollArea::content_point`].
//!
//! The host clips nothing but a canvas, so content scrolled past the area's top
//! shows over whatever lies above it: lay that after the area, on an opaque background,
//! or put the area at the viewport's top.

use bmc_ui::{Node, canvas, col, props};

use crate::Theme;
use crate::layout::hit_area;
use crate::paint::rounded_rect;
use crate::shape::{Radii, pill};

/// The scroll indicator's width, and its gap from the area's trailing edge.
const INDICATOR_WIDTH: f32 = 4.0;
const INDICATOR_INSET: f32 = 4.0;
/// The shortest the indicator gets, so a long list's still shows.
const INDICATOR_MIN: f32 = 32.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollArea<'a> {
    pub width: f32,
    pub height: f32,
    pub content_height: f32,
    /// How far the content is scrolled, sampled from the caller's `Scroll`.
    pub offset: f32,
    /// Whether the indicator shows how far down the area is: while it is held or settling.
    pub indicator: bool,
    /// The touch area over the content.
    pub key: &'a str,
}

impl ScrollArea<'_> {
    /// How far the content scrolls: until its end meets the area's.
    #[must_use]
    pub fn max_offset(&self) -> f32 {
        (self.content_height - self.height).max(0.0)
    }

    /// A point of the area's touch area in the content's own coordinates.
    #[must_use]
    pub fn content_point(&self, (x, y): (f32, f32)) -> (f32, f32) {
        (x, y + self.offset)
    }

    /// Whether any of the content from `top`, `height` tall, shows,
    /// so the caller can leave out what is out of view.
    #[must_use]
    pub fn shows(&self, top: f32, height: f32) -> bool {
        top + height > self.offset && top < self.offset + self.height
    }

    /// The area showing `content`, the whole of it laid out from its top.
    #[must_use]
    pub fn view(&self, theme: &Theme, content: Node) -> Node {
        let mut children = vec![col(
            props!(
                inset_top: -self.offset,
                inset_left: 0.0,
                width: self.width,
                height: self.content_height,
            ),
            [content],
        )];
        if self.indicator && self.max_offset() > 0.0 {
            children.push(self.indicator(theme));
        }
        children.push(hit_area(self.key));
        col(props!(width: self.width, height: self.height), children)
    }

    fn indicator(&self, theme: &Theme) -> Node {
        let length = (self.height * self.height / self.content_height)
            .max(INDICATOR_MIN)
            .min(self.height);
        let top = (self.height - length) * (self.offset / self.max_offset()).clamp(0.0, 1.0);
        canvas(
            props!(
                inset_top: top,
                inset_right: INDICATOR_INSET,
                width: INDICATOR_WIDTH,
                height: length,
            ),
            rounded_rect(
                0.0,
                0.0,
                INDICATOR_WIDTH,
                length,
                Radii::new(pill(INDICATOR_WIDTH)),
                theme.scheme.outline_variant,
            ),
        )
    }
}

#[cfg(test)]
mod tests {
    use bmc_ui::{Node, interaction_keys};

    use super::ScrollArea;
    use crate::Theme;
    use crate::test_support::canvases;

    fn area(content_height: f32, offset: f32) -> ScrollArea<'static> {
        ScrollArea {
            width: 1_280.0,
            height: 432.0,
            content_height,
            offset,
            indicator: true,
            key: "discover",
        }
    }

    #[test]
    fn content_scrolls_until_its_end_meets_the_areas() {
        assert!((area(1_000.0, 0.0).max_offset() - 568.0).abs() < f32::EPSILON);
    }

    #[test]
    fn content_shorter_than_the_area_does_not_scroll() {
        assert!(area(300.0, 0.0).max_offset().abs() < f32::EPSILON);
    }

    #[test]
    fn a_tap_lands_in_the_content_as_far_down_as_it_is_scrolled() {
        assert_eq!(
            area(1_000.0, 200.0).content_point((40.0, 10.0)),
            (40.0, 210.0)
        );
    }

    #[test]
    fn content_above_the_scrolled_top_is_out_of_view() {
        assert!(!area(1_000.0, 200.0).shows(0.0, 150.0));
    }

    #[test]
    fn content_reaching_into_view_shows() {
        assert!(area(1_000.0, 200.0).shows(150.0, 100.0));
    }

    #[test]
    fn content_below_the_area_is_out_of_view() {
        assert!(!area(1_000.0, 200.0).shows(700.0, 100.0));
    }

    #[test]
    fn the_content_moves_up_by_the_offset() {
        let node = area(1_000.0, 200.0).view(&Theme::default(), Node::Spacer { flex: 0.0 });
        let Node::Column(_, children) = node else {
            panic!("an area is a column");
        };
        let Some(Node::Column(content, _)) = children.first() else {
            panic!("the content comes first");
        };
        assert!((content.inset_top + 200.0).abs() < f32::EPSILON);
    }

    #[test]
    fn the_indicator_reaches_the_bottom_at_the_end() {
        let at_end = area(1_000.0, 568.0);
        let node = at_end.view(&Theme::default(), Node::Spacer { flex: 0.0 });
        let (props, _) = canvases(&node)
            .into_iter()
            .next()
            .expect("BUG: the indicator shows");
        assert!((props.inset_top + props.height - 432.0).abs() < 0.01);
    }

    #[test]
    fn the_area_answers_to_its_one_key() {
        let node = area(1_000.0, 0.0).view(&Theme::default(), Node::Spacer { flex: 0.0 });
        assert_eq!(interaction_keys(&node), ["discover"]);
    }
}
