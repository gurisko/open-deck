//! A picture the caller fetched and had decoded, such as a widget's screenshot,
//! drawn with rounded corners, and a placeholder of the same shape until it arrives.
//!
//! The device decodes it: a widget hands the fetched bytes to the SDK's `Picture::decode`
//! (PNG, JPEG, WebP and the other formats the host's `image` build reads)
//! and passes the bitmap id it gets back.

use bmc_ui::{BitmapId, Color, Draw, Node, canvas, props};

use crate::Theme;
use crate::motion::RippleSample;
use crate::paint::{clipped_ripple, corner_masks, rounded_outline, rounded_rect};
use crate::shape::Radii;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RemoteImage {
    /// The decoded picture, `None` while it is fetched or decoded, or when that failed.
    pub bitmap: Option<BitmapId>,
    pub width: f32,
    pub height: f32,
    pub radius: f32,
    /// The press under the finger, when the picture opens something.
    pub ripple: Option<RippleSample>,
}

impl RemoteImage {
    /// The picture on the screen's surface.
    #[must_use]
    pub fn view(&self, theme: &Theme) -> Node {
        self.view_on(theme, theme.scheme.surface)
    }

    /// The picture on `backdrop`, which its corners are masked in.
    #[must_use]
    pub fn view_on(&self, theme: &Theme, backdrop: Color) -> Node {
        let radii = Radii::new(self.radius);
        let mut draws = match self.bitmap {
            Some(bitmap) => {
                let mut draws = vec![Draw::bitmap_id(
                    0.0,
                    0.0,
                    self.width,
                    self.height,
                    Some(bitmap),
                )];
                draws.extend(corner_masks(
                    (0.0, 0.0),
                    self.width,
                    self.height,
                    radii,
                    backdrop,
                ));
                draws
            }
            // Static, as a list row's skeleton: nothing moves while the picture is late.
            None => rounded_rect(
                0.0,
                0.0,
                self.width,
                self.height,
                radii,
                theme.scheme.surface_container_highest,
            ),
        };
        if let Some(sample) = self.ripple {
            let outline = rounded_outline((0.0, 0.0), self.width, self.height, radii);
            draws.push(clipped_ripple(sample, theme, &outline));
        }
        canvas(props!(width: self.width, height: self.height), draws)
    }
}

#[cfg(test)]
mod tests {
    use bmc_ui::{BitmapId, Draw};

    use super::RemoteImage;
    use crate::Theme;
    use crate::motion::RippleSample;
    use crate::shape::RADIUS_LARGE;
    use crate::test_support::{canvases, mask_count, ripples_in};

    fn image(bitmap: Option<BitmapId>) -> RemoteImage {
        RemoteImage {
            bitmap,
            width: 320.0,
            height: 120.0,
            radius: RADIUS_LARGE,
            ripple: None,
        }
    }

    fn bitmaps(image: RemoteImage) -> Vec<Option<BitmapId>> {
        canvases(&image.view(&Theme::default()))
            .into_iter()
            .flat_map(|(_, draws)| draws)
            .filter_map(|draw| {
                if let Draw::Bitmap { bitmap_id, .. } = draw {
                    Some(bitmap_id)
                } else {
                    None
                }
            })
            .collect()
    }

    #[test]
    fn a_decoded_picture_draws_its_bitmap() {
        let bitmap = BitmapId::from_wire(7);
        assert_eq!(bitmaps(image(bitmap)), [bitmap]);
    }

    #[test]
    fn a_decoded_picture_has_its_corners_rounded() {
        let node = image(BitmapId::from_wire(7)).view(&Theme::default());
        assert_eq!(mask_count(&node), 4);
    }

    #[test]
    fn a_late_picture_draws_no_bitmap() {
        assert!(bitmaps(image(None)).is_empty());
    }

    #[test]
    fn a_late_picture_holds_the_pictures_place() {
        let (props, _) = canvases(&image(None).view(&Theme::default()))
            .into_iter()
            .next()
            .expect("BUG: an image is one canvas");
        assert_eq!((props.width, props.height), (320.0, 120.0));
    }

    #[test]
    fn a_pressed_picture_ripples_within_its_corners() {
        let pressed = RemoteImage {
            ripple: Some(RippleSample {
                x: 5.0,
                y: 5.0,
                radius: 400.0,
                opacity: 1.0,
            }),
            ..image(BitmapId::from_wire(7))
        };
        let ripples = ripples_in(&pressed.view(&Theme::default()));
        let (_, outline) = ripples.first().expect("BUG: a pressed picture ripples");
        assert!(
            outline.iter().all(|&(x, y)| x + y >= RADIUS_LARGE * 0.29),
            "the ripple keeps out of the rounded top-left corner"
        );
    }
}
