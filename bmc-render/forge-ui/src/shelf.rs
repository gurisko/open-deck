//! A shelf: a titled row of cards a finger swipes sideways, settling on whole cards,
//! with the next card cut off at the edge to show there is more, and which page is in view.
//!
//! The shelf runs the whole width of its viewport, which cuts its cards off at both edges;
//! the cards rest a screen margin in from the leading one.
//! One touch area lies over the cards: the caller reads the finger off it into a
//! [`Pan`](crate::motion::Pan), moves a [`Scroll`](crate::motion::Scroll) stopping
//! [`Every`](crate::motion::Stops::Every) [`ShelfGeometry::pitch`], and places a tap with
//! [`ShelfGeometry::card_hit`].

use std::ops::Range;

use bmc_ui::{BitmapId, CrossAlign, Node, Span, TouchHit, canvas, col, props, row};

use crate::layout::{hit_area, line, over_the_whole};
use crate::motion::RippleSample;
use crate::paint::{clipped_ripple, rounded_outline};
use crate::remote_image::RemoteImage;
use crate::shape::{RADIUS_LARGE, Radii};
use crate::spacing::{BLOCK_GAP, GAP_SMALL, SCREEN_MARGIN};
use crate::{Theme, TypeRole};

/// The title line over the cards.
pub const HEADER_HEIGHT: f32 = 32.0;
/// Between the title line and the cards.
const HEADER_GAP: f32 = GAP_SMALL;
/// Between two cards.
const CARD_GAP: f32 = BLOCK_GAP;
/// A card's title line and supporting line under its picture.
const CARD_TITLE_HEIGHT: f32 = 32.0;
const CARD_SUPPORTING_HEIGHT: f32 = 26.0;
/// Between a card's picture and its title.
const CARD_TEXT_GAP: f32 = GAP_SMALL;
/// Round the picture and under the text, inside the card's tile.
const CARD_PADDING: f32 = GAP_SMALL;

/// Where a shelf's cards stand: everything the swipe, the page count and a tap's card follow from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShelfGeometry {
    /// The viewport's width, which the shelf runs across.
    pub width: f32,
    pub card_width: f32,
    pub count: usize,
}

impl ShelfGeometry {
    /// From one card's start to the next's: the step the shelf stops on.
    #[must_use]
    pub fn pitch(&self) -> f32 {
        self.card_width + CARD_GAP
    }

    /// How many cards show whole at once, at least one.
    #[must_use]
    pub fn per_page(&self) -> usize {
        let room = self.width - 2.0 * SCREEN_MARGIN + CARD_GAP;
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a whole, non-negative count of cards that fit a screen"
        )]
        let fits = (room / self.pitch()).floor().max(1.0) as usize;
        fits
    }

    /// How many pages the cards fill, at least one.
    #[must_use]
    pub fn page_count(&self) -> usize {
        self.count.div_ceil(self.per_page()).max(1)
    }

    /// How far the shelf scrolls: until its last card ends a screen margin from the trailing edge.
    #[must_use]
    pub fn max_offset(&self) -> f32 {
        let cards = count_f32(self.count) * self.pitch() - CARD_GAP;
        (cards - (self.width - 2.0 * SCREEN_MARGIN)).max(0.0)
    }

    /// The page in view at `offset`, from 0: the page of the first whole card,
    /// and the last page once the shelf has reached its end.
    #[must_use]
    pub fn page(&self, offset: f32) -> usize {
        let last = self.page_count() - 1;
        if self.max_offset() > 0.0 && offset >= self.max_offset() - 0.5 {
            return last;
        }
        #[expect(
            clippy::integer_division,
            reason = "a card's page is the whole pages before it"
        )]
        let page = self.first_whole(offset) / self.per_page();
        page.min(last)
    }

    /// Where card `index` starts at `offset`, from the viewport's leading edge.
    #[must_use]
    pub fn card_x(&self, index: usize, offset: f32) -> f32 {
        SCREEN_MARGIN + count_f32(index) * self.pitch() - offset
    }

    /// The cards any part of which shows at `offset`.
    #[must_use]
    pub fn visible(&self, offset: f32) -> Range<usize> {
        let first = (0..self.count)
            .find(|&index| self.card_x(index, offset) + self.card_width > 0.0)
            .unwrap_or(self.count);
        let end = (first..self.count)
            .find(|&index| self.card_x(index, offset) >= self.width)
            .unwrap_or(self.count);
        first..end
    }

    /// The card under a point of the cards' touch area at `offset`, and where on it,
    /// as its press ripple takes it; `None` in a gap or past the last card.
    #[must_use]
    pub fn card_hit(
        &self,
        (x, y): (f32, f32),
        offset: f32,
        card_height: f32,
    ) -> Option<(usize, TouchHit)> {
        self.visible(offset).find_map(|index| {
            let local = x - self.card_x(index, offset);
            (0.0..self.card_width).contains(&local).then_some((
                index,
                TouchHit {
                    x: local,
                    y,
                    width: self.card_width,
                    height: card_height,
                },
            ))
        })
    }

    fn first_whole(&self, offset: f32) -> usize {
        (0..self.count)
            .find(|&index| self.card_x(index, offset) >= SCREEN_MARGIN - 0.5)
            .unwrap_or(self.count.saturating_sub(1))
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "a count of cards, far below f32's whole-number range"
)]
fn count_f32(count: usize) -> f32 {
    count as f32
}

/// A shelf of cards; [`ShelfCard`] draws one as the store shows it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shelf<'a> {
    pub title: &'a str,
    /// Which page is in view, localised by the caller from [`ShelfGeometry::page`]
    /// and [`ShelfGeometry::page_count`], such as "1 / 3"; `None` for a shelf that shows it whole.
    pub page_label: Option<&'a str>,
    pub geometry: ShelfGeometry,
    pub card_height: f32,
    /// How far the shelf is scrolled, sampled from the caller's `Scroll`.
    pub offset: f32,
    /// The touch area over the cards.
    pub key: &'a str,
}

impl Shelf<'_> {
    /// The shelf's whole height: its title line and its cards.
    #[must_use]
    pub fn height(card_height: f32) -> f32 {
        HEADER_HEIGHT + HEADER_GAP + card_height
    }

    /// The shelf, drawing each card in view with `card`.
    #[must_use]
    pub fn view(&self, theme: &Theme, card: impl Fn(usize) -> Node) -> Node {
        let scheme = &theme.scheme;
        let mut header = vec![col(
            props!(flex: 1.0),
            [line(
                TypeRole::TITLE.style(scheme.on_surface),
                vec![Span::plain(self.title)],
            )],
        )];
        if let Some(label) = self.page_label {
            header.push(line(
                TypeRole::BODY_SMALL.style(scheme.on_surface_variant),
                vec![Span::plain(label)],
            ));
        }
        let geometry = self.geometry;
        let mut cards: Vec<Node> = geometry
            .visible(self.offset)
            .map(|index| {
                col(
                    props!(
                        inset_top: 0.0,
                        inset_left: geometry.card_x(index, self.offset),
                        width: geometry.card_width,
                        height: self.card_height,
                    ),
                    [card(index)],
                )
            })
            .collect();
        cards.push(hit_area(self.key));
        col(
            props!(width: geometry.width, height: Self::height(self.card_height), gap: HEADER_GAP),
            [
                row(
                    props!(height: HEADER_HEIGHT, cross_align: CrossAlign::Center),
                    [
                        col(props!(width: SCREEN_MARGIN), []),
                        row(
                            props!(flex: 1.0, cross_align: CrossAlign::Center, gap: BLOCK_GAP),
                            header,
                        ),
                        col(props!(width: SCREEN_MARGIN), []),
                    ],
                ),
                col(
                    props!(width: geometry.width, height: self.card_height),
                    cards,
                ),
            ],
        )
    }
}

/// A card as the store's shelves show a widget: a raised tile holding its picture, outlined,
/// and its name and a line under it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShelfCard<'a> {
    pub image: Option<BitmapId>,
    /// The tile's width, its padding included, as the shelf's card width.
    pub width: f32,
    /// The picture's height inside the tile; [`Self::picture_size`] gives the size it draws at.
    pub image_height: f32,
    pub title: &'a str,
    pub supporting: &'a str,
    /// The supporting line in the light accent, for a state such as "Installed".
    pub lit: bool,
    /// The press on the tile, placed by [`ShelfGeometry::card_hit`].
    pub ripple: Option<RippleSample>,
}

impl ShelfCard<'_> {
    /// The size a card `width` wide with a picture `image_height` tall draws its picture at,
    /// and so the size to decode the picture to.
    #[must_use]
    pub fn picture_size(width: f32, image_height: f32) -> (f32, f32) {
        Self::picture(None, width, image_height).picture_size()
    }

    fn picture(bitmap: Option<BitmapId>, width: f32, image_height: f32) -> RemoteImage {
        RemoteImage {
            bitmap,
            width: width - 2.0 * CARD_PADDING,
            height: image_height,
            radius: RADIUS_LARGE - CARD_PADDING,
            ripple: None,
            outlined: true,
        }
    }

    /// The card's whole height, for [`Shelf::card_height`].
    #[must_use]
    pub fn height(image_height: f32) -> f32 {
        CARD_PADDING
            + image_height
            + CARD_TEXT_GAP
            + CARD_TITLE_HEIGHT
            + CARD_SUPPORTING_HEIGHT
            + CARD_PADDING
    }

    #[must_use]
    pub fn view(&self, theme: &Theme) -> Node {
        let scheme = &theme.scheme;
        let supporting = if self.lit {
            theme.accent.primary
        } else {
            scheme.on_surface_variant
        };
        let tile = scheme.surface_container_low;
        let height = Self::height(self.image_height);
        let text_width = self.width - 2.0 * CARD_PADDING;
        let mut children = vec![
            Self::picture(self.image, self.width, self.image_height).view_on(theme, tile),
            col(
                props!(width: text_width),
                [
                    col(
                        props!(height: CARD_TITLE_HEIGHT),
                        [line(
                            TypeRole::TITLE.style(scheme.on_surface),
                            vec![Span::plain(self.title)],
                        )],
                    ),
                    col(
                        props!(height: CARD_SUPPORTING_HEIGHT),
                        [line(
                            TypeRole::CAPTION.style(supporting),
                            vec![Span::plain(self.supporting)],
                        )],
                    ),
                ],
            ),
        ];
        if let Some(sample) = self.ripple {
            let outline = rounded_outline((0.0, 0.0), self.width, height, Radii::new(RADIUS_LARGE));
            children.push(canvas(
                over_the_whole(),
                [clipped_ripple(sample, theme, &outline)],
            ));
        }
        col(
            props!(
                width: self.width,
                height: height,
                padding: CARD_PADDING,
                gap: CARD_TEXT_GAP,
                background: tile,
                border_radius: RADIUS_LARGE,
            ),
            children,
        )
    }
}

#[cfg(test)]
mod tests {
    use bmc_ui::{BitmapId, Draw, Node, interaction_keys};

    use super::{CARD_GAP, Shelf, ShelfCard, ShelfGeometry};
    use crate::Theme;
    use crate::motion::RippleSample;
    use crate::spacing::SCREEN_MARGIN;
    use crate::test_support::{canvases, paragraphs, ripples_in};

    const CARD: f32 = 320.0;
    const CARD_HEIGHT: f32 = 186.0;

    fn deck(count: usize) -> ShelfGeometry {
        ShelfGeometry {
            width: 1_280.0,
            card_width: CARD,
            count,
        }
    }

    #[test]
    fn three_cards_show_whole_on_the_deck() {
        assert_eq!(deck(10).per_page(), 3);
    }

    #[test]
    fn the_next_card_is_cut_off_at_the_edge() {
        let shelf = deck(10);
        let next = shelf.per_page();
        let x = shelf.card_x(next, 0.0);
        assert!(x < shelf.width && x + CARD > shelf.width);
    }

    #[test]
    fn the_cards_fill_whole_pages_and_a_part() {
        assert_eq!(deck(7).page_count(), 3);
    }

    #[test]
    fn an_empty_shelf_still_counts_one_page() {
        assert_eq!(deck(0).page_count(), 1);
    }

    #[test]
    fn a_shelf_shown_whole_does_not_scroll() {
        assert!(deck(3).max_offset().abs() < f32::EPSILON);
    }

    #[test]
    fn a_shelf_at_its_end_shows_its_last_card_a_margin_from_the_edge() {
        let shelf = deck(7);
        let last = shelf.card_x(6, shelf.max_offset());
        assert!((last + CARD - (shelf.width - SCREEN_MARGIN)).abs() < 0.01);
    }

    #[test]
    fn a_shelf_at_its_start_shows_its_first_page() {
        assert_eq!(deck(7).page(0.0), 0);
    }

    #[test]
    fn a_page_of_cards_on_shows_the_second_page() {
        let shelf = deck(7);
        assert_eq!(shelf.page(3.0 * shelf.pitch()), 1);
    }

    #[test]
    fn a_shelf_at_its_end_shows_its_last_page() {
        let shelf = deck(7);
        assert_eq!(shelf.page(shelf.max_offset()), 2);
    }

    #[test]
    fn only_the_cards_in_view_are_drawn() {
        let shelf = deck(10);
        assert_eq!(shelf.visible(shelf.pitch() * 2.0), 1..6);
    }

    #[test]
    fn a_tap_on_a_card_finds_it_and_where_on_it() {
        let shelf = deck(10);
        let offset = shelf.pitch();
        let (index, hit) = shelf
            .card_hit((SCREEN_MARGIN + 10.0, 20.0), offset, CARD_HEIGHT)
            .expect("BUG: the tap lands on a card");
        assert_eq!((index, hit.x, hit.y), (1, 10.0, 20.0));
    }

    #[test]
    fn a_tap_between_cards_finds_none() {
        let shelf = deck(10);
        let gap = SCREEN_MARGIN + CARD + CARD_GAP / 2.0;
        assert!(shelf.card_hit((gap, 20.0), 0.0, CARD_HEIGHT).is_none());
    }

    fn shelf(page_label: Option<&str>) -> Node {
        Shelf {
            title: "Featured",
            page_label,
            geometry: deck(7),
            card_height: CARD_HEIGHT,
            offset: 0.0,
            key: "featured",
        }
        .view(&Theme::default(), |index| {
            ShelfCard {
                image: None,
                width: CARD,
                image_height: 120.0,
                title: ["Formula 1", "Nameday", "SpaceX launch", "Ticker"][index % 4],
                supporting: "Sport",
                lit: false,
                ripple: None,
            }
            .view(&Theme::default())
        })
    }

    fn card(image: Option<BitmapId>, ripple: Option<RippleSample>) -> ShelfCard<'static> {
        ShelfCard {
            image,
            width: CARD,
            image_height: 120.0,
            title: "Formula 1",
            supporting: "Sport",
            lit: false,
            ripple,
        }
    }

    #[test]
    fn a_card_is_a_raised_tile_of_its_whole_size() {
        let theme = Theme::default();
        let Node::Column(props, _) = card(None, None).view(&theme) else {
            panic!("a card is a column the host lays out");
        };
        assert_eq!(
            (props.background, props.width, props.height),
            (
                theme.scheme.surface_container_low,
                CARD,
                ShelfCard::height(120.0)
            )
        );
    }

    #[test]
    fn a_pressed_card_ripples_over_the_whole_tile() {
        let press = RippleSample {
            x: 20.0,
            y: 20.0,
            radius: 600.0,
            opacity: 1.0,
        };
        let node = card(None, Some(press)).view(&Theme::default());
        let ripples = ripples_in(&node);
        let (_, outline) = ripples.first().expect("BUG: a pressed card ripples");
        let lowest = outline.iter().map(|&(_, y)| y).fold(0.0, f32::max);
        assert!(
            lowest > ShelfCard::height(120.0) - 1.0,
            "the ripple reaches the tile's foot, not just the picture's"
        );
    }

    #[test]
    fn a_card_decodes_its_picture_at_the_size_it_draws() {
        let bitmap = BitmapId::from_wire(3);
        let drawn = canvases(&card(bitmap, None).view(&Theme::default()))
            .into_iter()
            .flat_map(|(_, draws)| draws)
            .find_map(|draw| {
                if let Draw::Bitmap { w, h, .. } = draw {
                    Some((w, h))
                } else {
                    None
                }
            })
            .expect("BUG: a card draws its picture");
        assert_eq!(ShelfCard::picture_size(CARD, 120.0), drawn);
    }

    #[test]
    fn the_cards_answer_to_the_shelfs_one_key() {
        assert_eq!(interaction_keys(&shelf(None)), ["featured"]);
    }

    #[test]
    fn the_shelf_reads_its_page() {
        let lines = paragraphs(&shelf(Some("1 / 3")));
        assert!(lines.iter().any(|(_, spans)| {
            spans
                .iter()
                .filter_map(bmc_ui::Span::text)
                .collect::<String>()
                == "1 / 3"
        }));
    }
}
