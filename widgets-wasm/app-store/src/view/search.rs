//! Search: one shelf of results over the keyboard while the user types,
//! the whole screen for them once they are done.

use bmc_forge_ui::keyboard::KeyboardState;
use bmc_forge_ui::shelf::{Shelf, ShelfCard};
use bmc_forge_ui::spacing::{BLOCK_GAP, GAP_SMALL, SCREEN_MARGIN};
use bmc_forge_ui::{TypeRole, shape};
use bmc_wasm_sdk::store::InstallableWidget;
use bmc_wasm_sdk::{CrossAlign, Draw, Intl, Node, col, format_message, props, row, touchable};

use super::{
    CARD, CardSize, HEIGHT, QUERY_KEY, SCROLL_KEY, Screen, Store, TOP_BAR, WIDTH, bar, line,
};
use crate::catalogue::{ShelfKind, ShelfSpec};

/// A card on the results shelf over the keyboard, smaller to leave the keys their room.
pub const SEARCH_CARD: CardSize = CardSize {
    width: 208.0,
    image_height: 72.0,
};

/// The keyboard under the results while the user types: all the screen the shelf leaves.
#[must_use]
pub fn keyboard_height() -> f32 {
    HEIGHT
        - results_top(true)
        - Shelf::height(ShelfCard::height(SEARCH_CARD.image_height))
        - GAP_SMALL
}
const QUERY_WIDTH: f32 = 720.0;
const QUERY_HEIGHT: f32 = 48.0;

/// Where the results shelf stands: over the keyboard while it is up, else under the top bar.
#[must_use]
pub fn results_top(typing: bool) -> f32 {
    if typing {
        GAP_SMALL
    } else {
        TOP_BAR + BLOCK_GAP
    }
}

/// The size of the result cards.
#[must_use]
pub fn results_card(typing: bool) -> CardSize {
    if typing { SEARCH_CARD } else { CARD }
}

impl Store<'_> {
    pub(super) fn search_view(&self) -> Vec<Node> {
        let typing = matches!(self.screen, Screen::Search { typing: true });
        let widgets = self.widgets();
        let found = self.found.to_vec();
        let mut layers = vec![col(
            props!(inset_top: results_top(typing), inset_left: 0.0, width: WIDTH),
            [self.results(widgets, found, typing)],
        )];
        if typing {
            layers.extend(self.keyboard.clone().map(|keyboard| {
                col(
                    props!(inset_top: HEIGHT - keyboard_height(), inset_left: 0.0),
                    [keyboard],
                )
            }));
        } else {
            layers.push(bar(
                self.theme,
                vec![self.back_button(), self.query_field()],
                Vec::new(),
            ));
        }
        layers
    }

    fn results(&self, widgets: &[InstallableWidget], found: Vec<usize>, typing: bool) -> Node {
        let intl = self.intl;
        let scheme = &self.theme.scheme;
        let card = results_card(typing);
        if found.is_empty() {
            let words = if self.query.trim().is_empty() {
                format_message!(
                    intl,
                    default_message: "Type a widget's name, a category or a word it is described with.",
                    description: "App Store search, the line where results show before anything is typed",
                )
            } else {
                format_message!(
                    intl,
                    default_message: "No widget matches “{query}”.",
                    description: "App Store search, the line where results show when none match; query is what the user typed",
                    values: { query: self.query.trim() },
                )
            };
            return row(
                props!(
                    height: Shelf::height(ShelfCard::height(card.image_height)),
                    width: WIDTH,
                    cross_align: CrossAlign::Center,
                ),
                [
                    col(props!(width: SCREEN_MARGIN), []),
                    line(TypeRole::BODY.style(scheme.on_surface_variant), &words),
                ],
            );
        }
        let results = ShelfSpec {
            kind: ShelfKind::Category(String::new()),
            widgets: found,
        };
        let offset = self.shelves.first().copied().unwrap_or_default();
        self.results_shelf(widgets, &results, card, offset)
    }

    fn results_shelf(
        &self,
        widgets: &[InstallableWidget],
        results: &ShelfSpec,
        card: CardSize,
        offset: f32,
    ) -> Node {
        let intl = self.intl;
        let count = results.widgets.len();
        let title = format_message!(
            intl,
            default_message: "{count, plural, one {One widget found} other {{count} widgets found}}",
            description: "App Store search, the title of the shelf of results; count is how many widgets match",
            values: { count: count },
        );
        self.titled_shelf(widgets, results, &title, card, offset, SCROLL_KEY)
    }

    /// The words searched for, which bring the keyboard back.
    fn query_field(&self) -> Node {
        let scheme = &self.theme.scheme;
        let words = self.query.trim();
        col(
            props!(
                width: QUERY_WIDTH,
                height: QUERY_HEIGHT,
                padding: GAP_SMALL,
                border_radius: shape::pill(QUERY_HEIGHT),
                background: scheme.surface_container_highest,
                cross_align: CrossAlign::Start,
                justify_content: bmc_wasm_sdk::Justify::Center,
            ),
            [
                row(
                    props!(gap: GAP_SMALL),
                    [
                        col(props!(width: GAP_SMALL), []),
                        line(TypeRole::BODY.style(scheme.on_surface), words),
                    ],
                ),
                touchable(
                    QUERY_KEY,
                    props!(inset_top: 0.0, inset_left: 0.0, inset_right: 0.0, inset_bottom: 0.0),
                    Vec::<Draw>::new(),
                ),
            ],
        )
    }
}

/// The keyboard's state for a search of `query`, worded for the store.
#[must_use]
pub fn search_keyboard(intl: &Intl, query: &str) -> KeyboardState {
    let title = format_message!(
        intl,
        default_message: "Search widgets",
        description: "App Store search, the title over the field the keyboard types the search into",
    );
    let placeholder = format_message!(
        intl,
        default_message: "Name, category or word…",
        description: "App Store search, the hint in the empty search field: what a search matches",
    );
    let done = format_message!(
        intl,
        default_message: "Done",
        description: "App Store search, the keyboard's button that hides the keyboard so the results get the whole screen",
    );
    let cancel = format_message!(
        intl,
        default_message: "Cancel",
        description: "App Store search, the keyboard's button that leaves the search",
    );
    KeyboardState::for_text(query, &title, &placeholder)
        .with_confirm_label(&done)
        .with_cancel_label(&cancel)
}
