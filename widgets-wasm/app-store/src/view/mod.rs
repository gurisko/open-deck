//! The store's screens, off-device as on it: Discover's shelves, the Installed and Updates lists,
//! search over the keyboard and a widget's page, under one top bar.
//!
//! A widget cannot measure its layout, so every screen stands at fixed heights,
//! and the geometry here is what the live widget places a tap by.

mod discover;
mod lists;
mod page;
mod search;
#[cfg(test)]
mod tests;
pub mod words;

use bmc_forge_ui::pill_button::{Emphasis, HEIGHT as BUTTON_HEIGHT};
use bmc_forge_ui::spacing::{BLOCK_GAP, SCREEN_MARGIN};
use bmc_forge_ui::{Availability, IconButton, PillButton, ProgressRing, Theme, TypeRole};
use bmc_wasm_sdk::store::InstallableWidget;
use bmc_wasm_sdk::{
    BitmapId, CrossAlign, Intl, Justify, Node, PropsData, Span, SvgId, TextOverflow, TextStyle,
    canvas, col, format::push_int, format_message, props, row,
};

pub use discover::geometry as shelf_geometry;
pub use discover::{discover_content_height, shelf_tops, shelf_under, visible_shelves};
pub use lists::{ListHit, list_content_height, list_hit, visible_rows};
pub use page::{SHOT_HEIGHT, SHOT_WIDTH};
pub use search::{SEARCH_CARD, keyboard_height, results_card, results_top, search_keyboard};

pub const WIDTH: f32 = 1_280.0;
pub const HEIGHT: f32 = 480.0;
/// The tabs, or a screen's back button, and its actions.
pub const TOP_BAR: f32 = BUTTON_HEIGHT + 2.0 * BLOCK_GAP;
/// What a screen shows under its top bar.
pub const CONTENT_HEIGHT: f32 = HEIGHT - TOP_BAR;
/// A card on Discover's shelves: its 320 × 120 picture is the card render the store publishes,
/// and the tile's padding stands round it.
pub const CARD: CardSize = CardSize {
    width: 336.0,
    image_height: 120.0,
};

pub const DISCOVER_KEY: &str = "tab_discover";
pub const INSTALLED_KEY: &str = "tab_installed";
pub const UPDATES_KEY: &str = "tab_updates";
pub const SEARCH_KEY: &str = "search";
/// ‹, back from a page or a search, and closing the store from Discover where it can close.
pub const BACK_KEY: &str = "back";
pub const RETRY_KEY: &str = "retry";
pub const UPDATE_ALL_KEY: &str = "update_all";
/// The one touch area over a screen's scrolled content.
pub const SCROLL_KEY: &str = "content";
pub const SHOTS_KEY: &str = "screenshots";
pub const ACTION_KEY: &str = "action";
/// The search words while the keyboard is down, which bring it back.
pub const QUERY_KEY: &str = "query";

/// A card's size on a shelf.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CardSize {
    pub width: f32,
    pub image_height: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Discover,
    Installed,
    Updates,
}

/// Which screen shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Screen {
    Tab(Tab),
    /// The keyboard up while the user types, down once they are done.
    Search {
        typing: bool,
    },
    /// A widget's page, by its package.
    Page {
        package: String,
    },
}

/// What the store knows of the catalogue.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Listing<'a> {
    /// No answer yet.
    Loading,
    /// Neither the catalogue nor a copy of one it had.
    Unreachable,
    Catalogue {
        widgets: &'a [InstallableWidget],
        /// The last catalogue the store reached, shown while it cannot reach one.
        stale: bool,
    },
}

/// The icons the screens draw.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Icons {
    pub back: Option<SvgId>,
    pub search: Option<SvgId>,
}

/// The install, update or removal under way, which draws a progress ring for its button.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pending<'a> {
    /// `None` for an update of every widget.
    pub package: Option<&'a str>,
    /// How far round the ring turns, from a `Spin`.
    pub turn: f32,
}

/// Everything a frame of the store draws from.
pub struct Store<'a> {
    pub intl: &'a Intl,
    pub theme: &'a Theme,
    pub listing: Listing<'a>,
    pub screen: &'a Screen,
    pub icons: Icons,
    /// How far the screen's content is scrolled.
    pub scroll: f32,
    /// Whether the scroll indicator shows: while the content is held or settling.
    pub scrolling: bool,
    /// How far each Discover shelf is scrolled, or the search's one shelf.
    pub shelves: &'a [f32],
    /// The page's screenshot in view.
    pub shot: usize,
    /// The decoded picture at a URL, `None` while it loads or when it failed.
    pub image: &'a dyn Fn(&str) -> Option<BitmapId>,
    pub pending: Option<Pending<'a>>,
    /// Whether ‹ on the tabs closes the store: opened over the scenes, not placed in one.
    pub can_close: bool,
    /// A line that says how a request ended.
    pub notice: Option<&'a str>,
    pub query: &'a str,
    /// What the query finds, as indices into the catalogue.
    pub found: &'a [usize],
    /// The catalogue's shelves and lists.
    pub arranged: &'a crate::catalogue::Arranged,
    /// The keyboard's tree, while the search types.
    pub keyboard: Option<Node>,
}

impl Store<'_> {
    #[must_use]
    pub fn view(self) -> Node {
        let notice = self.notice.map(|line| notice(self.theme, line));
        let mut layers = match self.screen {
            Screen::Tab(tab) => self.tab_view(*tab),
            Screen::Search { .. } => self.search_view(),
            Screen::Page { package } => self.page_view(package),
        };
        layers.extend(notice);
        col(
            props!(width: WIDTH, height: HEIGHT, background: self.theme.scheme.surface),
            layers,
        )
    }

    fn widgets(&self) -> &[InstallableWidget] {
        match self.listing {
            Listing::Catalogue { widgets, .. } => widgets,
            Listing::Loading | Listing::Unreachable => &[],
        }
    }

    /// The layers of a tab: its content, then the bar laid over the content scrolled under it.
    fn tab_view(&self, tab: Tab) -> Vec<Node> {
        let content = match (self.listing, tab) {
            (Listing::Loading, _) => self.loading(),
            (Listing::Unreachable, _) => self.unreachable(),
            (Listing::Catalogue { widgets, stale }, Tab::Discover) => self.discover(widgets, stale),
            (Listing::Catalogue { widgets, .. }, Tab::Installed) => self.installed(widgets),
            (Listing::Catalogue { widgets, .. }, Tab::Updates) => self.updates(widgets),
        };
        vec![below_bar(content), self.tab_bar(tab)]
    }

    fn tab_bar(&self, tab: Tab) -> Node {
        let intl = self.intl;
        let discover = format_message!(
            intl,
            default_message: "Discover",
            description: "App Store, the tab at the top that shows widgets on shelves by category",
        );
        let installed = format_message!(
            intl,
            default_message: "Installed",
            description: "App Store, the tab at the top that lists the widgets the Deck has installed",
        );
        let updates = format_message!(
            intl,
            default_message: "Updates",
            description: "App Store, the tab at the top that lists the installed widgets with a newer version; a count of them may follow it",
        );
        let count = if self.widgets().is_empty() {
            0
        } else {
            self.arranged.updates.len()
        };
        let mut figure = String::new();
        if count > 0 {
            push_int(&mut figure, i64::try_from(count).unwrap_or(i64::MAX));
        }
        let tab_button = |label: &str, key: &str, this: Tab| {
            PillButton {
                emphasis: if this == tab {
                    Emphasis::Filled
                } else {
                    Emphasis::Tonal
                },
                count: (this == Tab::Updates && count > 0).then_some(figure.as_str()),
                ..PillButton::new(label, key)
            }
            .view(self.theme)
        };
        let mut leading = Vec::new();
        if self.can_close {
            leading.push(self.back_button());
        }
        leading.push(tab_button(&discover, DISCOVER_KEY, Tab::Discover));
        leading.push(tab_button(&installed, INSTALLED_KEY, Tab::Installed));
        leading.push(tab_button(&updates, UPDATES_KEY, Tab::Updates));
        let mut trailing = Vec::new();
        if tab == Tab::Updates && count > 0 {
            trailing.push(self.update_all_button(count));
        }
        trailing.push(
            IconButton {
                icon: self.icons.search,
                availability: Availability::Enabled,
                ripple: None,
                key: SEARCH_KEY,
            }
            .view(self.theme),
        );
        bar(self.theme, leading, trailing)
    }

    fn back_button(&self) -> Node {
        IconButton {
            icon: self.icons.back,
            availability: Availability::Enabled,
            ripple: None,
            key: BACK_KEY,
        }
        .view(self.theme)
    }

    fn update_all_button(&self, count: usize) -> Node {
        if self
            .pending
            .is_some_and(|pending| pending.package.is_none())
        {
            return self.ring(UPDATE_ALL_KEY);
        }
        let intl = self.intl;
        let label = format_message!(
            intl,
            default_message: "{count, plural, one {Update} other {Update all}}",
            description: "App Store, the button at the top of the Updates tab that updates every widget listed there; count is how many, the Deck asks the user first",
            values: { count: count },
        );
        PillButton {
            emphasis: Emphasis::Filled,
            availability: if self.pending.is_some() {
                Availability::Disabled
            } else {
                Availability::Enabled
            },
            ..PillButton::new(&label, UPDATE_ALL_KEY)
        }
        .view(self.theme)
    }

    /// The button of `package`'s `label`, or its progress ring while its request is out.
    /// Another request out disables it: the Deck runs one at a time.
    fn action_button(&self, package: &str, label: &str, key: &str, emphasis: Emphasis) -> Node {
        if self
            .pending
            .is_some_and(|pending| pending.package.is_none_or(|out| out == package))
        {
            return self.ring(key);
        }
        PillButton {
            emphasis,
            availability: if self.pending.is_some() {
                Availability::Disabled
            } else {
                Availability::Enabled
            },
            ..PillButton::new(label, key)
        }
        .view(self.theme)
    }

    fn ring(&self, key: &str) -> Node {
        ProgressRing {
            width: lists::BUTTON_SLOT,
            share: None,
            turn: self.pending.map_or(0.0, |pending| pending.turn),
            key,
        }
        .view(self.theme)
    }

    fn loading(&self) -> Node {
        let intl = self.intl;
        let words = format_message!(
            intl,
            default_message: "Loading the store…",
            description: "App Store, the one line in the middle of the screen while the widget catalogue is on its way",
        );
        centred(vec![line(
            TypeRole::BODY.style(self.theme.scheme.on_surface_variant),
            &words,
        )])
    }

    fn unreachable(&self) -> Node {
        let intl = self.intl;
        let words = format_message!(
            intl,
            default_message: "The store can't be reached.",
            description: "App Store, the one line in the middle of the screen when the widget catalogue could not be fetched and none was kept from before; a Try again button follows",
        );
        let retry = format_message!(
            intl,
            default_message: "Try again",
            description: "App Store, the button under “The store can't be reached.” that fetches the widget catalogue again",
        );
        centred(vec![
            line(TypeRole::BODY.style(self.theme.scheme.on_surface), &words),
            PillButton {
                emphasis: Emphasis::Filled,
                ..PillButton::new(&retry, RETRY_KEY)
            }
            .view(self.theme),
        ])
    }
}

/// `content` in the space under the top bar.
fn below_bar(content: Node) -> Node {
    col(
        props!(inset_top: TOP_BAR, inset_left: 0.0, width: WIDTH, height: CONTENT_HEIGHT),
        [content],
    )
}

/// The top bar on an opaque surface, `leading` from the start and `trailing` at the end.
fn bar(theme: &Theme, leading: Vec<Node>, trailing: Vec<Node>) -> Node {
    row(
        props!(
            inset_top: 0.0,
            inset_left: 0.0,
            width: WIDTH,
            height: TOP_BAR,
            padding: BLOCK_GAP,
            background: theme.scheme.surface,
            cross_align: CrossAlign::Center,
        ),
        [
            canvas(props!(width: SCREEN_MARGIN - BLOCK_GAP), []),
            row(
                props!(flex: 1.0, gap: BLOCK_GAP, cross_align: CrossAlign::Center),
                leading,
            ),
            row(
                props!(gap: BLOCK_GAP, cross_align: CrossAlign::Center),
                trailing,
            ),
        ],
    )
}

const NOTICE_HEIGHT: f32 = 56.0;
const NOTICE_WIDTH: f32 = 880.0;

/// How a request ended, over the bottom of the screen.
fn notice(theme: &Theme, words: &str) -> Node {
    col(
        props!(
            inset_bottom: BLOCK_GAP,
            inset_left: (WIDTH - NOTICE_WIDTH) / 2.0,
            width: NOTICE_WIDTH,
            height: NOTICE_HEIGHT,
            padding: BLOCK_GAP,
            border_radius: NOTICE_HEIGHT / 2.0,
            background: theme.scheme.surface_container_highest,
            justify_content: Justify::Center,
            cross_align: CrossAlign::Center,
        ),
        [line(
            TypeRole::BODY_SMALL.style(theme.scheme.on_surface),
            words,
        )],
    )
}

/// `children` stacked in the middle of the content.
fn centred(children: Vec<Node>) -> Node {
    col(
        props!(
            flex: 1.0,
            gap: BLOCK_GAP,
            justify_content: Justify::Center,
            cross_align: CrossAlign::Center,
        ),
        children,
    )
}

/// One line of text that ends in "…" rather than wrapping.
fn line(mut style: TextStyle, words: &str) -> Node {
    style.text_overflow = TextOverflow::Ellipsis;
    Node::Paragraph {
        props: PropsData::default(),
        base_style: style,
        spans: vec![Span::plain(words)],
    }
}

/// Text that wraps within `width`.
fn paragraph(style: TextStyle, words: &str, width: f32) -> Node {
    Node::Paragraph {
        props: props!(width: width),
        base_style: style,
        spans: vec![Span::plain(words)],
    }
}
