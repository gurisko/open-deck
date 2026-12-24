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

//! The screen's pieces, each drawn from the view's data and the [`Theme`] alone.

use std::f32::consts::TAU;

use bmc_intl::{Intl, format_message};
use bmc_net_types::wifi::SignalStrength;
use bmc_render::gpu::SC_SCRIPTS;
use bmc_render::ui::{
    AnimProperty, ArcCap, ArcFill, ArcSegments, Color, CrossAlign, Draw, Easing, Fill, FontWeight,
    Interpolation, Justify, LoopMode, Node, PathPaint, PropsData, QrStyle, SkeletonData,
    SkeletonKind, SpanOverrides, StyleResult, TRANSPARENT, TextAlign, TextOverflow, TextStyle,
    canvas, col, dimmed, fixed_height, row, text, touchable,
};
use bmc_system_overlay::{WifiConnectDeclineReason, WifiConnectDeclined, WifiScanEntry};
use unicode_script::UnicodeScript;

use super::theme::{
    CONTROL_FILL, CONTROL_PRESSED, DEAD_ARROW_ALPHA, DIALOG_BACKDROP, DIALOG_FILL, ERROR_EDGE,
    GHOST_ROW, INERT_BRIGHTNESS, INK, Layout, PLACEHOLDER, PRIMARY, PRIMARY_PRESSED, QR_DARK,
    QR_LIGHT, QUIET_INK, SEGMENT_OTHER_DISC, SEGMENT_OTHER_INK, SEGMENT_SHOWN, SEGMENT_SHOWN_INK,
    Theme, VALUE_INK,
};
use super::{Arrow, ListKey, ListShown, wifi_join_payload};
use crate::icons::{DeviceInfoIcons, Icon};
use crate::ui::{
    BrowserSetup, FailedJoin, FlowKind, JoinFailure, SetupMode, close_affordance, style,
};
use crate::wifi_list::Page;

/// Over the list until the owner closes it.
/// `staying_on` names the network the device is still on, if any.
pub(super) fn failure_dialog(
    intl: &Intl,
    theme: Theme,
    icons: &DeviceInfoIcons,
    failure: &FailedJoin,
    staying_on: Option<&str>,
) -> Node {
    let title = if let Some(network) = &failure.ssid {
        format_message!(
            intl,
            default_message: "Couldn't connect to {network}",
            description: "Device-info Wi-Fi setup, the title of a dialog over the network list after joining a network did not work; network is the network's name",
            values: { network: network.as_str() },
        )
    } else {
        format_message!(
            intl,
            default_message: "Couldn't connect",
            description: "Device-info Wi-Fi setup, the title of a dialog over the network list after joining a network did not work, when the network's name is not known",
        )
    };
    let why = failure_reason(intl, failure.why, staying_on);
    let words = col(
        PropsData {
            gap: theme.line_gap,
            cross_align: CrossAlign::Center,
            ..PropsData::default()
        },
        [
            text(
                &title,
                TextStyle {
                    text_overflow: TextOverflow::Balance,
                    ..style(
                        theme.headline_size,
                        INK,
                        FontWeight::BOLD,
                        TextAlign::Center,
                    )
                },
            ),
            text(
                &why,
                TextStyle {
                    text_overflow: TextOverflow::Balance,
                    max_width: theme.dialog_measure,
                    ..style(
                        theme.label_size,
                        INK,
                        FontWeight::REGULAR,
                        TextAlign::Center,
                    )
                },
            ),
        ],
    );
    // One axis down the middle, so nothing hangs to a side.
    let card = col(
        PropsData {
            width: theme.dialog_width,
            padding: theme.group_gap,
            gap: theme.group_gap,
            cross_align: CrossAlign::Center,
            background: DIALOG_FILL,
            border_radius: theme.radius,
            border_width: 2.0,
            border_color: ERROR_EDGE,
            ..PropsData::default()
        },
        [
            glyph(icons.wifi_error, theme.dialog_icon, TRANSPARENT),
            words,
            close_affordance(icons.close),
        ],
    );
    // A touch anywhere closes it, as on the overlay's other dismissible failures.
    col(
        PropsData {
            inset_top: 0.0,
            inset_right: 0.0,
            inset_bottom: 0.0,
            inset_left: 0.0,
            background: DIALOG_BACKDROP,
            justify_content: Justify::Center,
            cross_align: CrossAlign::Center,
            ..PropsData::default()
        },
        [
            card,
            touchable(&ListKey::DismissFailure.key(), fill_insets(), []),
        ],
    )
}

/// What the owner can do about `why`, in a sentence or two,
/// and the network the device is still on, where it stayed on one.
fn failure_reason(intl: &Intl, why: JoinFailure, staying_on: Option<&str>) -> String {
    if let (JoinFailure::Failed, Some(network)) = (why, staying_on) {
        return format_message!(
            intl,
            default_message: "The Deck is still on {network}. Check the password and that the network is in range, then try again.",
            description: "Device-info Wi-Fi setup, the body of the dialog after the device tried to join a network and could not, while it stayed on the network it was on; it cannot tell a wrong password from a weak signal. Deck is the product name; network is the name of the network it is still on",
            values: { network: network },
        );
    }
    match why {
        JoinFailure::Failed => format_message!(
            intl,
            default_message: "Check the password and that the network is in range, then try again.",
            description: "Device-info Wi-Fi setup, the body of the dialog after the device tried to join a network and could not; it cannot tell a wrong password from a weak signal",
        ),
        JoinFailure::Declined(WifiConnectDeclined::Reason(WifiConnectDeclineReason::Busy)) => {
            format_message!(
                intl,
                default_message: "Another connection is being set up.{br}Try again in a moment.",
                description: "Device-info Wi-Fi setup, the body of the dialog when the device refused to join because it was already joining a network or switching to its cable. br breaks the line; place it between the sentences",
                values: { br: "\n" },
            )
        }
        JoinFailure::Declined(WifiConnectDeclined::Reason(
            WifiConnectDeclineReason::UnknownNetwork,
        )) => format_message!(
            intl,
            default_message: "The network is no longer in range.{br}Refresh the list and try again.",
            description: "Device-info Wi-Fi setup, the body of the dialog when the network picked was gone from the device's last scan. br breaks the line; place it between the sentences",
            values: { br: "\n" },
        ),
        JoinFailure::Declined(WifiConnectDeclined::Reason(
            WifiConnectDeclineReason::NotInSetup,
        )) => format_message!(
            intl,
            default_message: "The device is no longer setting up its Wi-Fi.",
            description: "Device-info Wi-Fi setup, the body of the dialog when the device refused to join because its Wi-Fi setup had ended meanwhile",
        ),
        JoinFailure::Declined(WifiConnectDeclined::Reason(
            WifiConnectDeclineReason::MissingPassword,
        )) => format_message!(
            intl,
            default_message: "This network needs a password.",
            description: "Device-info Wi-Fi setup, the body of the dialog when the network's password was left empty",
        ),
        JoinFailure::Declined(WifiConnectDeclined::Reason(
            WifiConnectDeclineReason::MissingName,
        )) => format_message!(
            intl,
            default_message: "Enter the network's name.",
            description: "Device-info Wi-Fi setup, the body of the dialog when a network typed in by hand was given no name",
        ),
        JoinFailure::Declined(WifiConnectDeclined::Unknown | WifiConnectDeclined::Reason(_)) => {
            format_message!(
                intl,
                default_message: "The device did not start the connection. Try again.",
                description: "Device-info Wi-Fi setup, the body of the dialog when the device refused to join for a reason this screen has no words for",
            )
        }
    }
}

/// The top line both columns open with, so what sits under it lines up.
pub(super) fn band(theme: Theme, children: Vec<Node>) -> Node {
    row(
        PropsData {
            height: theme.control,
            cross_align: CrossAlign::Center,
            ..PropsData::default()
        },
        children,
    )
}

pub(super) fn flow(intl: &Intl, theme: Theme, flow_kind: FlowKind) -> Node {
    let name = match flow_kind {
        FlowKind::FirstBoot => format_message!(
            intl,
            default_message: "Initial Setup",
            description: "Device-info Wi-Fi setup, the screen's one-line heading during the first-boot setup; keep it about as short as the English",
        ),
        FlowKind::WifiReconfiguration => format_message!(
            intl,
            default_message: "Reconfigure Wi-Fi",
            description: "Device-info Wi-Fi setup, the screen's one-line heading while a device redoes its Wi-Fi; keep it about as short as the English",
        ),
    };
    text(
        name,
        grown(style(
            theme.flow_size,
            INK,
            FontWeight::BOLD,
            TextAlign::Left,
        )),
    )
}

/// Only the way not in use takes a touch, and only while `live`.
pub(super) fn switch(
    intl: &Intl,
    theme: Theme,
    icons: &DeviceInfoIcons,
    shown: SetupMode,
    live: bool,
    pressed: Option<&str>,
) -> Node {
    let (on_device, in_browser) = match theme.layout {
        Layout::Rail { .. } => (
            format_message!(
                intl,
                default_message: "Set up on{br}this device",
                description: "Device-info Wi-Fi setup, a two-line switch segment: pick the network on the device's own screen. The other segment reads 'Set up in a web browser'. br breaks the name onto its second line; place it to split the name into two even lines",
                values: { br: "\n" },
            ),
            format_message!(
                intl,
                default_message: "Set up in a{br}web browser",
                description: "Device-info Wi-Fi setup, a two-line switch segment: join the device's setup network from a phone or computer and finish in its web browser. The other segment reads 'Set up on this device'. br breaks the name onto its second line; place it to split the name into two even lines",
                values: { br: "\n" },
            ),
        ),
        Layout::Stacked => (
            format_message!(
                intl,
                default_message: "Set up on this device",
                description: "Device-info Wi-Fi setup on a small screen, a one-line switch segment: pick the network on the device's own screen. The other segment reads 'Set up in a web browser'. Keep it about as short as the English",
            ),
            format_message!(
                intl,
                default_message: "Set up in a web browser",
                description: "Device-info Wi-Fi setup on a small screen, a one-line switch segment: join the device's setup network from a phone or computer and finish in its web browser. The other segment reads 'Set up on this device'. Keep it about as short as the English",
            ),
        ),
    };
    let segments = [
        (SetupMode::OnDevice, icons.touch, on_device),
        (SetupMode::Browser, icons.globe, in_browser),
    ]
    .map(|(mode, icon, label)| {
        let state = if mode == shown {
            SegmentState::InUse
        } else if live {
            SegmentState::Offered
        } else {
            SegmentState::Inert
        };
        segment(theme, mode, icon, &label, state, pressed)
    });
    let track = PropsData {
        padding: theme.track_padding,
        background: CONTROL_FILL,
        border_radius: theme.radius + theme.track_padding,
        ..PropsData::default()
    };
    let switch = match theme.layout {
        Layout::Rail { .. } => col(track, segments),
        Layout::Stacked => row(track, segments),
    };
    inert_unless(live, switch)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SegmentState {
    InUse,
    Offered,
    /// The way not in use, while a join runs.
    Inert,
}

fn segment(
    theme: Theme,
    mode: SetupMode,
    icon: Icon,
    label: &str,
    state: SegmentState,
    pressed: Option<&str>,
) -> Node {
    let key = ListKey::Mode(mode).key();
    let (background, disc, ink, glyph_ink, weight) = match state {
        SegmentState::InUse => (
            SEGMENT_SHOWN,
            SEGMENT_SHOWN_INK,
            SEGMENT_SHOWN_INK,
            SEGMENT_SHOWN,
            FontWeight::BOLD,
        ),
        SegmentState::Offered | SegmentState::Inert => (
            if state == SegmentState::Offered && pressed == Some(key.as_str()) {
                CONTROL_PRESSED
            } else {
                TRANSPARENT
            },
            SEGMENT_OTHER_DISC,
            SEGMENT_OTHER_INK,
            SEGMENT_OTHER_INK,
            FontWeight::REGULAR,
        ),
    };
    let words = text(
        label,
        style(theme.segment_text_size, ink, weight, TextAlign::Left),
    );
    let mut children = vec![
        disc_with(theme, icon, disc, glyph_ink),
        dropped(theme, label, words),
    ];
    if state == SegmentState::Offered {
        children.push(touchable(&key, fill_insets(), []));
    }
    row(
        PropsData {
            height: theme.segment,
            flex: match theme.layout {
                Layout::Rail { .. } => 0.0,
                Layout::Stacked => 1.0,
            },
            padding: (theme.segment - theme.disc) / 2.0,
            gap: theme.icon_gap,
            cross_align: CrossAlign::Center,
            background,
            border_radius: theme.radius,
            ..PropsData::default()
        },
        children,
    )
}

fn disc_with(theme: Theme, icon: Icon, disc: Color, ink: Color) -> Node {
    let size = theme.disc;
    let glyph_size = theme.disc_glyph;
    let inset = (size - glyph_size) / 2.0;
    canvas(
        PropsData {
            width: size,
            height: size,
            ..PropsData::default()
        },
        [
            Draw::Circle {
                cx: size / 2.0,
                cy: size / 2.0,
                r: size / 2.0,
                fill: Fill::Solid(disc),
            },
            Draw::Svg {
                x: inset,
                y: inset,
                w: glyph_size,
                h: glyph_size,
                color: ink,
                icon_id: icon.id,
                anti_alias: true,
                fills: Vec::new(),
            },
        ],
    )
}

/// Stacked, the switch already names the way, so Refresh tops the pager instead of a title line.
/// While a join runs, the rows and the pager alone take a touch:
/// another network replaces the join, and the joined network's row stops it.
pub(super) fn device_way(
    intl: &Intl,
    theme: Theme,
    icons: &DeviceInfoIcons,
    list: ListShown<'_>,
    pressed: Option<&str>,
) -> Vec<Node> {
    let ListShown {
        page,
        refreshing,
        loading,
        joining,
    } = list;
    let live = joining.is_none();
    let refresh_glyph = if refreshing {
        spinning_glyph(icons.refresh_glyph, theme.chip_glyph, INK)
    } else {
        glyph(icons.refresh_glyph, theme.chip_glyph, INK)
    };
    let refresh = inert_unless(
        live,
        chip(theme, &ListKey::Refresh, live, pressed, refresh_glyph),
    );
    let rows = if loading {
        skeleton_rows(theme)
    } else if page.networks.is_empty() {
        placeholder_rows(intl, theme)
    } else {
        network_rows(intl, theme, icons, page, joining, pressed)
    };
    let rows = col(
        PropsData {
            flex: 1.0,
            gap: theme.row_gap,
            ..PropsData::default()
        },
        rows,
    );
    let paged = page.count > 1;
    let rows_beside = |side: Option<Node>| {
        row(
            PropsData {
                gap: theme.row_gap,
                height: theme.page_height(),
                ..PropsData::default()
            },
            std::iter::once(rows).chain(side),
        )
    };
    match theme.layout {
        Layout::Rail { .. } => {
            let title = format_message!(
                intl,
                default_message: "Choose your Wi-Fi",
                description: "Device-info setup title above the list of Wi-Fi networks the device can join",
            );
            let header = band(
                theme,
                vec![
                    text(
                        &title,
                        grown(style(
                            theme.title_size,
                            INK,
                            FontWeight::BOLD,
                            TextAlign::Left,
                        )),
                    ),
                    other_button(intl, theme, icons, live, pressed),
                    gap_of(theme.row_gap),
                    refresh,
                ],
            );
            // Kept on one page, so the rows keep their width.
            let side = if paged {
                pager(intl, theme, page, pressed, theme.page_height())
            } else {
                gap_of(theme.control)
            };
            vec![header, rows_beside(Some(side))]
        }
        Layout::Stacked => {
            let below_refresh = theme.page_height() - theme.control - theme.row_gap;
            let side = col(
                PropsData {
                    width: theme.control,
                    gap: theme.row_gap,
                    ..PropsData::default()
                },
                std::iter::once(refresh)
                    .chain(paged.then(|| pager(intl, theme, page, pressed, below_refresh))),
            );
            vec![rows_beside(Some(side))]
        }
    }
}

/// The page's rows, empty ones making up a short page.
fn network_rows(
    intl: &Intl,
    theme: Theme,
    icons: &DeviceInfoIcons,
    page: Page<'_>,
    joining: Option<&str>,
    pressed: Option<&str>,
) -> Vec<Node> {
    let ghosts = theme.rows.get().saturating_sub(page.networks.len());
    page.networks
        .iter()
        .map(|network| {
            let standing = if joining == Some(network.ssid.as_str()) {
                RowStanding::Joining
            } else if page.is_connected(network) {
                RowStanding::Connected
            } else if page.is_saved(network) {
                RowStanding::Saved
            } else {
                RowStanding::Other
            };
            network_row(intl, theme, icons, network, standing, pressed)
        })
        .chain(std::iter::repeat_with(|| ghost_row(theme)).take(ghosts))
        .collect()
}

pub(super) fn other_button(
    intl: &Intl,
    theme: Theme,
    icons: &DeviceInfoIcons,
    live: bool,
    pressed: Option<&str>,
) -> Node {
    let other = format_message!(
        intl,
        default_message: "Other…",
        description: "Device-info Wi-Fi setup, a button beside the list's title, or at the foot of the list on a small screen, that opens a form to type in a network the list does not show, such as a hidden one; keep it short",
    );
    let key = ListKey::OtherNetwork.key();
    let button = labelled_button(
        theme,
        live.then_some(key.as_str()),
        ButtonLook::Plain,
        glyph(icons.add, theme.button_glyph, INK),
        &other,
        pressed,
    );
    inert_unless(live, button)
}

pub(super) fn close_button(
    intl: &Intl,
    theme: Theme,
    icons: &DeviceInfoIcons,
    live: bool,
    pressed: Option<&str>,
) -> Node {
    let close = format_message!(
        intl,
        default_message: "Close",
        description: "Device-info Wi-Fi setup, a button that leaves the setup screen while the device is still on its current network, which it stays on; keep it short",
    );
    let key = ListKey::Close.key();
    let button = labelled_button(
        theme,
        live.then_some(key.as_str()),
        ButtonLook::Plain,
        glyph(icons.close, theme.button_glyph, INK),
        &close,
        pressed,
    );
    inert_unless(live, button)
}

pub(super) fn cable_hint(intl: &Intl, theme: Theme) -> Node {
    let hint = format_message!(
        intl,
        default_message: "or connect the Ethernet cable",
        description: "Device-info Wi-Fi setup, a quiet line under the switch between setting up on the device and in a web browser, or on a small screen at the foot of the network list or under the words beside the QR code: the wired alternative on a board with an Ethernet port",
    );
    text(
        hint,
        style(
            theme.label_size,
            QUIET_INK,
            FontWeight::REGULAR,
            theme.layout.align(),
        ),
    )
}

/// What a row says of its network beside its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RowStanding {
    Other,
    Saved,
    Connected,
    /// A join to it is under way.
    Joining,
}

fn network_row(
    intl: &Intl,
    theme: Theme,
    icons: &DeviceInfoIcons,
    network: &WifiScanEntry,
    standing: RowStanding,
    pressed: Option<&str>,
) -> Node {
    let key = match standing {
        RowStanding::Joining => ListKey::StopJoin,
        RowStanding::Other | RowStanding::Saved | RowStanding::Connected => {
            ListKey::network(network)
        }
    }
    .key();
    let name = text(
        network.ssid.as_str(),
        TextStyle {
            text_overflow: TextOverflow::Ellipsis,
            ..style(
                theme.row_text_size,
                INK,
                FontWeight::REGULAR,
                TextAlign::Left,
            )
        },
    );
    let note = match standing {
        RowStanding::Other => None,
        RowStanding::Saved => Some(format_message!(
            intl,
            default_message: "Saved",
            description: "Device-info Wi-Fi list, a quiet note at the end of a network's row: the device has this network's password saved and joins it without asking; keep it as short as the English",
        )),
        RowStanding::Connected => Some(format_message!(
            intl,
            default_message: "Connected",
            description: "Device-info Wi-Fi list, a quiet note at the end of a network's row: the device is on this network now, and stays on it while the list is open; keep it as short as the English",
        )),
        RowStanding::Joining => Some(format_message!(
            intl,
            default_message: "Connecting…",
            description: "Device-info Wi-Fi list, a quiet note in a network's row beside a spinner, before Stop: the device is joining this network now; keep it as short as the English",
        )),
    };
    let spinner = (standing == RowStanding::Joining).then(|| spinner(theme));
    let note = note.map(|note| {
        let label = text(
            &note,
            style(
                theme.label_size,
                QUIET_INK,
                FontWeight::REGULAR,
                TextAlign::Left,
            ),
        );
        col(
            PropsData::default(),
            [fixed_height(2.0 * drop_of(theme, &note)), label],
        )
    });
    let end = row_end(intl, theme, icons, network, standing);
    // The network the device is on has nothing to join.
    let live = standing != RowStanding::Connected;
    let touch = live.then(|| touchable(&key, fill_insets(), []));
    control_row(
        theme,
        live && pressed == Some(key.as_str()),
        std::iter::once(dropped(theme, &network.ssid, name))
            .chain(spinner)
            .chain(note)
            .chain(end)
            .chain(touch)
            .collect(),
    )
}

/// The lock and signal, or for the network being joined the Stop its touch means.
fn row_end(
    intl: &Intl,
    theme: Theme,
    icons: &DeviceInfoIcons,
    network: &WifiScanEntry,
    standing: RowStanding,
) -> Vec<Node> {
    if standing == RowStanding::Joining {
        let stop = format_message!(
            intl,
            default_message: "Stop",
            description: "Device-info Wi-Fi list, at the end of the row of the network the device is joining: a tap stops the join, and the device goes back to the network it was on; keep it as short as the English",
        );
        return vec![text(
            &stop,
            style(theme.label_size, INK, FontWeight::BOLD, TextAlign::Left),
        )];
    }
    let lock = if network.secured {
        icons.lock_closed
    } else {
        icons.lock_open
    };
    // One slot as wide as the widest signal glyph keeps the lock still.
    let signal_slot = [
        icons.wifi_signal_problem,
        icons.wifi_signal_low,
        icons.wifi_signal_fair,
        icons.wifi_signal_strong,
    ]
    .map(|icon| glyph_width(icon, theme.glyph))
    .into_iter()
    .fold(0.0, f32::max);
    let signal = col(
        PropsData {
            width: signal_slot,
            cross_align: CrossAlign::Center,
            ..PropsData::default()
        },
        [glyph(
            signal_icon(icons, SignalStrength::new(network.signal_dbm)),
            theme.glyph,
            TRANSPARENT,
        )],
    );
    vec![glyph(lock, theme.lock_glyph, INK), signal]
}

fn placeholder_rows(intl: &Intl, theme: Theme) -> Vec<Node> {
    let looking = format_message!(
        intl,
        default_message: "Looking for networks…",
        description: "Device-info Wi-Fi list, shown in place of the networks while a scan has found none; the device keeps looking",
    );
    let first = control_row(
        theme,
        false,
        vec![dropped(
            theme,
            &looking,
            text(
                &looking,
                style(
                    theme.row_text_size,
                    QUIET_INK,
                    FontWeight::REGULAR,
                    TextAlign::Left,
                ),
            ),
        )],
    );
    // Uneven, so the bars read as names.
    let bars = [10.0, 14.0, 8.0, 12.0].into_iter().map(|chars| {
        control_row(
            theme,
            false,
            vec![Node::Skeleton(SkeletonData {
                kind: SkeletonKind::Text,
                chars,
                font_size: font_px(theme.row_text_size),
                color: PLACEHOLDER,
                ..SkeletonData::default()
            })],
        )
    });
    std::iter::once(first)
        .chain(bars)
        .take(theme.rows.get())
        .collect()
}

/// Rows of a network row's shape, with bars where its name and glyphs would be.
fn skeleton_rows(theme: Theme) -> Vec<Node> {
    let glyphs = theme.lock_glyph + theme.row_gap + theme.glyph;
    // Uneven, so the bars read as names.
    [12.0, 8.0, 14.0, 10.0]
        .into_iter()
        .cycle()
        .take(theme.rows.get())
        .map(|chars| {
            control_row(
                theme,
                false,
                vec![
                    grow_with(Node::Skeleton(SkeletonData {
                        kind: SkeletonKind::Text,
                        chars,
                        font_size: font_px(theme.row_text_size),
                        color: PLACEHOLDER,
                        ..SkeletonData::default()
                    })),
                    Node::Skeleton(SkeletonData {
                        kind: SkeletonKind::Placeholder,
                        width: glyphs,
                        height: theme.glyph,
                        color: PLACEHOLDER,
                        ..SkeletonData::default()
                    }),
                ],
            )
        })
        .collect()
}

/// `node` taking the row's spare width, so what follows it sits at the row's end.
fn grow_with(node: Node) -> Node {
    col(
        PropsData {
            flex: 1.0,
            width: 1.0,
            ..PropsData::default()
        },
        [node],
    )
}

fn ghost_row(theme: Theme) -> Node {
    row(
        PropsData {
            height: theme.control,
            background: GHOST_ROW,
            border_radius: theme.radius,
            ..PropsData::default()
        },
        [],
    )
}

#[expect(
    clippy::cast_precision_loss,
    reason = "a font size, a few dozen pixels"
)]
fn font_px(size: u32) -> f32 {
    size as f32
}

pub(super) fn control_row(theme: Theme, pressed: bool, children: Vec<Node>) -> Node {
    row(
        PropsData {
            height: theme.control,
            padding: theme.row_inset,
            gap: theme.row_gap,
            cross_align: CrossAlign::Center,
            background: if pressed {
                CONTROL_PRESSED
            } else {
                CONTROL_FILL
            },
            border_radius: theme.radius,
            ..PropsData::default()
        },
        children,
    )
}

fn pager(intl: &Intl, theme: Theme, page: Page<'_>, pressed: Option<&str>, height: f32) -> Node {
    let position = format_message!(
        intl,
        default_message: "{page} / {count}",
        description: "Device-info Wi-Fi list, between the pager's arrows: the page shown and how many pages there are",
        values: { page: (page.index + 1) as u64, count: page.count as u64 },
    );
    let arrow = |which| arrow(theme, page, which, pressed);
    col(
        PropsData {
            width: theme.control,
            height,
            justify_content: Justify::SpaceBetween,
            cross_align: CrossAlign::Center,
            ..PropsData::default()
        },
        [
            arrow(Arrow::Previous),
            text(
                &position,
                style(
                    theme.label_size,
                    QUIET_INK,
                    FontWeight::REGULAR,
                    TextAlign::Center,
                ),
            ),
            arrow(Arrow::Next),
        ],
    )
}

/// An arrow with no page to turn to reads dead; one the list holds still only takes no touch.
fn arrow(theme: Theme, page: Page<'_>, arrow: Arrow, pressed: Option<&str>) -> Node {
    let has_page = arrow.target(page).is_some();
    let size = theme.chevron;
    let (tip, ends) = match arrow {
        Arrow::Previous => (size * 0.25, size * 0.75),
        Arrow::Next => (size * 0.75, size * 0.25),
    };
    let chevron = canvas(
        PropsData {
            width: size,
            height: size,
            ..PropsData::default()
        },
        [Draw::Path {
            points: vec![(0.0, ends), (size / 2.0, tip), (size, ends)],
            paint: PathPaint::Stroke {
                color: if has_page {
                    INK
                } else {
                    INK.with_alpha(DEAD_ARROW_ALPHA)
                },
                width: size / 8.0,
                dash: None,
            },
            closed: false,
            interpolation: Interpolation::Linear,
        }],
    );
    chip(theme, &ListKey::Arrow(arrow), has_page, pressed, chevron)
}

/// Between a button's glyph and its label, on either panel.
const BUTTON_GAP: f32 = 10.0;

/// A control's glyph and label, held
/// when `key` is the one under a finger.
/// Without a `key` it takes no touch.
pub(super) fn labelled_button(
    theme: Theme,
    key: Option<&str>,
    look: ButtonLook,
    lead: Node,
    label: &str,
    pressed: Option<&str>,
) -> Node {
    let held = key.is_some() && key == pressed;
    let (fill, ink, weight) = match look {
        ButtonLook::Plain => (
            if held { CONTROL_PRESSED } else { CONTROL_FILL },
            INK,
            FontWeight::REGULAR,
        ),
        ButtonLook::Primary => (
            if held { PRIMARY_PRESSED } else { PRIMARY },
            INK,
            FontWeight::BOLD,
        ),
        ButtonLook::Inactive => (CONTROL_FILL, QUIET_INK, FontWeight::BOLD),
    };
    let words = text(
        label,
        style(theme.button_text_size, ink, weight, TextAlign::Left),
    );
    let mut children = vec![
        lead,
        col(
            PropsData::default(),
            [fixed_height(2.0 * theme.label_drop), words],
        ),
    ];
    if let Some(key) = key {
        children.push(touchable(key, fill_insets(), []));
    }
    row(
        PropsData {
            height: theme.control,
            padding: theme.button_inset,
            gap: BUTTON_GAP,
            cross_align: CrossAlign::Center,
            background: fill,
            border_radius: theme.radius,
            ..PropsData::default()
        },
        children,
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ButtonLook {
    Plain,
    /// The screen's one action, live.
    Primary,
    /// That action, before it can run.
    Inactive,
}

fn chip(theme: Theme, target: &ListKey, live: bool, pressed: Option<&str>, content: Node) -> Node {
    let key = target.key();
    let mut children = vec![content];
    if live {
        children.push(touchable(&key, fill_insets(), []));
    }
    col(
        PropsData {
            width: theme.control,
            height: theme.control,
            justify_content: Justify::Center,
            cross_align: CrossAlign::Center,
            background: if live && pressed == Some(key.as_str()) {
                CONTROL_PRESSED
            } else {
                CONTROL_FILL
            },
            border_radius: theme.radius,
            ..PropsData::default()
        },
        children,
    )
}

pub(super) fn browser_way(
    intl: &Intl,
    theme: Theme,
    browser: &BrowserSetup,
    foot: Option<Node>,
) -> Node {
    let (code, words) = match browser {
        BrowserSetup::JoinAp { ssid } => {
            let join = format_message!(
                intl,
                default_message: "Join this Wi-Fi from your{br}phone or computer",
                description: "Device-info Wi-Fi setup, headline beside the QR code that joins another device to this device's setup network; the network's name is shown below it, under a label. br breaks the headline onto a second line; place it to split it into two even lines",
                values: { br: "\n" },
            );
            let then = format_message!(
                intl,
                default_message: "The setup then opens in its web browser",
                description: "Device-info Wi-Fi setup, line under the headline: once the phone or computer joins the setup network, the setup opens in that phone's or computer's web browser",
            );
            let ssid_label = format_message!(
                intl,
                default_message: "Wi-Fi SSID",
                description: "Device-info label above the name of the Wi-Fi network joined or offered",
            );
            (
                wifi_join_payload(ssid),
                vec![
                    group(
                        theme,
                        vec![
                            headline(theme, &join),
                            text(
                                &then,
                                style(
                                    theme.label_size,
                                    QUIET_INK,
                                    FontWeight::REGULAR,
                                    TextAlign::Left,
                                ),
                            ),
                        ],
                    ),
                    labelled(theme, &ssid_label, ssid),
                ],
            )
        }
        BrowserSetup::Wizard { url } => {
            let not_opened = format_message!(
                intl,
                default_message: "Setup didn't open on its own?",
                description: "Device-info Wi-Fi setup, headline beside the QR code once a phone or computer has joined the device's setup network but its browser may not have opened the setup",
            );
            (url.clone(), address(intl, theme, &not_opened, url))
        }
        BrowserSetup::OverCable { url } => {
            let open = format_message!(
                intl,
                default_message: "Open the setup in a web browser",
                description: "Device-info Wi-Fi setup over the Ethernet cable, headline beside the QR code that opens the device's setup page",
            );
            (url.clone(), address(intl, theme, &open, url))
        }
    };
    beside_code(theme, qr_plate(theme, &code), words, foot)
}

/// `code` with `words` beside it, and `foot` under them.
fn beside_code(theme: Theme, code: Node, words: Vec<Node>, foot: Option<Node>) -> Node {
    // One child, so the column's gap comes once.
    let foot = foot.map(|foot| {
        col(
            PropsData {
                flex: 1.0,
                justify_content: Justify::End,
                ..PropsData::default()
            },
            [foot],
        )
    });
    // Both sides run the taller one's height: a foot ends level with the code,
    // or under words too long to fit beside it.
    row(
        PropsData {
            gap: theme.qr_gap,
            justify_content: Justify::Start,
            cross_align: CrossAlign::Stretch,
            ..PropsData::default()
        },
        [
            // So the code keeps its own height.
            col(PropsData::default(), [code]),
            // So long translations wrap.
            col(
                PropsData {
                    flex: 1.0,
                    width: 1.0,
                    gap: theme.group_gap,
                    ..PropsData::default()
                },
                words.into_iter().chain(foot),
            ),
        ],
    )
}

/// The browser's way while the setup AP comes up: a square where the code goes
/// and a bar where the network's name goes, beside a line saying it is starting.
pub(super) fn browser_starting(intl: &Intl, theme: Theme, foot: Option<Node>) -> Node {
    let starting = format_message!(
        intl,
        default_message: "Starting the setup Wi-Fi…",
        description: "Device-info Wi-Fi setup, a line beside the empty space for a QR code after 'Set up in a web browser' was picked while the device's own setup network is still coming up; the code and the network's name replace it once the network is up",
    );
    let square = theme.qr;
    let code = col(
        PropsData {
            width: square,
            height: square,
            background: PLACEHOLDER,
            border_radius: theme.radius,
            ..PropsData::default()
        },
        [],
    );
    let name = Node::Skeleton(SkeletonData {
        kind: SkeletonKind::Text,
        chars: 10.0,
        font_size: font_px(theme.value_size),
        color: PLACEHOLDER,
        ..SkeletonData::default()
    });
    beside_code(
        theme,
        code,
        vec![
            group(theme, vec![headline(theme, &starting)]),
            row(PropsData::default(), [name]),
        ],
        foot,
    )
}

fn address(intl: &Intl, theme: Theme, headline_text: &str, url: &str) -> Vec<Node> {
    let lead_in = format_message!(
        intl,
        default_message: "Scan the code or open this address",
        description: "Device-info Wi-Fi setup, a label above the setup page's address, which is printed under it beside the QR code that also opens the page; a complete phrase on its own",
    );
    vec![
        group(theme, vec![headline(theme, headline_text)]),
        // No trailing slash to type. The code keeps it.
        labelled(theme, &lead_in, url.trim_end_matches('/')),
    ]
}

fn headline(theme: Theme, t: &str) -> Node {
    text(
        t,
        style(theme.headline_size, INK, FontWeight::BOLD, TextAlign::Left),
    )
}

fn group(theme: Theme, lines: Vec<Node>) -> Node {
    col(
        PropsData {
            gap: theme.line_gap,
            ..PropsData::default()
        },
        lines,
    )
}

/// Set solid: the usual line height floats the larger value's letters low.
fn labelled(theme: Theme, label: &str, value: &str) -> Node {
    let solid = |size, ink| TextStyle {
        line_height: 1.15,
        ..style(size, ink, FontWeight::REGULAR, TextAlign::Left)
    };
    col(
        PropsData {
            gap: theme.tight_gap,
            ..PropsData::default()
        },
        [
            text(label, solid(theme.label_size, QUIET_INK)),
            text(value, solid(theme.value_size, VALUE_INK)),
        ],
    )
}

/// The plate's margin is the code's quiet zone.
fn qr_plate(theme: Theme, payload: &str) -> Node {
    let size = theme.qr - 2.0 * theme.qr_quiet;
    col(
        PropsData {
            padding: theme.qr_quiet,
            background: QR_LIGHT,
            border_radius: theme.radius,
            ..PropsData::default()
        },
        [Node::Canvas {
            props: PropsData {
                width: size,
                height: size,
                ..PropsData::default()
            },
            touch_key: None,
            draws: vec![Draw::Qr {
                x: 0.0,
                y: 0.0,
                size,
                style: QrStyle {
                    dark: QR_DARK,
                    light: QR_LIGHT,
                    quiet_zone: 0,
                },
                text: payload.to_owned(),
            }],
        }],
    )
}

fn signal_icon(icons: &DeviceInfoIcons, strength: SignalStrength) -> Icon {
    match strength {
        SignalStrength::Offline => icons.wifi_signal_problem,
        SignalStrength::Low => icons.wifi_signal_low,
        SignalStrength::Fair => icons.wifi_signal_fair,
        SignalStrength::Excellent => icons.wifi_signal_strong,
    }
}

fn glyph_width(icon: Icon, height: f32) -> f32 {
    let (width, authored_height) = icon.size;
    height * width / authored_height
}

/// A `TRANSPARENT` `color` keeps the icon's own colours.
pub(super) fn glyph(icon: Icon, height: f32, color: Color) -> Node {
    let width = glyph_width(icon, height);
    canvas(
        PropsData {
            width,
            height,
            ..PropsData::default()
        },
        [glyph_draw(icon, (0.0, 0.0), (width, height), color)],
    )
}

/// One turn of a glyph that spins while something is under way.
const SPIN_MS: u32 = 2_000;

/// One turn of the joining row's spinner.
const RING_SPIN_MS: u32 = 1_200;
/// How much of its ring the joining row's spinner covers.
const RING_SHARE: f32 = 0.25;

/// A ring with a turning arc, as tall as a row's glyphs, for a join under way.
fn spinner(theme: Theme) -> Node {
    let size = theme.lock_glyph;
    let width = size / 8.0;
    let centre = size / 2.0;
    let radius = centre - width / 2.0;
    let ring = |end: f32, color: Color| Draw::Arc {
        cx: centre,
        cy: centre,
        radius,
        start_angle: 0.0,
        end_angle: end,
        width,
        fill: ArcFill::Solid(color),
        segments: ArcSegments::Continuous,
        cap: ArcCap::Round,
    };
    canvas(
        PropsData {
            width: size,
            height: size,
            ..PropsData::default()
        },
        [
            ring(TAU, CONTROL_PRESSED),
            ring(TAU * RING_SHARE, PRIMARY).animate(
                AnimProperty::Rotate,
                0.0,
                TAU,
                RING_SPIN_MS,
                Easing::Linear,
                LoopMode::Forever,
            ),
        ],
    )
}

fn inert_unless(live: bool, node: Node) -> Node {
    if live {
        node
    } else {
        dimmed(INERT_BRIGHTNESS, node)
    }
}

/// [`glyph`] turning about its centre for as long as it is drawn,
/// on a canvas as wide as its diagonal, which clips no angle of it.
fn spinning_glyph(icon: Icon, height: f32, color: Color) -> Node {
    let width = glyph_width(icon, height);
    let side = width.hypot(height);
    canvas(
        PropsData {
            width: side,
            height: side,
            ..PropsData::default()
        },
        [glyph_draw(
            icon,
            ((side - width) / 2.0, (side - height) / 2.0),
            (width, height),
            color,
        )
        .animate(
            AnimProperty::Rotate,
            0.0,
            // The way its arrows point.
            -std::f32::consts::TAU,
            SPIN_MS,
            Easing::Linear,
            LoopMode::Forever,
        )],
    )
}

fn glyph_draw(icon: Icon, (x, y): (f32, f32), (w, h): (f32, f32), color: Color) -> Draw {
    Draw::Svg {
        x,
        y,
        w,
        h,
        color,
        icon_id: icon.id,
        anti_alias: true,
        fills: Vec::new(),
    }
}

pub(super) fn grown(style: TextStyle) -> StyleResult {
    StyleResult(
        style,
        PropsData {
            flex: 1.0,
            width: 1.0,
            ..PropsData::default()
        },
        SpanOverrides::default(),
    )
}

/// Grown from a pixel, not its own width, so a long label ellipsises.
/// The control centres the whole column, so the spacer moves the label half its height.
pub(super) fn dropped(theme: Theme, words: &str, label: Node) -> Node {
    col(
        PropsData {
            flex: 1.0,
            width: 1.0,
            ..PropsData::default()
        },
        [fixed_height(2.0 * drop_of(theme, words)), label],
    )
}

pub(super) fn drop_of(theme: Theme, words: &str) -> f32 {
    // The SC face's glyphs fill the line box, so they already sit low.
    if words.chars().any(|c| SC_SCRIPTS.contains(&c.script())) {
        0.0
    } else {
        theme.label_drop
    }
}

pub(super) fn gap_of(width: f32) -> Node {
    col(
        PropsData {
            width,
            ..PropsData::default()
        },
        [],
    )
}

pub(super) fn grow() -> Node {
    col(
        PropsData {
            flex: 1.0,
            ..PropsData::default()
        },
        [],
    )
}

pub(super) fn fill_insets() -> PropsData {
    PropsData {
        inset_top: 0.0,
        inset_right: 0.0,
        inset_bottom: 0.0,
        inset_left: 0.0,
        ..PropsData::default()
    }
}
