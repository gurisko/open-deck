// Copyright (C) 2026  Braiins Forge s.r.o.
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU General Public License for more details.
//
// You should have received a copy of the GNU General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.
//
// Braiins Systems s.r.o. and Braiins Forge s.r.o. each reserve the right
// to grant any party a license to this program, or any part thereof,
// under any terms, and such a grant shall be considered distinct from
// the grant above.

//! Settings › Network: a card with where the Deck's Wi-Fi stands,
//! the row that acts on it,
//! and beside them the Wi-Fi networks the Deck remembers, each one a tap from joining
//! and its trash button a question from forgetting.

use std::f32::consts::TAU;

use bmc_forge_ui::list::{RowForm, RowSize, Trailing};
use bmc_forge_ui::pager::{self, PagerArrow};
use bmc_forge_ui::shape::{RADIUS_LARGE, Radii};
use bmc_forge_ui::spacing::{BLOCK_GAP, ROW_GAP};
use bmc_forge_ui::tile_body::TileBody;
use bmc_forge_ui::{Availability, ListGroup, ListRow, Pager, Theme, TypeRole};
use bmc_intl::figure::{Digits, Figure};
use bmc_intl::{Intl, NumberStyle, TimeUnit, format_message};
use bmc_render::ui::{
    AnimProperty, ArcCap, ArcSegments, Color, CrossAlign, Draw, Easing, FontWeight, LoopMode, Node,
    PathPaint, Span, SvgId, TextAlign, TextOverflow, TextTransform, VerticalAlign, canvas, col,
    props, row,
};

use super::{ForgeIcons, SettingsScreen};
use crate::ui::parts::{ethernet, hostname_label, not_configured};

/// The Reconfigure Wi-Fi row, which starts setup, and Choose a network, which does the same offline.
pub const RECONFIGURE_KEY: &str = "settings_reconfigure";
/// Try now, which asks bmc to try the saved network it waits on at once.
pub const RETRY_NOW_KEY: &str = "network_retry_now";
/// Stop the hotspot, which takes the setup hotspot down for the saved networks.
pub const STOP_HOTSPOT_KEY: &str = "network_stop_hotspot";
/// Stop joining, which stops the join under way; the Deck goes back to the network it was on.
pub const STOP_JOIN_KEY: &str = "network_stop_join";
/// A saved network's row, followed by its index in the saved list; a tap joins it.
pub const SAVED_KEY_PREFIX: &str = "network_saved:";
/// A saved network's trash button, followed by its index in the saved list; a tap asks before forgetting it.
pub const FORGET_KEY_PREFIX: &str = "network_forget:";
pub const SAVED_PAGE_UP_KEY: &str = "network_saved_page_up";
pub const SAVED_PAGE_DOWN_KEY: &str = "network_saved_page_down";
pub const SAVED_PAGE_SIZE: usize = 4;

const CARD_HEIGHT: f32 = 104.0;
/// The corners where the card and the rows under it meet.
const ATTACHED_RADIUS: f32 = 8.0;
const CARD_PADDING: f32 = 24.0;
const BADGE_SIZE: f32 = 56.0;
const BADGE_GAP: f32 = 20.0;
const GLYPH_SIZE: f32 = 28.0;
const RING_WIDTH: f32 = 4.0;
/// One turn of the joining badge's spinner.
const SPIN_MS: u32 = 1_200;
/// How much of the ring the joining badge's spinner covers.
const SPINNER_SHARE: f32 = 0.25;
/// Between the saved networks' label and their rows.
const LABEL_GAP: f32 = 12.0;
/// The saved networks' label, as tall as one line of it.
const LABEL_HEIGHT: f32 = 28.0;

#[must_use]
pub fn saved_key(index: usize) -> String {
    format!("{SAVED_KEY_PREFIX}{index}")
}

#[must_use]
pub fn forget_key(index: usize) -> String {
    format!("{FORGET_KEY_PREFIX}{index}")
}

#[must_use]
pub fn saved_page_count(saved: usize) -> usize {
    saved.div_ceil(SAVED_PAGE_SIZE).max(1)
}

/// What the Deck is online through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Connection<'a> {
    /// A Wi-Fi network, `None` while none is configured.
    Wifi(Option<&'a str>),
    /// The setup network the Deck runs for another device to join.
    Setup(&'a str),
    Cable,
}

impl Connection<'_> {
    /// The icon beside it: the cable's, or Wi-Fi's for a network the Deck is on or runs.
    pub(crate) fn icon(self, icons: &ForgeIcons) -> Option<SvgId> {
        match self {
            Connection::Cable => icons.ethernet,
            Connection::Wifi(_) | Connection::Setup(_) => icons.wifi,
        }
    }

    /// The name it goes by, as the Wi-Fi row and the column's summary show it.
    pub(crate) fn name(self, intl: &Intl) -> String {
        match self {
            Connection::Wifi(Some(ssid)) | Connection::Setup(ssid) => ssid.to_owned(),
            Connection::Wifi(None) => not_configured(intl),
            Connection::Cable => ethernet(intl),
        }
    }
}

/// Where the Deck's Wi-Fi stands, as the status card and the column's line under Network show it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NetworkStatus {
    /// On the Wi-Fi network with an address.
    Connected(String),
    Cable,
    Joining(String),
    /// Waiting `seconds` more, of a wait `wait` seconds long, before trying `ssid` again.
    Retrying {
        ssid: String,
        seconds: u64,
        wait: u64,
    },
    Offline,
    /// Running the setup hotspot `ssid` for a phone to join.
    Hotspot(String),
    /// Trying the saved networks at once, as asked, and not yet joining one.
    Looking,
    /// The join of this network the tray asked for failed a moment ago.
    JoinFailed(String),
}

impl NetworkStatus {
    /// The line under Network in the column.
    pub(crate) fn menu_line(&self, intl: &Intl) -> String {
        match self {
            Self::Connected(ssid) => ssid.clone(),
            Self::Cable => ethernet(intl),
            Self::Joining(ssid) => format_message!(
                intl,
                default_message: "Joining {network}",
                description: "Settings, under Network in the category list while the Deck joins a Wi-Fi network; network is the network's name",
                values: { network: ssid.as_str() },
            ),
            Self::Retrying { .. } => format_message!(
                intl,
                default_message: "Retrying",
                description: "Settings, under Network in the category list while the Deck waits to try a saved Wi-Fi network again",
            ),
            Self::Offline => format_message!(
                intl,
                default_message: "Not connected",
                description: "Settings, under Network in the category list while the Deck is on no network",
            ),
            Self::Hotspot(_) => format_message!(
                intl,
                default_message: "Setup hotspot on",
                description: "Settings, under Network in the category list while the Deck runs its own Wi-Fi network for setting it up from a phone",
            ),
            Self::Looking => format_message!(
                intl,
                default_message: "Looking for networks…",
                description: "Settings, under Network in the category list while the Deck, asked to try now, looks for its saved Wi-Fi networks before joining one",
            ),
            Self::JoinFailed(ssid) => format_message!(
                intl,
                default_message: "Couldn't join {network}",
                description: "Settings, under Network in the category list for a few seconds after joining a saved Wi-Fi network failed; network is the network's name",
                values: { network: ssid.as_str() },
            ),
        }
    }

    /// What the saved network `ssid`'s row says beside its name, if this state concerns it.
    fn saved_word(&self, ssid: &str, intl: &Intl) -> Option<String> {
        match self {
            Self::Connected(on) if on == ssid => Some(format_message!(
                intl,
                default_message: "Connected",
                description: "Settings › Network, in a saved Wi-Fi network's row: the Deck is on this network now",
            )),
            Self::Joining(on) if on == ssid => Some(format_message!(
                intl,
                default_message: "Joining…",
                description: "Settings › Network, in a saved Wi-Fi network's row: the Deck is joining this network now",
            )),
            Self::Retrying { ssid: on, .. } if on == ssid => Some(format_message!(
                intl,
                default_message: "Retrying",
                description: "Settings › Network, in a saved Wi-Fi network's row: the Deck waits to try this network again",
            )),
            Self::JoinFailed(on) if on == ssid => Some(format_message!(
                intl,
                default_message: "Couldn't join",
                description: "Settings › Network, in a saved Wi-Fi network's row for a few seconds after joining this network failed",
            )),
            Self::Connected(_)
            | Self::Joining(_)
            | Self::Retrying { .. }
            | Self::JoinFailed(_)
            | Self::Cable
            | Self::Offline
            | Self::Hotspot(_)
            | Self::Looking => None,
        }
    }
}

/// What the Reconfigure Wi-Fi row says under its title.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReconfigureHint {
    Rest,
    /// Setup was asked for and its access point has not come up for a while.
    Starting,
    Failed,
    /// Setup is already running.
    SetupRunning,
    /// This Deck cannot start setup from the tray.
    Unavailable,
    /// A Wi-Fi join is under way, and setup would wait for it.
    Joining,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NetworkPage<'a> {
    pub status: &'a NetworkStatus,
    pub ip: Option<&'a str>,
    pub hostname: Option<&'a str>,
    pub hint: ReconfigureHint,
    /// The Wi-Fi networks the Deck remembers, the one it is set to join first.
    pub saved: &'a [String],
    /// The page of `saved` shown, counted from 0.
    pub saved_page: usize,
    /// Whether this Deck can join and forget a network from here.
    pub manages_saved: bool,
    /// For each of `saved`, whether a tap on its row joins it.
    pub joinable: &'a [bool],
    /// Whether Stop the hotspot answers: bmc takes the request, and a saved network waits to be rejoined.
    pub hotspot_stops: bool,
}

impl NetworkPage<'_> {
    pub(super) fn view(&self, screen: &SettingsScreen<'_>, width: f32) -> Node {
        if self.saved.is_empty() {
            return self.status(screen, width);
        }
        let half = (width - BLOCK_GAP) / 2.0;
        row(
            props!(width: width),
            [
                self.status(screen, half),
                col(props!(width: BLOCK_GAP), []),
                self.saved_list(screen, half),
            ],
        )
    }

    /// The remembered networks under their label, a page at a time.
    fn saved_list(&self, screen: &SettingsScreen<'_>, width: f32) -> Node {
        let intl = screen.intl;
        let pages = saved_page_count(self.saved.len());
        let page = self.saved_page.min(pages - 1);
        let label = format_message!(
            intl,
            default_message: "Saved networks",
            description: "Settings › Network, above the list of Wi-Fi networks the Deck remembers and joins on its own",
        );
        let keys: Vec<(String, String, bool, Option<String>)> = (page * SAVED_PAGE_SIZE
            ..self.saved.len())
            .take(SAVED_PAGE_SIZE)
            .map(|index| {
                let joins = self.joinable.get(index).copied().unwrap_or(false);
                let word = self
                    .saved
                    .get(index)
                    .and_then(|ssid| self.status.saved_word(ssid, intl));
                (saved_key(index), forget_key(index), joins, word)
            })
            .collect();
        let rows = self
            .saved
            .iter()
            .skip(page * SAVED_PAGE_SIZE)
            .zip(&keys)
            .map(|(ssid, (key, forget, joins, word))| {
                ListRow {
                    // A saved network may be out of range: a signal icon would say otherwise.
                    icon: None,
                    title: ssid,
                    supporting: None,
                    size: RowSize::Compact,
                    trailing: Trailing::Button {
                        value: word.as_deref(),
                        icon: screen.icons.delete,
                        ripple: screen.ripple(forget),
                        key: forget,
                    },
                    availability: if self.manages_saved {
                        Availability::Enabled
                    } else {
                        Availability::Disabled
                    },
                    // A row a tap does not join stays still under it.
                    ripple: if *joins { screen.ripple(key) } else { None },
                    key,
                    form: RowForm::Content,
                }
            })
            .collect();
        #[expect(clippy::cast_precision_loss, reason = "a page holds a handful of rows")]
        let rows_height = SAVED_PAGE_SIZE as f32 * RowSize::Compact.height();
        let pager = saved_pager(screen, page, pages, rows_height);
        let list = match pager {
            Some(pager) => {
                let rows_width = width - pager::WIDTH - ROW_GAP;
                row(
                    props!(width: width),
                    [
                        ListGroup {
                            rows,
                            width: rows_width,
                        }
                        .view(screen.theme),
                        col(props!(width: ROW_GAP), []),
                        pager,
                    ],
                )
            }
            None => ListGroup { rows, width }.view(screen.theme),
        };
        let mut style = TypeRole::LABEL.style(screen.theme.scheme.on_surface_variant);
        style.text_overflow = TextOverflow::Ellipsis;
        col(
            props!(width: width),
            [
                Node::Paragraph {
                    props: props!(width: width, height: LABEL_HEIGHT),
                    base_style: style,
                    spans: vec![Span::plain(label)],
                },
                col(props!(height: LABEL_GAP), []),
                list,
            ],
        )
    }

    /// The status card, the rows under it, and the action that fits the state.
    fn status(&self, screen: &SettingsScreen<'_>, width: f32) -> Node {
        let action = self.action(screen, width);
        col(
            props!(width: width),
            [
                status_card(self.status, self.ip, self.hostname, screen, width),
                col(props!(height: BLOCK_GAP), []),
                action,
            ],
        )
    }

    /// The row under the card: what a tap does about the state shown.
    #[expect(
        clippy::too_many_lines,
        reason = "one arm per state, each worded where it is drawn"
    )]
    fn action(&self, screen: &SettingsScreen<'_>, width: f32) -> Node {
        let intl = screen.intl;
        let icons = screen.icons;
        let row = |icon, title: &str, supporting: Option<&str>, availability, key| {
            ListGroup {
                rows: vec![ListRow {
                    icon,
                    title,
                    supporting,
                    size: RowSize::Compact,
                    trailing: Trailing::None,
                    availability,
                    ripple: screen.ripple(key),
                    key,
                    form: RowForm::Content,
                }],
                width,
            }
            .view(screen.theme)
        };
        match self.status {
            NetworkStatus::Retrying { .. } => {
                let title = format_message!(
                    intl,
                    default_message: "Try now",
                    description: "Settings › Network, the row under the Wi-Fi status while the Deck waits to try a saved network again: a tap tries it at once",
                );
                row(
                    icons.wifi,
                    &title,
                    None,
                    Availability::Enabled,
                    RETRY_NOW_KEY,
                )
            }
            NetworkStatus::Looking => {
                let title = format_message!(
                    intl,
                    default_message: "Try now",
                    description: "Settings › Network, the row under the Wi-Fi status, greyed out while the Deck already tries its saved networks after a tap on it",
                );
                row(
                    icons.wifi,
                    &title,
                    None,
                    Availability::Disabled,
                    RETRY_NOW_KEY,
                )
            }
            NetworkStatus::Hotspot(_) if self.hotspot_stops => {
                let title = format_message!(
                    intl,
                    default_message: "Stop the hotspot",
                    description: "Settings › Network, the row under the Wi-Fi status while the Deck runs its setup hotspot: a tap turns the hotspot off and the Deck goes back to its saved networks",
                );
                row(
                    icons.wifi,
                    &title,
                    None,
                    Availability::Enabled,
                    STOP_HOTSPOT_KEY,
                )
            }
            NetworkStatus::Joining(_) => {
                let title = format_message!(
                    intl,
                    default_message: "Stop joining",
                    description: "Settings › Network, the row under the Wi-Fi status while the Deck joins a network: a tap stops the join, and the Deck goes back to the network it was on",
                );
                row(
                    icons.close,
                    &title,
                    None,
                    Availability::Enabled,
                    STOP_JOIN_KEY,
                )
            }
            NetworkStatus::Offline => {
                let title = format_message!(
                    intl,
                    default_message: "Choose a network",
                    description: "Settings › Network, the row under the Wi-Fi status while the Deck is on no network: a tap opens the list of Wi-Fi networks on the device's screen",
                );
                let hint = self.hint_text(intl);
                row(
                    icons.wifi,
                    &title,
                    hint.as_deref(),
                    self.reconfigure_availability(),
                    RECONFIGURE_KEY,
                )
            }
            NetworkStatus::Connected(_)
            | NetworkStatus::Cable
            | NetworkStatus::JoinFailed(_)
            | NetworkStatus::Hotspot(_) => {
                let title = format_message!(
                    intl,
                    default_message: "Reconfigure Wi-Fi",
                    description: "Settings › Network, the title of the row that starts Wi-Fi setup over on the device's screen",
                );
                let hint = self.hint_text(intl);
                row(
                    icons.wifi,
                    &title,
                    hint.as_deref(),
                    self.reconfigure_availability(),
                    RECONFIGURE_KEY,
                )
            }
        }
    }

    fn reconfigure_availability(&self) -> Availability {
        match self.hint {
            ReconfigureHint::SetupRunning
            | ReconfigureHint::Unavailable
            | ReconfigureHint::Starting
            | ReconfigureHint::Joining => Availability::Disabled,
            ReconfigureHint::Rest | ReconfigureHint::Failed => Availability::Enabled,
        }
    }

    fn hint_text(&self, intl: &Intl) -> Option<String> {
        let hint = match self.hint {
            ReconfigureHint::Rest | ReconfigureHint::Joining => return None,
            ReconfigureHint::Starting => format_message!(
                intl,
                default_message: "Starting Wi-Fi setup…",
                description: "Settings › Network, under Reconfigure Wi-Fi while the Deck brings up its Wi-Fi setup network, which takes a while",
            ),
            ReconfigureHint::Failed => format_message!(
                intl,
                default_message: "Couldn't start Wi-Fi setup. Try again.",
                description: "Settings › Network, under Reconfigure Wi-Fi for a few seconds after the Deck's Wi-Fi setup network failed to come up",
            ),
            ReconfigureHint::SetupRunning => format_message!(
                intl,
                default_message: "Setup is on: close Settings to continue",
                description: "Settings › Network, under Reconfigure Wi-Fi while Wi-Fi setup, the first setup or a reconfiguration, already runs on the device's own screen, behind Settings",
            ),
            ReconfigureHint::Unavailable => format_message!(
                intl,
                default_message: "Not available on this device",
                description: "Settings › Network, under Reconfigure Wi-Fi on a Deck that cannot start Wi-Fi setup from here",
            ),
        };
        Some(hint)
    }
}

/// The saved networks' arrows and page number, or `None` while they fit on one page.
fn saved_pager(
    screen: &SettingsScreen<'_>,
    page: usize,
    pages: usize,
    height: f32,
) -> Option<Node> {
    let page_label = format_message!(
        screen.intl,
        default_message: "{page}/{count}",
        description: "Settings › Network, between the saved networks' up and down arrows: the page shown and how many there are, such as 2/3; page and count are whole numbers",
        values: { page: (page + 1).to_string(), count: pages.to_string() },
    );
    Pager {
        page,
        count: pages,
        label: &page_label,
        up: PagerArrow {
            icon: screen.icons.chevron_up,
            ripple: screen.ripple(SAVED_PAGE_UP_KEY),
            key: SAVED_PAGE_UP_KEY,
        },
        down: PagerArrow {
            icon: screen.icons.chevron_down,
            ripple: screen.ripple(SAVED_PAGE_DOWN_KEY),
            key: SAVED_PAGE_DOWN_KEY,
        },
        height,
    }
    .view(screen.theme)
}

/// The card with the badge, the state over the network's name, and the detail rows attached under it.
fn status_card(
    status: &NetworkStatus,
    ip: Option<&str>,
    hostname: Option<&str>,
    screen: &SettingsScreen<'_>,
    width: f32,
) -> Node {
    let intl = screen.intl;
    let theme = screen.theme;
    let ip_title = format_message!(
        intl,
        default_message: "IP address",
        description: "Settings › Network, label of the Deck's IP address",
    );
    let hostname_title = hostname_label(intl);
    let password_title = format_message!(
        intl,
        default_message: "Password",
        description: "Settings › Network, under the status card while the Deck runs its setup hotspot: label of the hotspot's password",
    );
    let no_password = format_message!(
        intl,
        default_message: "None, open network",
        description: "Settings › Network, the setup hotspot's password: it has none, anyone can join it",
    );
    let placeholder = crate::ui::NO_DATA_PLACEHOLDER;
    let details: Vec<(Option<SvgId>, &str, &str, &str)> = match status {
        NetworkStatus::Connected(_) | NetworkStatus::Cable => vec![
            (
                screen.icons.web,
                &ip_title,
                ip.unwrap_or(placeholder),
                "network_ip",
            ),
            (
                screen.icons.tag,
                &hostname_title,
                hostname.unwrap_or(placeholder),
                "network_hostname",
            ),
        ],
        NetworkStatus::Hotspot(_) => {
            vec![(None, &password_title, &no_password, "network_password")]
        }
        NetworkStatus::Joining(_)
        | NetworkStatus::Retrying { .. }
        | NetworkStatus::Offline
        | NetworkStatus::Looking
        | NetworkStatus::JoinFailed(_) => Vec::new(),
    };
    let last = details.len();
    let card_radii = Radii {
        top: RADIUS_LARGE,
        bottom: if details.is_empty() {
            RADIUS_LARGE
        } else {
            ATTACHED_RADIUS
        },
    };
    let rows = details
        .iter()
        .enumerate()
        .map(|(index, &(icon, title, value, key))| {
            ListRow {
                icon,
                title,
                supporting: None,
                size: RowSize::Compact,
                trailing: Trailing::Value(value),
                availability: Availability::Enabled,
                ripple: None,
                key,
                form: RowForm::Content,
            }
            .view(
                theme,
                width,
                Radii {
                    top: ATTACHED_RADIUS,
                    bottom: if index + 1 == last {
                        RADIUS_LARGE
                    } else {
                        ATTACHED_RADIUS
                    },
                },
            )
        });
    col(
        props!(width: width, gap: ROW_GAP),
        std::iter::once(card(status, screen, width, card_radii)).chain(rows),
    )
}

fn card(status: &NetworkStatus, screen: &SettingsScreen<'_>, width: f32, radii: Radii) -> Node {
    let intl = screen.intl;
    let theme = screen.theme;
    let kicker = card_kicker(status, intl);
    let title = card_title(status, intl);
    let kicker_color = match status {
        NetworkStatus::Offline | NetworkStatus::JoinFailed(_) => theme.scheme.on_surface_variant,
        NetworkStatus::Connected(_)
        | NetworkStatus::Cable
        | NetworkStatus::Joining(_)
        | NetworkStatus::Retrying { .. }
        | NetworkStatus::Hotspot(_)
        | NetworkStatus::Looking => theme.accent.primary,
    };
    let mut kicker_style = TypeRole::CAPTION_SMALL.style(kicker_color);
    kicker_style.weight = FontWeight::SEMIBOLD;
    kicker_style.text_overflow = TextOverflow::Ellipsis;
    kicker_style.text_transform = TextTransform::Uppercase;
    let mut title_style = TypeRole::HEADLINE.style(theme.scheme.on_surface);
    title_style.text_overflow = TextOverflow::Ellipsis;
    let body = TileBody {
        width,
        height: CARD_HEIGHT,
        radii,
        fill: Some(theme.scheme.surface_container),
        ripple: None,
        ring: None,
    }
    .draws(theme);
    row(
        props!(width: width, height: CARD_HEIGHT, cross_align: CrossAlign::Center),
        [
            canvas(
                props!(inset_top: 0.0, inset_right: 0.0, inset_bottom: 0.0, inset_left: 0.0),
                body,
            ),
            canvas(props!(width: CARD_PADDING), []),
            canvas(
                props!(width: BADGE_SIZE, height: BADGE_SIZE),
                badge(status, &screen.icons, intl, theme),
            ),
            canvas(props!(width: BADGE_GAP), []),
            col(
                props!(flex: 1, width: 1),
                [
                    Node::Paragraph {
                        props: props!(),
                        base_style: kicker_style,
                        spans: vec![Span::plain(kicker)],
                    },
                    Node::Paragraph {
                        props: props!(),
                        base_style: title_style,
                        spans: vec![Span::plain(title)],
                    },
                ],
            ),
            canvas(props!(width: CARD_PADDING), []),
        ],
    )
}

/// The card's small heading over its title.
fn card_kicker(status: &NetworkStatus, intl: &Intl) -> String {
    match status {
        NetworkStatus::Connected(_) | NetworkStatus::Cable => format_message!(
            intl,
            default_message: "Connected",
            description: "Settings › Network, the small heading over the network's name on the status card, shown in capitals: the Deck is online",
        ),
        NetworkStatus::Joining(_) => format_message!(
            intl,
            default_message: "Joining",
            description: "Settings › Network, the small heading over the network's name on the status card, shown in capitals: the Deck is joining that network",
        ),
        NetworkStatus::Retrying { seconds, .. } => format_message!(
            intl,
            default_message: "Retrying in {time}",
            description: "Settings › Network, the small heading over the network's name on the status card, shown in capitals: the Deck tries that network again after a wait; time is the seconds left, counting down, abbreviated as the device writes them, such as 12s",
            values: { time: intl.time_count(*seconds, TimeUnit::Second) },
        ),
        NetworkStatus::Offline => format_message!(
            intl,
            default_message: "Not connected",
            description: "Settings › Network, the small heading on the status card, shown in capitals: the Deck is on no network",
        ),
        NetworkStatus::Hotspot(_) => format_message!(
            intl,
            default_message: "Setup hotspot on",
            description: "Settings › Network, the small heading over the hotspot's name on the status card, shown in capitals: the Deck runs its own Wi-Fi network for setting it up from a phone",
        ),
        NetworkStatus::Looking => format_message!(
            intl,
            default_message: "Trying now",
            description: "Settings › Network, the small heading on the status card, shown in capitals: the Deck, asked to try now, is trying its saved Wi-Fi networks",
        ),
        NetworkStatus::JoinFailed(_) => format_message!(
            intl,
            default_message: "Couldn't join",
            description: "Settings › Network, the small heading over the network's name on the status card, shown in capitals for a few seconds: joining that network failed, and the Deck went back to the network it was on",
        ),
    }
}

/// The card's title: the network the state is about, where there is one.
fn card_title(status: &NetworkStatus, intl: &Intl) -> String {
    match status {
        NetworkStatus::Connected(ssid)
        | NetworkStatus::Joining(ssid)
        | NetworkStatus::Retrying { ssid, .. }
        | NetworkStatus::Hotspot(ssid)
        | NetworkStatus::JoinFailed(ssid) => ssid.clone(),
        NetworkStatus::Cable => ethernet(intl),
        NetworkStatus::Offline => format_message!(
            intl,
            default_message: "No network in range",
            description: "Settings › Network, the status card's title while the Deck is on no network and none of its saved networks is around",
        ),
        NetworkStatus::Looking => format_message!(
            intl,
            default_message: "Looking for your networks…",
            description: "Settings › Network, the status card's title while the Deck, asked to try now, looks for its saved Wi-Fi networks in range before joining one",
        ),
    }
}

/// The round badge at the card's left, `BADGE_SIZE` across.
fn badge(status: &NetworkStatus, icons: &ForgeIcons, intl: &Intl, theme: &Theme) -> Vec<Draw> {
    let centre = BADGE_SIZE / 2.0;
    let accent = theme.accent.primary_container;
    let on_accent = theme.accent.on_primary_container;
    let track = theme.scheme.surface_container_highest;
    let ring_radius = centre - RING_WIDTH / 2.0;
    let glyph = |icon: Option<SvgId>, color: Color| {
        let corner = centre - GLYPH_SIZE / 2.0;
        Draw::svg_id(corner, corner, GLYPH_SIZE, GLYPH_SIZE, icon, color).with_anti_alias()
    };
    let ring = |start: f32, end: f32, color: Color| {
        Draw::arc(
            centre,
            centre,
            ring_radius,
            start,
            end,
            RING_WIDTH,
            color,
            ArcSegments::Continuous,
            ArcCap::Round,
        )
    };
    match status {
        NetworkStatus::Connected(_) => vec![
            Draw::circle(centre, centre, centre, accent),
            glyph(icons.wifi, on_accent),
        ],
        NetworkStatus::Cable => vec![
            Draw::circle(centre, centre, centre, accent),
            glyph(icons.ethernet, on_accent),
        ],
        NetworkStatus::Hotspot(_) => {
            let mut draws = vec![Draw::circle(centre, centre, centre, accent)];
            draws.extend(hotspot_glyph(centre, on_accent));
            draws
        }
        NetworkStatus::Joining(_) | NetworkStatus::Looking => vec![
            ring(0.0, TAU, track),
            ring(0.0, TAU * SPINNER_SHARE, accent).animate(
                AnimProperty::Rotate,
                0.0,
                TAU,
                SPIN_MS,
                Easing::Linear,
                LoopMode::Forever,
            ),
            glyph(icons.wifi, accent),
        ],
        NetworkStatus::Retrying { seconds, wait, .. } => {
            let mut draws = vec![ring(0.0, TAU, track)];
            if *seconds > 0 && *wait > 0 {
                #[expect(clippy::cast_precision_loss, reason = "a wait of seconds")]
                let left = (*seconds as f32 / *wait as f32).min(1.0);
                draws.push(ring(0.0, TAU * left, accent));
            }
            let mut style = TypeRole::TITLE.style(theme.accent.primary);
            style.align = TextAlign::Center;
            style.vertical_align = VerticalAlign::Center;
            #[expect(clippy::cast_precision_loss, reason = "a wait of seconds")]
            let count = Figure::number(*seconds as f64, Digits::Decimals(0));
            if let Some(written) = intl.figure(&count, NumberStyle::FollowLanguage) {
                draws.push(Draw::text(centre, centre, written.digits, style));
            }
            draws
        }
        NetworkStatus::Offline | NetworkStatus::JoinFailed(_) => {
            let fill = theme.scheme.surface_container_highest;
            let grey = theme.scheme.on_surface_variant;
            let slash = |width: f32, color: Color| Draw::Path {
                points: vec![
                    (centre - 11.0, centre - 11.0),
                    (centre + 11.0, centre + 11.0),
                ],
                paint: PathPaint::Stroke {
                    color,
                    width,
                    dash: None,
                },
                closed: false,
                interpolation: bmc_render::ui::Interpolation::Linear,
            };
            vec![
                Draw::circle(centre, centre, centre, fill),
                glyph(icons.wifi, grey),
                // The badge's fill parts the slash from the waves it crosses.
                slash(6.0, fill),
                slash(2.5, grey),
            ]
        }
    }
}

/// A hotspot: a dot with two waves going out to each side.
fn hotspot_glyph(centre: f32, color: Color) -> Vec<Draw> {
    const WAVE_WIDTH: f32 = 2.5;
    const WAVE_SPAN: f32 = 0.7;
    let wave = |radius: f32, middle: f32| {
        Draw::arc(
            centre,
            centre,
            radius,
            middle - WAVE_SPAN,
            middle + WAVE_SPAN,
            WAVE_WIDTH,
            color,
            ArcSegments::Continuous,
            ArcCap::Round,
        )
    };
    let right = TAU / 4.0;
    let left = 3.0 * TAU / 4.0;
    vec![
        Draw::circle(centre, centre, 3.0, color),
        wave(7.5, right),
        wave(7.5, left),
        wave(12.5, right),
        wave(12.5, left),
    ]
}
