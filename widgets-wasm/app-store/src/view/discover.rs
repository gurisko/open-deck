//! Discover: the Featured shelf, then a shelf per category, scrolled up and down.

use core::ops::Range;

use bmc_forge_ui::shelf::{Shelf, ShelfCard, ShelfGeometry};
use bmc_forge_ui::spacing::{BLOCK_GAP, GAP_SMALL, SCREEN_MARGIN};
use bmc_forge_ui::{ScrollArea, Theme, TypeRole};
use bmc_wasm_sdk::format::push_int;
use bmc_wasm_sdk::store::InstallableWidget;
use bmc_wasm_sdk::{Intl, Node, col, format_message, props, row};

use super::{CARD, CONTENT_HEIGHT, CardSize, SCROLL_KEY, Store, WIDTH, line, words};
use crate::catalogue::{self, ShelfKind, ShelfSpec};

/// The line over the shelves that says they are a kept copy.
const STALE_LINE: f32 = 40.0;

/// Where each of `count` shelves starts in the scrolled content.
#[must_use]
pub fn shelf_tops(count: usize, stale: bool) -> Vec<f32> {
    let first = if stale { STALE_LINE } else { 0.0 } + GAP_SMALL;
    (0..count)
        .map(|at| {
            #[expect(
                clippy::cast_precision_loss,
                reason = "a catalogue has far fewer than 2^24 shelves"
            )]
            let at = at as f32;
            first + at * shelf_pitch()
        })
        .collect()
}

/// How tall `count` shelves stand.
#[must_use]
pub fn discover_content_height(count: usize, stale: bool) -> f32 {
    shelf_tops(count + 1, stale)
        .last()
        .copied()
        .unwrap_or_default()
}

/// The Discover shelf of `count` under a point of the scrolled content,
/// and the point from the top of that shelf's cards.
#[must_use]
pub fn shelf_under((x, y): (f32, f32), count: usize, stale: bool) -> Option<(usize, (f32, f32))> {
    let card_height = ShelfCard::height(CARD.image_height);
    let header = Shelf::height(card_height) - card_height;
    shelf_tops(count, stale)
        .into_iter()
        .enumerate()
        .find(|&(_, top)| y >= top && y < top + Shelf::height(card_height))
        .map(|(at, top)| (at, (x, y - top - header)))
}

/// The shelves of `count` that show at least in part with the content scrolled by `scroll`.
#[must_use]
pub fn visible_shelves(count: usize, stale: bool, scroll: f32) -> Range<usize> {
    let height = Shelf::height(ShelfCard::height(CARD.image_height));
    let tops = shelf_tops(count, stale);
    span(0..count, |at| {
        tops[*at] + height > scroll && tops[*at] < scroll + CONTENT_HEIGHT
    })
}

/// The run of `all` that `shown` holds for, which is one run when items stand in a row.
pub(super) fn span(all: Range<usize>, shown: impl Fn(&usize) -> bool) -> Range<usize> {
    let end = all.end;
    let mut showing = all.skip_while(|at| !shown(at));
    let Some(first) = showing.next() else {
        return end..end;
    };
    let last = showing.take_while(&shown).last().unwrap_or(first);
    first..last + 1
}

fn shelf_pitch() -> f32 {
    Shelf::height(ShelfCard::height(CARD.image_height)) + BLOCK_GAP
}

/// The geometry of a shelf of `count` cards of `card`'s size.
#[must_use]
pub fn geometry(card: CardSize, count: usize) -> ShelfGeometry {
    ShelfGeometry {
        width: WIDTH,
        card_width: card.width,
        count,
    }
}

impl Store<'_> {
    pub(super) fn discover(&self, widgets: &[InstallableWidget], stale: bool) -> Node {
        let shelves = catalogue::discover(widgets);
        let area = ScrollArea {
            width: WIDTH,
            height: CONTENT_HEIGHT,
            content_height: discover_content_height(shelves.len(), stale),
            offset: self.scroll,
            indicator: self.scrolling,
            key: SCROLL_KEY,
        };
        let mut blocks = Vec::new();
        if stale {
            blocks.push(stale_line(self.intl, self.theme));
        }
        for ((at, shelf), top) in shelves
            .iter()
            .enumerate()
            .zip(shelf_tops(shelves.len(), stale))
        {
            if area.shows(top, shelf_pitch()) {
                let offset = self.shelves.get(at).copied().unwrap_or_default();
                // Under the area's own touch area, which takes every touch.
                let mut key = String::from("shelf-");
                push_int(&mut key, i64::try_from(at).unwrap_or(i64::MAX));
                blocks.push(col(
                    props!(inset_top: top, inset_left: 0.0),
                    [self.shelf(widgets, shelf, CARD, offset, &key)],
                ));
            }
        }
        area.view(
            self.theme,
            col(props!(width: WIDTH, height: area.content_height), blocks),
        )
    }

    /// `spec`'s shelf at `offset`, its cards of `card`'s size; `key` names its touch area.
    fn shelf(
        &self,
        widgets: &[InstallableWidget],
        spec: &ShelfSpec,
        card: CardSize,
        offset: f32,
        key: &str,
    ) -> Node {
        let intl = self.intl;
        let title = match &spec.kind {
            ShelfKind::Featured => format_message!(
                intl,
                default_message: "Featured",
                description: "App Store, the title of the first shelf on Discover: the widgets the store's curators pick",
            ),
            ShelfKind::Category(slug) => words::category_title(intl, slug),
        };
        self.titled_shelf(widgets, spec, &title, card, offset, key)
    }

    /// `spec`'s shelf under `title`, otherwise as [`Self::shelf`].
    pub(super) fn titled_shelf(
        &self,
        widgets: &[InstallableWidget],
        spec: &ShelfSpec,
        title: &str,
        card: CardSize,
        offset: f32,
        key: &str,
    ) -> Node {
        let intl = self.intl;
        let geometry = geometry(card, spec.widgets.len());
        let offset = offset.clamp(0.0, geometry.max_offset());
        let page_label = (geometry.page_count() > 1).then(|| {
            format_message!(
                intl,
                default_message: "{page} / {pages}",
                description: "App Store, at the end of a shelf's title: which page of its cards shows, such as 1 / 3",
                values: { page: geometry.page(offset) + 1, pages: geometry.page_count() },
            )
        });
        Shelf {
            title,
            page_label: page_label.as_deref(),
            geometry,
            card_height: ShelfCard::height(card.image_height),
            offset,
            key,
        }
        .view(self.theme, |index| {
            let widget = &widgets[spec.widgets[index]];
            let (supporting, lit) = words::card_line(intl, widget);
            ShelfCard {
                image: widget
                    .screenshots
                    .first()
                    .and_then(|shot| (self.image)(&shot.card)),
                width: card.width,
                image_height: card.image_height,
                title: &widget.name,
                supporting: &supporting,
                lit,
                ripple: None,
            }
            .view(self.theme)
        })
    }
}

fn stale_line(intl: &Intl, theme: &Theme) -> Node {
    let words = format_message!(
        intl,
        default_message: "The store can't be reached. These are the widgets it had last time.",
        description: "App Store, one line over the Discover shelves when the catalogue could not be fetched and the copy kept from the last time shows instead",
    );
    row(
        props!(inset_top: 0.0, inset_left: SCREEN_MARGIN, height: STALE_LINE, width: WIDTH - 2.0 * SCREEN_MARGIN),
        [line(
            TypeRole::BODY_SMALL.style(theme.scheme.on_surface_variant),
            &words,
        )],
    )
}
