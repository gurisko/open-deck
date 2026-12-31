//! A picture the caller fetched and had decoded, such as a widget's screenshot,
//! drawn with rounded corners, and a placeholder of the same shape until it arrives.
//!
//! The device decodes it: a widget hands the fetched bytes to the SDK's `Picture::decode`
//! (PNG, JPEG, WebP and the other formats the host's `image` build reads)
//! and passes the bitmap id it gets back.

use bmc_ui::{BitmapId, Color, Draw, Node, canvas, props};

use crate::motion::RippleSample;
use crate::paint::{clipped_ripple, corner_masks, rounded_outline, rounded_rect};
use crate::shape::Radii;
use crate::{Scheme, Theme};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RemoteImage {
    /// The decoded picture, `None` while it is fetched or decoded, or when that failed.
    pub bitmap: Option<BitmapId>,
    pub width: f32,
    pub height: f32,
    pub radius: f32,
    /// The press under the finger, when the picture opens something.
    pub ripple: Option<RippleSample>,
    /// A hairline round the picture, inside its size, so the edge of a mostly black screenshot
    /// shows on a dark surface; the picture draws at [`Self::picture_size`] within it.
    pub outlined: bool,
}

pub const HAIRLINE: f32 = 1.0;
/// Enough for a black screenshot's edge to show on the surface without drawing the eye from the picture.
const HAIRLINE_OPACITY: f32 = 0.7;

/// The hairline's colour on `backdrop`, blended opaque.
pub(crate) fn hairline(theme: &Theme, backdrop: Color) -> Color {
    Scheme::faded_over(backdrop, theme.scheme.outline_variant, HAIRLINE_OPACITY)
}

impl RemoteImage {
    /// The size the picture draws at, and so the size to decode it to.
    #[must_use]
    pub fn picture_size(&self) -> (f32, f32) {
        let inset = self.inset();
        (self.width - 2.0 * inset, self.height - 2.0 * inset)
    }

    fn inset(&self) -> f32 {
        if self.outlined { HAIRLINE } else { 0.0 }
    }

    /// The picture on the screen's surface.
    #[must_use]
    pub fn view(&self, theme: &Theme) -> Node {
        self.view_on(theme, theme.scheme.surface)
    }

    /// The picture on `backdrop`, which its corners are masked in.
    #[must_use]
    pub fn view_on(&self, theme: &Theme, backdrop: Color) -> Node {
        let radii = Radii::new(self.radius);
        let inset = self.inset();
        let (width, height) = self.picture_size();
        let inner = Radii::new((self.radius - inset).max(0.0));
        let line = hairline(theme, backdrop);
        let mut draws = Vec::new();
        if self.outlined {
            draws.extend(rounded_rect(0.0, 0.0, self.width, self.height, radii, line));
        }
        match self.bitmap {
            Some(bitmap) => {
                draws.push(Draw::bitmap_id(inset, inset, width, height, Some(bitmap)));
                if self.outlined {
                    draws.extend(corner_masks((inset, inset), width, height, inner, line));
                }
                draws.extend(corner_masks(
                    (0.0, 0.0),
                    self.width,
                    self.height,
                    radii,
                    backdrop,
                ));
            }
            // Static, as a list row's skeleton: nothing moves while the picture is late.
            None => draws.extend(rounded_rect(
                inset,
                inset,
                width,
                height,
                inner,
                theme.scheme.surface_container_highest,
            )),
        }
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

    use super::{HAIRLINE, RemoteImage, hairline};
    use crate::Theme;
    use crate::contrast::wcag_ratio;
    use crate::motion::RippleSample;
    use crate::shape::RADIUS_LARGE;
    use crate::test_support::{canvases, mask_count, mask_count_in, ripples_in};

    fn image(bitmap: Option<BitmapId>) -> RemoteImage {
        RemoteImage {
            bitmap,
            width: 320.0,
            height: 120.0,
            radius: RADIUS_LARGE,
            ripple: None,
            outlined: false,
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

    fn bitmap_rects(image: RemoteImage) -> Vec<(f32, f32, f32, f32)> {
        canvases(&image.view(&Theme::default()))
            .into_iter()
            .flat_map(|(_, draws)| draws)
            .filter_map(|draw| {
                if let Draw::Bitmap { x, y, w, h, .. } = draw {
                    Some((x, y, w, h))
                } else {
                    None
                }
            })
            .collect()
    }

    fn outlined(bitmap: Option<BitmapId>) -> RemoteImage {
        RemoteImage {
            outlined: true,
            ..image(bitmap)
        }
    }

    #[test]
    fn an_outlined_picture_draws_inside_its_hairline() {
        assert_eq!(
            bitmap_rects(outlined(BitmapId::from_wire(7))),
            [(
                HAIRLINE,
                HAIRLINE,
                320.0 - 2.0 * HAIRLINE,
                120.0 - 2.0 * HAIRLINE
            )]
        );
    }

    #[test]
    fn an_outlined_picture_decodes_at_the_size_it_draws() {
        let image = outlined(BitmapId::from_wire(7));
        let (_, _, w, h) = bitmap_rects(image)[0];
        assert_eq!(image.picture_size(), (w, h));
    }

    #[test]
    fn a_plain_picture_decodes_at_its_whole_size() {
        assert_eq!(image(None).picture_size(), (320.0, 120.0));
    }

    #[test]
    fn an_outlined_picture_keeps_its_hairline_round_the_corners() {
        let theme = Theme::default();
        let node = outlined(BitmapId::from_wire(7)).view(&theme);
        assert_eq!(
            mask_count_in(&node, hairline(&theme, theme.scheme.surface)),
            4
        );
    }

    #[test]
    fn the_hairline_shows_on_the_surface_and_on_a_tile() {
        let theme = Theme::default();
        for backdrop in [theme.scheme.surface, theme.scheme.surface_container_low] {
            let ratio = wcag_ratio(hairline(&theme, backdrop), backdrop);
            assert!(ratio >= 1.5, "a hairline at {ratio:.2}:1 does not show");
        }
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
