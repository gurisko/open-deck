//! A screenshot drawn as the Deck's screen: inside a slim bezel, so it reads as how a widget looks on the device.

use bmc_ui::{BitmapId, Node, col, props};

use crate::Theme;
use crate::remote_image::RemoteImage;
use crate::shape::RADIUS_LARGE;

/// The bezel's width round the screen.
pub const BEZEL: f32 = 6.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FramedScreen {
    /// The decoded screenshot, `None` while it is fetched or decoded, or when that failed.
    pub bitmap: Option<BitmapId>,
    /// The screen's size inside the bezel.
    pub width: f32,
    pub height: f32,
}

impl FramedScreen {
    /// The frame's whole size, the bezel included.
    #[must_use]
    pub fn size(width: f32, height: f32) -> (f32, f32) {
        (width + 2.0 * BEZEL, height + 2.0 * BEZEL)
    }

    /// The size the screenshot draws at, and so the size to decode it to.
    #[must_use]
    pub fn picture_size(width: f32, height: f32) -> (f32, f32) {
        Self::screen(None, width, height).picture_size()
    }

    #[must_use]
    pub fn view(&self, theme: &Theme) -> Node {
        let bezel = theme.scheme.surface_container;
        let (width, height) = Self::size(self.width, self.height);
        col(
            props!(
                width: width,
                height: height,
                padding: BEZEL,
                background: bezel,
                border_radius: RADIUS_LARGE,
            ),
            [Self::screen(self.bitmap, self.width, self.height).view_on(theme, bezel)],
        )
    }

    fn screen(bitmap: Option<BitmapId>, width: f32, height: f32) -> RemoteImage {
        RemoteImage {
            bitmap,
            width,
            height,
            radius: RADIUS_LARGE - BEZEL,
            ripple: None,
            outlined: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use bmc_ui::{BitmapId, Draw, Node};

    use super::FramedScreen;
    use crate::Theme;
    use crate::test_support::canvases;

    fn screen(bitmap: Option<BitmapId>) -> FramedScreen {
        FramedScreen {
            bitmap,
            width: 640.0,
            height: 240.0,
        }
    }

    fn bitmap_sizes(node: &Node) -> Vec<(f32, f32)> {
        canvases(node)
            .into_iter()
            .flat_map(|(_, draws)| draws)
            .filter_map(|draw| {
                if let Draw::Bitmap { w, h, .. } = draw {
                    Some((w, h))
                } else {
                    None
                }
            })
            .collect()
    }

    #[test]
    fn the_bezel_stands_round_the_screen() {
        let theme = Theme::default();
        let Node::Column(props, _) = screen(None).view(&theme) else {
            panic!("a frame is a column the host lays out");
        };
        assert_eq!(
            (props.width, props.height),
            FramedScreen::size(640.0, 240.0)
        );
    }

    #[test]
    fn the_frame_is_wider_than_its_screen() {
        let (width, height) = FramedScreen::size(640.0, 240.0);
        assert!(width > 640.0 && height > 240.0);
    }

    #[test]
    fn the_screenshot_decodes_at_the_size_it_draws() {
        let node = screen(BitmapId::from_wire(4)).view(&Theme::default());
        assert_eq!(
            bitmap_sizes(&node),
            [FramedScreen::picture_size(640.0, 240.0)]
        );
    }

    #[test]
    fn a_late_screenshot_holds_the_screens_place() {
        let node = screen(None).view(&Theme::default());
        assert!(bitmap_sizes(&node).is_empty());
        assert!(
            canvases(&node)
                .iter()
                .any(|(props, _)| (props.width, props.height) == (640.0, 240.0)),
            "the placeholder fills the screen"
        );
    }
}
