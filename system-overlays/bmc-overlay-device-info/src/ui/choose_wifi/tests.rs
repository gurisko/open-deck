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

use std::time::Instant;

use bmc_render::renderer::test_support::ShapingRecorder;
use bmc_render::ui::Node;
use bmc_system_overlay::{
    AccessPoint, FrameKind, OverlayFrame, TouchEvent, WifiNetworkId, WifiScanEntry,
};

use super::super::tests::{children, distinct_icons, english, icon_ids, qr_payloads, texts};
use super::theme::CONTROL_PRESSED;
use super::{Arrow, ListKey, ManualKey, Theme, wifi_join_payload};
use crate::fixtures;
use crate::ui::{
    BrowserSetup, DeviceInfoFrame, DeviceInfoRenderState, DeviceInfoView, FailedJoin, FlowKind,
    JoinFailure, LanguageSwitch, Leaving, ManualScreen, ManualTap, ManualWifi, SetupMode,
    SetupWays, Uplinks, WifiTap, build_device_info_tree, render_device_info, tier_for,
};
use crate::wifi_list::WifiList;

const DECK_PANEL: (u32, u32) = (1_280, 480);
const COMPACT_PANEL: (u32, u32) = (480, 320);
const SETUP_SSID: &str = "Deck setup";
const SETUP_URL: &str = "http://10.0.0.21/";
const CABLE_HINT: &str = "or connect the Ethernet cable";
const BOTH: Uplinks = Uplinks {
    wifi: true,
    ethernet: true,
};

/// `count` networks named `Net 0`… strongest first, every other one secured.
fn networks(count: u32) -> WifiList {
    WifiList::new(
        (0..count).map(|i| WifiScanEntry {
            id: WifiNetworkId::new(i),
            ssid: format!("Net {i}"),
            signal_dbm: -40 - i32::try_from(i).expect("BUG: a test list is short"),
            secured: i % 2 == 0,
        }),
        None,
    )
}

fn setup_ap() -> AccessPoint {
    AccessPoint {
        ssid: SETUP_SSID.to_owned(),
        setup_url: SETUP_URL.to_owned(),
    }
}

fn browser(joined: bool) -> BrowserSetup {
    BrowserSetup::through(&setup_ap(), joined)
}

fn over_cable() -> BrowserSetup {
    BrowserSetup::through(
        &AccessPoint {
            ssid: String::new(),
            setup_url: SETUP_URL.to_owned(),
        },
        false,
    )
}

/// Both ways offered, `shown` in use.
fn both(browser: BrowserSetup, shown: SetupMode) -> SetupWays {
    SetupWays::Both { browser, shown }
}

/// The list, with the browser's way a switch away.
fn on_device() -> SetupWays {
    both(browser(false), SetupMode::OnDevice)
}

fn tree(networks: WifiList, page: usize, ways: SetupWays) -> Node {
    tree_at(DECK_PANEL, Uplinks::WIFI_ONLY, networks, page, ways)
}

/// On the compact panel.
fn tree_on(uplinks: Uplinks, networks: WifiList, page: usize, ways: SetupWays) -> Node {
    tree_at(COMPACT_PANEL, uplinks, networks, page, ways)
}

fn tree_at(
    panel: (u32, u32),
    uplinks: Uplinks,
    networks: WifiList,
    page: usize,
    ways: SetupWays,
) -> Node {
    tree_failing(panel, uplinks, networks, page, ways, None)
}

/// The list after a join to Net 0 did not work.
fn tree_after_a_failed_join(ways: SetupWays) -> Node {
    tree_failing(
        DECK_PANEL,
        Uplinks::WIFI_ONLY,
        networks(2),
        0,
        ways,
        Some(FailedJoin {
            ssid: Some("Net 0".to_owned()),
            why: JoinFailure::Failed,
        }),
    )
}

fn tree_failing(
    panel: (u32, u32),
    uplinks: Uplinks,
    networks: WifiList,
    page: usize,
    ways: SetupWays,
    failure: Option<FailedJoin>,
) -> Node {
    tree_in_flow(
        FlowKind::FirstBoot,
        panel,
        uplinks,
        networks,
        page,
        ways,
        failure,
    )
}

fn tree_in_flow(
    flow_kind: FlowKind,
    panel: (u32, u32),
    uplinks: Uplinks,
    networks: WifiList,
    page: usize,
    ways: SetupWays,
    failure: Option<FailedJoin>,
) -> Node {
    build_device_info_tree(
        &english(),
        &DeviceInfoView::ChooseWifi {
            networks,
            page,
            refreshing: false,
            loading: false,
            ways,
            uplinks,
            failure,
            joining: None,
        },
        &distinct_icons(),
        tier_for(panel),
        panel,
        "Braiins Deck",
        flow_kind,
        None,
        None,
        None,
    )
    .expect("BUG: the network list builds a tree")
}

fn touch_keys(node: &Node) -> Vec<String> {
    let mut out = Vec::new();
    if let Node::Canvas {
        touch_key: Some(key),
        ..
    } = node
    {
        out.push(key.clone());
    }
    for kid in children(node).unwrap_or_default() {
        out.extend(touch_keys(kid));
    }
    out
}

/// The pager arrows the tree takes touches on.
fn arrows(node: &Node) -> Vec<Arrow> {
    touch_keys(node)
        .iter()
        .filter_map(|key| match ListKey::parse(key)? {
            ListKey::Arrow(arrow) => Some(arrow),
            ListKey::Network { .. }
            | ListKey::Refresh
            | ListKey::Mode(_)
            | ListKey::DismissFailure
            | ListKey::OtherNetwork
            | ListKey::Close
            | ListKey::KeepNetwork
            | ListKey::LeaveNetwork
            | ListKey::StopJoin => None,
        })
        .collect()
}

/// The ways the switch takes touches on.
fn mode_targets(node: &Node) -> Vec<SetupMode> {
    touch_keys(node)
        .iter()
        .filter_map(|key| match ListKey::parse(key)? {
            ListKey::Mode(mode) => Some(mode),
            ListKey::Network { .. }
            | ListKey::Refresh
            | ListKey::Arrow(_)
            | ListKey::DismissFailure
            | ListKey::OtherNetwork
            | ListKey::Close
            | ListKey::KeepNetwork
            | ListKey::LeaveNetwork
            | ListKey::StopJoin => None,
        })
        .collect()
}

fn secured_key(ssid: &str) -> String {
    let ssid = ssid.to_owned();
    ListKey::Network {
        ssid,
        secured: true,
    }
    .key()
}

fn arrow_key(arrow: Arrow) -> String {
    ListKey::Arrow(arrow).key()
}

#[test]
fn the_browser_code_joins_the_setup_network_until_a_client_has() {
    let joining = tree(networks(2), 0, both(browser(false), SetupMode::Browser));
    assert_eq!(qr_payloads(&joining), ["WIFI:S:Deck setup;T:nopass;;"]);
    let joined = tree(networks(2), 0, both(browser(true), SetupMode::Browser));
    assert_eq!(qr_payloads(&joined), [SETUP_URL]);
}

#[test]
fn the_device_way_shows_the_list_and_no_code() {
    let screen = tree(networks(2), 0, on_device());
    assert_eq!(qr_payloads(&screen), Vec::<String>::new());
    assert!(touch_keys(&screen).contains(&secured_key("Net 0")));
}

#[test]
fn the_browser_way_shows_no_list() {
    let screen = tree(networks(2), 0, both(browser(false), SetupMode::Browser));
    let keys = touch_keys(&screen);
    assert!(!keys.contains(&secured_key("Net 0")), "{keys:?}");
    assert!(!keys.contains(&ListKey::Refresh.key()), "{keys:?}");
}

/// The setup AP coming up, `shown` in use.
fn starting(shown: SetupMode) -> SetupWays {
    SetupWays::ApStarting {
        shown,
        staying_on: None,
    }
}

/// How many loading placeholders `node` draws.
fn skeletons(node: &Node) -> usize {
    let own = usize::from(matches!(node, Node::Skeleton(_)));
    own + children(node)
        .unwrap_or_default()
        .iter()
        .map(skeletons)
        .sum::<usize>()
}

#[test]
fn before_its_ap_is_up_the_browsers_way_can_be_picked() {
    for panel in [DECK_PANEL, COMPACT_PANEL] {
        let screen = tree_at(
            panel,
            Uplinks::WIFI_ONLY,
            networks(2),
            0,
            starting(SetupMode::OnDevice),
        );
        assert_eq!(mode_targets(&screen), [SetupMode::Browser], "{panel:?}");
    }
}

#[test]
fn the_browsers_way_starting_holds_places_for_the_code_and_the_network() {
    for panel in [DECK_PANEL, COMPACT_PANEL] {
        let screen = tree_at(
            panel,
            Uplinks::WIFI_ONLY,
            networks(2),
            0,
            starting(SetupMode::Browser),
        );
        let words = texts(&screen);
        assert!(
            words.iter().any(|t| t == "Starting the setup Wi-Fi…"),
            "{panel:?}: {words:?}"
        );
        assert_eq!(qr_payloads(&screen), Vec::<&str>::new(), "{panel:?}");
        assert_eq!(skeletons(&screen), 1, "{panel:?}: the network's name");
        assert!(
            !touch_keys(&screen).contains(&secured_key("Net 0")),
            "{panel:?}: no list beside it"
        );
    }
}

#[test]
fn the_browsers_way_starting_switches_back_to_the_list() {
    let screen = tree(networks(2), 0, starting(SetupMode::Browser));
    assert_eq!(mode_targets(&screen), [SetupMode::OnDevice]);
}

fn staying_on(leaving: Leaving) -> SetupWays {
    SetupWays::StayingOn {
        network: "Net 1".to_owned(),
        leaving,
    }
}

#[test]
fn staying_on_the_phones_way_is_offered_without_waiting() {
    for panel in [DECK_PANEL, COMPACT_PANEL] {
        let screen = tree_at(
            panel,
            Uplinks::WIFI_ONLY,
            networks(2),
            0,
            staying_on(Leaving::Not),
        );
        let words = texts(&screen);
        assert!(
            words
                .iter()
                .any(|t| t.replace('\n', " ") == "Set up in a web browser"),
            "{panel:?}: the segment keeps its name: {words:?}"
        );
        assert_eq!(mode_targets(&screen), [SetupMode::Browser], "{panel:?}");
    }
}

#[test]
fn staying_on_the_list_offers_close() {
    for panel in [DECK_PANEL, COMPACT_PANEL] {
        let screen = tree_at(
            panel,
            Uplinks::WIFI_ONLY,
            networks(2),
            0,
            staying_on(Leaving::Not),
        );
        assert!(
            touch_keys(&screen).contains(&ListKey::Close.key()),
            "{panel:?}"
        );
    }
}

#[test]
fn once_the_setup_ap_is_asked_for_off_a_network_close_stays() {
    let screen = tree(
        networks(2),
        0,
        SetupWays::ApStarting {
            shown: SetupMode::Browser,
            staying_on: Some("Net 1".to_owned()),
        },
    );
    assert!(touch_keys(&screen).contains(&ListKey::Close.key()));
}

#[test]
fn before_the_first_scan_answers_the_list_holds_rows_without_words() {
    for panel in [DECK_PANEL, COMPACT_PANEL] {
        let loading = tree_loading(panel, WifiList::default());
        let words = texts(&loading);
        assert!(
            !words.iter().any(|t| t == "Looking for networks…"),
            "{panel:?}: {words:?}"
        );
        assert_eq!(
            skeletons(&loading),
            2 * 4,
            "{panel:?}: a name and glyphs, four rows"
        );
        assert!(
            touch_keys(&loading).contains(&ListKey::Refresh.key()),
            "{panel:?}"
        );
    }
}

#[test]
fn once_a_scan_answers_the_placeholder_rows_go() {
    let screen = tree(networks(2), 0, on_device());
    assert_eq!(skeletons(&screen), 0);
}

fn tree_loading(panel: (u32, u32), networks: WifiList) -> Node {
    build_device_info_tree(
        &english(),
        &DeviceInfoView::ChooseWifi {
            networks,
            page: 0,
            refreshing: false,
            loading: true,
            ways: on_device(),
            uplinks: Uplinks::WIFI_ONLY,
            failure: None,
            joining: None,
        },
        &distinct_icons(),
        tier_for(panel),
        panel,
        "Braiins Deck",
        FlowKind::WifiReconfiguration,
        None,
        None,
        None,
    )
    .expect("BUG: the network list builds a tree")
}

#[test]
fn reconfiguring_with_the_hotspot_up_offers_close_on_either_way() {
    for panel in [DECK_PANEL, COMPACT_PANEL] {
        for shown in [SetupMode::OnDevice, SetupMode::Browser] {
            let screen = tree_in_flow(
                FlowKind::WifiReconfiguration,
                panel,
                Uplinks::WIFI_ONLY,
                networks(2),
                0,
                both(browser(false), shown),
                None,
            );
            assert!(
                touch_keys(&screen).contains(&ListKey::Close.key()),
                "{panel:?} {shown:?}"
            );
        }
    }
}

#[test]
fn a_first_boot_with_the_hotspot_up_offers_no_close() {
    for shown in [SetupMode::OnDevice, SetupMode::Browser] {
        let screen = tree(networks(2), 0, both(browser(false), shown));
        assert!(
            !touch_keys(&screen).contains(&ListKey::Close.key()),
            "{shown:?}"
        );
    }
}

#[test]
fn the_question_names_the_network_the_device_would_leave() {
    for panel in [DECK_PANEL, COMPACT_PANEL] {
        let screen = tree_at(
            panel,
            Uplinks::WIFI_ONLY,
            networks(2),
            0,
            staying_on(Leaving::Asking),
        );
        assert!(
            texts(&screen).iter().any(|t| t
                == "The Deck will leave Net 1 and open its own network for your phone to join."),
            "{panel:?}"
        );
    }
}

#[test]
fn a_failed_join_while_staying_on_says_the_deck_is_still_on_its_network() {
    let words = texts(&tree_after_a_failed_join(staying_on(Leaving::Not)));
    assert!(
        words.iter().any(|t| t
            == "The Deck is still on Net 1. Check the password and that the network is in range, then try again."),
        "{words:?}"
    );
}

#[test]
fn a_failed_join_off_the_network_names_none_kept() {
    let words = texts(&tree_after_a_failed_join(on_device()));
    assert!(
        words
            .iter()
            .any(|t| t == "Check the password and that the network is in range, then try again."),
        "{words:?}"
    );
}

#[test]
fn a_saved_networks_row_says_so() {
    let list = networks(2).remembering([crate::wifi_list::SavedNetwork {
        id: WifiNetworkId::new(0),
        ssid: "Net 0".to_owned(),
        secured: true,
    }]);
    let words = texts(&tree(list, 0, on_device()));
    assert_eq!(
        words.iter().filter(|t| *t == "Saved").count(),
        1,
        "{words:?}"
    );
}

#[test]
fn the_network_the_device_stays_on_reads_connected_and_takes_no_tap() {
    let list = networks(2).connected_to(Some("Net 1".to_owned()));
    let screen = tree(list, 0, staying_on(Leaving::Not));
    assert!(texts(&screen).iter().any(|t| t == "Connected"));
    let open_row = ListKey::Network {
        ssid: "Net 1".to_owned(),
        secured: false,
    };
    assert!(!touch_keys(&screen).contains(&open_row.key()));
}

#[test]
fn only_the_way_not_in_use_takes_a_touch() {
    assert_eq!(
        mode_targets(&tree(networks(2), 0, on_device())),
        [SetupMode::Browser]
    );
    assert_eq!(
        mode_targets(&tree(
            networks(2),
            0,
            both(browser(false), SetupMode::Browser)
        )),
        [SetupMode::OnDevice]
    );
}

#[test]
fn a_printed_address_drops_the_trailing_slash_its_code_keeps() {
    let screen = tree(networks(2), 0, both(browser(true), SetupMode::Browser));
    assert_eq!(qr_payloads(&screen), [SETUP_URL]);
    let words = texts(&screen);
    assert!(words.iter().any(|t| t == "http://10.0.0.21"), "{words:?}");
}

#[test]
fn a_setup_over_the_cable_offers_its_address_rather_than_a_network_to_join() {
    let screen = tree_on(BOTH, networks(2), 0, both(over_cable(), SetupMode::Browser));
    assert_eq!(qr_payloads(&screen), [SETUP_URL]);
    let words = texts(&screen);
    assert!(
        words.iter().any(|t| t == "Open the setup in a web browser"),
        "{words:?}"
    );
    assert!(
        !words.iter().any(|t| t == "Setup didn't open on its own?"),
        "the cable has no AP a client could have joined: {words:?}"
    );
    let list = texts(&tree_on(
        BOTH,
        networks(2),
        0,
        both(over_cable(), SetupMode::OnDevice),
    ));
    assert!(
        !list.iter().any(|t| t == CABLE_HINT),
        "the cable is already the way in: {list:?}"
    );
}

#[test]
fn a_board_with_an_ethernet_port_offers_its_cable_on_either_way() {
    for ways in [
        on_device(),
        starting(SetupMode::OnDevice),
        starting(SetupMode::Browser),
        both(browser(false), SetupMode::Browser),
        both(browser(true), SetupMode::Browser),
    ] {
        let words = texts(&tree_on(BOTH, networks(2), 0, ways.clone()));
        assert!(words.iter().any(|t| t == CABLE_HINT), "{ways:?}: {words:?}");
    }
    let wifi_only = texts(&tree_on(Uplinks::WIFI_ONLY, networks(2), 0, on_device()));
    assert!(!wifi_only.iter().any(|t| t == CABLE_HINT), "{wifi_only:?}");
}

#[test]
fn on_the_compact_panel_the_cable_sits_once_at_the_foot_beside_the_code() {
    for joined in [false, true] {
        let mut recorder = ShapingRecorder::new(480.0, 320.0);
        render_device_info(
            &mut recorder,
            COMPACT_PANEL,
            &mut DeviceInfoRenderState::new(Instant::now()),
            &DeviceInfoView::ChooseWifi {
                networks: networks(2),
                page: 0,
                refreshing: false,
                loading: false,
                ways: both(browser(joined), SetupMode::Browser),
                uplinks: BOTH,
                failure: None,
                joining: None,
            },
            &english(),
            "Braiins Deck",
            FlowKind::FirstBoot,
            LanguageSwitch::Hidden,
            OverlayFrame::unlayered(FrameKind::Fresh),
        );
        let plate = recorder
            .rounded_rects
            .iter()
            .filter(|rect| (rect.w - rect.h).abs() < 0.5)
            .max_by(|a, b| a.w.total_cmp(&b.w))
            .expect("BUG: the code is drawn on its plate");
        let hints: Vec<_> = recorder
            .texts
            .iter()
            .map(|t| (t.text.as_str(), t.x, t.y))
            .chain(
                recorder
                    .paragraphs
                    .iter()
                    .map(|p| (p.text.as_str(), p.x, p.y)),
            )
            .filter(|(text, ..)| *text == CABLE_HINT)
            .collect();
        let [(_, x, y)] = hints[..] else {
            panic!("joined {joined}: the hint is drawn once, not {hints:?}");
        };
        // The recorder gives a line's top edge, so its foot is within two lines of it.
        let lines =
            2.0 * f32::from(u16::try_from(Theme::COMPACT.label_size).expect("BUG: a font size"));
        let bottom = plate.y + plate.h;
        assert!(
            x >= plate.x + plate.w && y > bottom - lines && y < bottom,
            "joined {joined}: the hint at ({x}, {y}) is not at the foot beside the code {plate:?}"
        );
    }
}

#[test]
fn the_join_code_escapes_what_the_wifi_form_reserves() {
    assert_eq!(
        wifi_join_payload(r#"a\b;c,d:e"f"#),
        r#"WIFI:S:a\\b\;c\,d\:e\"f;T:nopass;;"#
    );
}

#[test]
fn every_target_reads_back_from_its_key() {
    // Names that look like the key's own separators and the arrows' keys.
    for target in [
        ListKey::Network {
            ssid: "cafe:5G".to_owned(),
            secured: true,
        },
        ListKey::Network {
            ssid: "open:Cafe".to_owned(),
            secured: true,
        },
        ListKey::Network {
            ssid: "secured:Cafe".to_owned(),
            secured: false,
        },
        ListKey::Network {
            ssid: "wifi:page:next".to_owned(),
            secured: false,
        },
        ListKey::Network {
            ssid: "wifi:mode:browser".to_owned(),
            secured: true,
        },
        ListKey::Arrow(Arrow::Previous),
        ListKey::Arrow(Arrow::Next),
        ListKey::Refresh,
        ListKey::Mode(SetupMode::OnDevice),
        ListKey::Mode(SetupMode::Browser),
        ListKey::DismissFailure,
    ] {
        assert_eq!(ListKey::parse(&target.key()), Some(target.clone()));
    }
    assert_eq!(ListKey::parse("language:en"), None);
}

#[test]
fn a_list_that_fits_one_page_has_no_pager() {
    assert_eq!(arrows(&tree(networks(3), 0, on_device())), []);
}

#[test]
fn the_pager_offers_only_the_ways_that_lead_somewhere() {
    assert_eq!(arrows(&tree(networks(9), 0, on_device())), [Arrow::Next]);
    assert_eq!(
        arrows(&tree(networks(9), 2, on_device())),
        [Arrow::Previous]
    );
}

#[test]
fn a_secured_network_shows_the_closed_padlock_and_an_open_one_the_open_padlock() {
    let icons = distinct_icons();
    let drawn = icon_ids(&tree(networks(2), 0, on_device()));
    let count = |icon: crate::icons::Icon| {
        let id = icon.id.expect("BUG: test icons are registered");
        drawn.iter().filter(|drawn| **drawn == id).count()
    };
    assert_eq!(
        (count(icons.lock_closed), count(icons.lock_open)),
        (1, 1),
        "Net 0 is secured, Net 1 is open"
    );
}

#[test]
fn an_empty_list_says_the_device_keeps_looking_and_can_still_be_refreshed_or_typed_in() {
    let empty = tree(WifiList::default(), 0, starting(SetupMode::OnDevice));
    assert!(texts(&empty).iter().any(|t| t == "Looking for networks…"));
    assert_eq!(
        touch_keys(&empty),
        [
            ListKey::Mode(SetupMode::Browser).key(),
            ListKey::OtherNetwork.key(),
            ListKey::Refresh.key()
        ]
    );
}

fn render(state: &mut DeviceInfoRenderState, view: &DeviceInfoView) -> DeviceInfoFrame {
    render_on(DECK_PANEL, state, view)
}

fn render_on(
    panel: (u32, u32),
    state: &mut DeviceInfoRenderState,
    view: &DeviceInfoView,
) -> DeviceInfoFrame {
    #[expect(clippy::cast_precision_loss, reason = "panel sizes are small")]
    let mut recorder = ShapingRecorder::new(panel.0 as f32, panel.1 as f32);
    render_device_info(
        &mut recorder,
        panel,
        state,
        view,
        &english(),
        "Braiins Deck",
        FlowKind::FirstBoot,
        LanguageSwitch::Hidden,
        OverlayFrame::unlayered(FrameKind::Fresh),
    )
}

fn press_center_of(state: &mut DeviceInfoRenderState, key: &str) {
    let bounds = state
        .element_bounds(key)
        .unwrap_or_else(|| panic!("BUG: {key} was drawn"));
    state.push_touch(TouchEvent::Down {
        id: 0,
        x: f64::from(bounds.x + bounds.w / 2.0),
        y: f64::from(bounds.y + bounds.h / 2.0),
    });
}

fn list_view(page: usize) -> DeviceInfoView {
    DeviceInfoView::ChooseWifi {
        networks: WifiList::new(fixtures::scan(SETUP_SSID), Some(SETUP_SSID)),
        page,
        refreshing: false,
        loading: false,
        ways: on_device(),
        uplinks: Uplinks::WIFI_ONLY,
        failure: None,
        joining: None,
    }
}

#[test]
fn a_tap_on_a_row_picks_the_strongest_entry_of_its_name_and_lock() {
    let strongest = fixtures::scan(SETUP_SSID)
        .into_iter()
        .filter(|entry| entry.ssid == "HomeNet")
        .max_by_key(|entry| entry.signal_dbm)
        .expect("BUG: the fixture scan has HomeNet");
    let mut state = DeviceInfoRenderState::new(Instant::now());
    let view = list_view(0);
    render(&mut state, &view);
    press_center_of(&mut state, &secured_key("HomeNet"));
    state.push_touch(TouchEvent::Up { id: 0 });
    assert_eq!(
        render(&mut state, &view).wifi_tap,
        Some(WifiTap::Network { id: strongest.id })
    );
}

#[test]
fn a_tap_on_refresh_asks_for_a_fresh_scan() {
    let mut state = DeviceInfoRenderState::new(Instant::now());
    let view = list_view(0);
    render(&mut state, &view);
    press_center_of(&mut state, &ListKey::Refresh.key());
    state.push_touch(TouchEvent::Up { id: 0 });
    assert_eq!(render(&mut state, &view).wifi_tap, Some(WifiTap::Refresh));
}

#[test]
fn a_tap_on_the_next_arrow_asks_for_the_next_page() {
    let mut state = DeviceInfoRenderState::new(Instant::now());
    let view = list_view(0);
    render(&mut state, &view);
    press_center_of(&mut state, &arrow_key(Arrow::Next));
    state.push_touch(TouchEvent::Up { id: 0 });
    assert_eq!(
        render(&mut state, &view).wifi_tap,
        Some(WifiTap::ShowPage(1))
    );
}

#[test]
fn a_tap_on_the_previous_arrow_turns_back_from_the_page_shown() {
    let mut state = DeviceInfoRenderState::new(Instant::now());
    // Past the end: the list shows its last page, the third.
    let view = list_view(9);
    render(&mut state, &view);
    press_center_of(&mut state, &arrow_key(Arrow::Previous));
    state.push_touch(TouchEvent::Up { id: 0 });
    assert_eq!(
        render(&mut state, &view).wifi_tap,
        Some(WifiTap::ShowPage(1))
    );
}

#[test]
fn a_finger_landing_on_a_row_picks_nothing_before_it_lifts() {
    let mut state = DeviceInfoRenderState::new(Instant::now());
    let view = list_view(0);
    render(&mut state, &view);
    press_center_of(&mut state, &secured_key("HomeNet"));
    assert_eq!(render(&mut state, &view).wifi_tap, None);
}

#[test]
fn a_finger_landing_on_a_row_draws_it_held_in_that_frame() {
    let mut state = DeviceInfoRenderState::new(Instant::now());
    let view = list_view(0);
    render(&mut state, &view);
    let key = secured_key("HomeNet");
    let row = state
        .element_bounds(&key)
        .unwrap_or_else(|| panic!("BUG: {key} was drawn"));
    press_center_of(&mut state, &key);
    #[expect(clippy::cast_precision_loss, reason = "panel sizes are small")]
    let mut recorder = ShapingRecorder::new(DECK_PANEL.0 as f32, DECK_PANEL.1 as f32);
    render_device_info(
        &mut recorder,
        DECK_PANEL,
        &mut state,
        &view,
        &english(),
        "Braiins Deck",
        FlowKind::FirstBoot,
        LanguageSwitch::Hidden,
        OverlayFrame::unlayered(FrameKind::Fresh),
    );
    assert!(
        recorder
            .rounded_rects
            .iter()
            .any(|drawn| drawn.color == CONTROL_PRESSED
                && drawn.y <= row.y
                && drawn.y + drawn.h >= row.y + row.h),
        "the frame the finger lands in draws its row held: {:?}",
        recorder.rounded_rects
    );
}

fn compact_tap(view: &DeviceInfoView, key: &str) -> Option<WifiTap> {
    let mut state = DeviceInfoRenderState::new(Instant::now());
    render_on(COMPACT_PANEL, &mut state, view);
    press_center_of(&mut state, key);
    state.push_touch(TouchEvent::Up { id: 0 });
    render_on(COMPACT_PANEL, &mut state, view).wifi_tap
}

#[test]
fn on_the_compact_panel_other_at_the_foot_opens_the_form() {
    assert_eq!(
        compact_tap(&list_view(0), &ListKey::OtherNetwork.key()),
        Some(WifiTap::OtherNetwork)
    );
}

#[test]
fn on_the_compact_panel_the_forms_networks_button_leaves_it() {
    let form = DeviceInfoView::ManualWifi(ManualWifi::blank());
    assert_eq!(
        compact_tap(&form, &ManualKey::ToNetworks.key()),
        Some(WifiTap::Manual(ManualTap::ToNetworks))
    );
}

#[test]
fn on_the_compact_panel_the_pickers_back_button_leaves_it() {
    let picker = DeviceInfoView::ManualWifi(ManualWifi {
        screen: ManualScreen::Security,
        ..ManualWifi::blank()
    });
    assert_eq!(
        compact_tap(&picker, &ManualKey::KeepSecurity.key()),
        Some(WifiTap::Manual(ManualTap::KeepSecurity))
    );
}

/// The list while a join to `ssid` runs, on either panel.
fn joining_tree(panel: (u32, u32), networks: WifiList, ways: SetupWays, ssid: &str) -> Node {
    build_device_info_tree(
        &english(),
        &DeviceInfoView::ChooseWifi {
            networks,
            page: 0,
            refreshing: false,
            loading: false,
            ways,
            uplinks: Uplinks::WIFI_ONLY,
            failure: None,
            joining: Some(ssid.to_owned()),
        },
        &distinct_icons(),
        tier_for(panel),
        panel,
        "Braiins Deck",
        FlowKind::WifiReconfiguration,
        None,
        None,
        None,
    )
    .expect("BUG: the network list builds a tree")
}

#[test]
fn the_row_being_joined_reads_connecting_in_place_of_its_note() {
    let list = networks(2).remembering([crate::wifi_list::SavedNetwork {
        id: WifiNetworkId::new(0),
        ssid: "Net 0".to_owned(),
        secured: true,
    }]);
    let words = texts(&joining_tree(DECK_PANEL, list, on_device(), "Net 0"));
    assert!(words.iter().any(|t| t == "Connecting…"), "{words:?}");
    assert!(!words.iter().any(|t| t == "Saved"), "{words:?}");
}

#[test]
fn while_a_join_runs_only_the_rows_and_the_pager_take_a_touch() {
    for panel in [DECK_PANEL, COMPACT_PANEL] {
        // Paged, with Close and the phone's way offered.
        let screen = joining_tree(panel, networks(9), staying_on(Leaving::Not), "Net 0");
        let held: Vec<_> = touch_keys(&screen)
            .iter()
            .filter_map(|key| ListKey::parse(key))
            .filter(|key| {
                !matches!(
                    key,
                    ListKey::Network { .. } | ListKey::Arrow(_) | ListKey::StopJoin
                )
            })
            .collect();
        assert_eq!(held, [], "{panel:?}");
    }
}

#[test]
fn the_row_being_joined_stops_the_join() {
    for panel in [DECK_PANEL, COMPACT_PANEL] {
        let screen = joining_tree(panel, networks(3), on_device(), "Net 0");
        let keys = touch_keys(&screen);
        assert!(
            keys.contains(&ListKey::StopJoin.key())
                && !keys.iter().any(|key| key.ends_with("Net 0")),
            "{panel:?}: {keys:?}"
        );
    }
}

#[test]
fn the_row_being_joined_says_stop() {
    let words = texts(&joining_tree(DECK_PANEL, networks(3), on_device(), "Net 0"));
    assert!(words.iter().any(|t| t == "Stop"), "{words:?}");
}

#[test]
fn the_other_rows_take_a_touch_while_a_join_runs() {
    let screen = joining_tree(DECK_PANEL, networks(3), on_device(), "Net 0");
    let keys = touch_keys(&screen);
    assert!(keys.iter().any(|key| key.ends_with("Net 1")), "{keys:?}");
}
