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

use bmc_forge_ui::{Availability, Theme};
use bmc_render::ui::{Node, SvgId, TextStyle, TextTransform, interaction_keys};
use bmc_system_overlay::RestartDeclined;

use super::RequestView;
use super::alarms::{AlarmData, AlarmListView};
use super::confirm::{CANCEL_KEY, CONFIRM_KEY, ConfirmView, Question};
use super::system::{RESTART_KEY, RestartHint, SystemView};
use super::{
    Category, Connection, ForgeIcons, NetworkPage, NetworkStatus, RECONFIGURE_KEY, RETRY_NOW_KEY,
    ReconfigureHint, STOP_HOTSPOT_KEY, STOP_JOIN_KEY, SettingsScreen,
};
use crate::ui::test_support::{answers, english, paragraphs, shows, style_of, texts};

/// `status`, for as long as a test's page holds it.
fn held(status: NetworkStatus) -> &'static NetworkStatus {
    Box::leak(Box::new(status))
}

fn network() -> NetworkPage<'static> {
    NetworkPage {
        saved: &[],
        saved_page: 0,
        manages_saved: true,
        joinable: &[],
        status: held(NetworkStatus::Connected("Home".to_owned())),
        ip: Some("192.168.1.42"),
        hostname: Some("braiins-deck"),
        hint: ReconfigureHint::Rest,
        hotspot_stops: false,
    }
}

/// The Network page in `status`, remembering `saved`.
fn in_status(status: NetworkStatus, saved: &'static [String]) -> Node {
    screen(
        Category::Network,
        true,
        NetworkPage {
            status: held(status),
            saved,
            joinable: Box::leak(vec![true; saved.len()].into_boxed_slice()),
            hotspot_stops: !saved.is_empty(),
            ..network()
        },
    )
}

fn remembered() -> &'static [String] {
    Box::leak(vec!["Home".to_owned(), "Office".to_owned()].into_boxed_slice())
}

fn retrying(seconds: u64) -> NetworkStatus {
    NetworkStatus::Retrying {
        ssid: "Home".to_owned(),
        seconds,
        wait: 30,
    }
}

fn screen(category: Category, alarms: bool, network: NetworkPage<'_>) -> Node {
    screen_asking(category, alarms, network, None)
}

fn screen_asking(
    category: Category,
    alarms: bool,
    network: NetworkPage<'_>,
    confirm: Option<&ConfirmView>,
) -> Node {
    let intl = english();
    SettingsScreen {
        intl: &intl,
        theme: &Theme::default(),
        width: 1_280.0,
        height: 480.0,
        category,
        categories: Category::offered(alarms, true),
        icons: ForgeIcons::default(),
        press: None,
        network,
        product_name: Some("Braiins Deck"),
        alarms: &AlarmData::default(),
        alarm_list: &AlarmListView::default(),
        editor: None,
        scenes: &crate::ui::settings::scenes::SceneData::default(),
        system: &SystemView::default(),
        confirm,
    }
    .view()
}

/// The Settings page `question` belongs to, with it open at `answer`.
fn asking(question: Question, answer: RequestView<Option<String>>) -> Node {
    let category = question.category();
    let confirm = ConfirmView { question, answer };
    screen_asking(category, true, network(), Some(&confirm))
}

#[test]
fn the_column_offers_alarms_only_where_the_compositor_lists_them() {
    let with = interaction_keys(&screen(Category::Network, true, network()));
    let without = interaction_keys(&screen(Category::Network, false, network()));
    assert!(with.iter().any(|key| key == Category::Alarms.key()));
    assert!(!without.iter().any(|key| key == Category::Alarms.key()));
    for keys in [with, without] {
        for category in [Category::Network, Category::System] {
            assert!(keys.iter().any(|key| key == category.key()), "{keys:?}");
        }
    }
}

#[test]
fn the_page_is_titled_after_its_category() {
    let tree = screen(Category::System, true, network());
    let titles = texts(&tree);
    assert_eq!(
        titles.iter().filter(|text| *text == "System").count(),
        2,
        "the column's entry and the page's title: {titles:?}"
    );
}

#[test]
fn the_network_page_names_the_network_and_the_addresses() {
    let tree = screen(Category::Network, true, network());
    for text in ["Home", "192.168.1.42", "braiins-deck"] {
        assert!(shows(&tree, text), "{text} missing from {:?}", texts(&tree));
    }
}

#[test]
fn the_cable_names_itself_in_place_of_a_network() {
    let tree = screen(
        Category::Network,
        true,
        NetworkPage {
            saved: &[],
            saved_page: 0,
            manages_saved: true,
            joinable: &[],
            status: held(NetworkStatus::Cable),
            ..network()
        },
    );
    assert!(shows(&tree, "Ethernet"));
}

#[test]
fn connected_heads_the_card_over_the_network_with_its_addresses_under_it() {
    let tree = in_status(NetworkStatus::Connected("Home".to_owned()), &[]);
    let shown = texts(&tree);
    for text in [
        "Connected",
        "Home",
        "IP address",
        "192.168.1.42",
        "Hostname",
        "braiins-deck",
    ] {
        assert!(
            shown.iter().any(|s| s == text),
            "{text} missing from {shown:?}"
        );
    }
}

#[test]
fn connected_offers_reconfigure() {
    let tree = in_status(NetworkStatus::Connected("Home".to_owned()), &[]);
    assert!(shows(&tree, "Reconfigure Wi-Fi"));
}

#[test]
fn connected_names_the_network_under_network_in_the_column() {
    let tree = in_status(NetworkStatus::Connected("Home".to_owned()), &[]);
    let names = texts(&tree).iter().filter(|text| *text == "Home").count();
    assert_eq!(names, 2, "the card's title and the column's line");
}

#[test]
fn joining_heads_the_card_over_the_network_being_joined() {
    let tree = in_status(NetworkStatus::Joining("Office".to_owned()), &[]);
    assert_eq!(
        (shows(&tree, "Joining"), shows(&tree, "Office")),
        (true, true),
        "{:?}",
        texts(&tree)
    );
}

#[test]
fn joining_shows_no_addresses() {
    let tree = in_status(NetworkStatus::Joining("Office".to_owned()), &[]);
    assert!(!shows(&tree, "IP address"), "{:?}", texts(&tree));
}

#[test]
fn joining_says_so_under_network_in_the_column() {
    let tree = in_status(NetworkStatus::Joining("Office".to_owned()), &[]);
    assert!(shows(&tree, "Joining Office"), "{:?}", texts(&tree));
}

#[test]
fn joining_offers_stop_joining() {
    let tree = in_status(NetworkStatus::Joining("Office".to_owned()), &[]);
    assert!(
        shows(&tree, "Stop joining") && answers(&tree, STOP_JOIN_KEY),
        "{:?}",
        texts(&tree)
    );
}

#[test]
fn joining_offers_no_reconfigure() {
    let tree = in_status(NetworkStatus::Joining("Office".to_owned()), &[]);
    assert!(!answers(&tree, RECONFIGURE_KEY));
}

#[test]
fn stop_joining_is_offered_only_while_joining() {
    let tree = in_status(NetworkStatus::Connected("Home".to_owned()), &[]);
    assert!(!answers(&tree, STOP_JOIN_KEY));
}

#[test]
fn a_failed_join_heads_the_card_over_its_network() {
    let tree = in_status(NetworkStatus::JoinFailed("Office".to_owned()), &[]);
    assert_eq!(
        (shows(&tree, "Couldn't join"), shows(&tree, "Office")),
        (true, true),
        "{:?}",
        texts(&tree)
    );
}

#[test]
fn a_failed_join_says_so_under_network_in_the_column() {
    let tree = in_status(NetworkStatus::JoinFailed("Office".to_owned()), &[]);
    assert!(shows(&tree, "Couldn't join Office"), "{:?}", texts(&tree));
}

#[test]
fn the_saved_network_that_failed_to_join_says_so() {
    let tree = in_status(NetworkStatus::JoinFailed("Office".to_owned()), remembered());
    let failures = texts(&tree)
        .iter()
        .filter(|text| *text == "Couldn't join")
        .count();
    assert_eq!(failures, 2, "the card's heading and the saved row");
}

#[test]
fn retrying_counts_down_over_the_network_it_will_try() {
    let tree = in_status(retrying(12), &[]);
    assert_eq!(
        (shows(&tree, "Retrying in 12s"), shows(&tree, "Home")),
        (true, true),
        "{:?}",
        texts(&tree)
    );
}

#[test]
fn retrying_offers_try_now_in_place_of_reconfigure() {
    let tree = in_status(retrying(12), &[]);
    assert_eq!(
        (
            answers(&tree, RETRY_NOW_KEY),
            answers(&tree, RECONFIGURE_KEY)
        ),
        (true, false)
    );
}

#[test]
fn retrying_says_so_under_network_in_the_column() {
    let tree = in_status(retrying(12), &[]);
    assert!(shows(&tree, "Retrying"), "{:?}", texts(&tree));
}

#[test]
fn retrying_shows_no_addresses() {
    let tree = in_status(retrying(12), &[]);
    assert!(!shows(&tree, "IP address"), "{:?}", texts(&tree));
}

#[test]
fn looking_titles_the_card_with_the_search() {
    let tree = in_status(NetworkStatus::Looking, &[]);
    assert_eq!(
        (
            shows(&tree, "Trying now"),
            shows(&tree, "Looking for your networks…")
        ),
        (true, true),
        "{:?}",
        texts(&tree)
    );
}

#[test]
fn looking_says_so_under_network_in_the_column() {
    let tree = in_status(NetworkStatus::Looking, &[]);
    assert!(shows(&tree, "Looking for networks…"), "{:?}", texts(&tree));
}

#[test]
fn looking_greys_try_now_out_until_the_round_ends() {
    let tree = in_status(NetworkStatus::Looking, &[]);
    let scheme = Theme::default().scheme;
    assert_eq!(
        style_of(&tree, "Try now").map(|style| style.color),
        Some(Availability::Disabled.paint(&scheme, scheme.on_surface))
    );
}

#[test]
fn not_connected_reads_no_network_in_range() {
    let tree = in_status(NetworkStatus::Offline, &[]);
    assert_eq!(
        (
            shows(&tree, "Not connected"),
            shows(&tree, "No network in range")
        ),
        (true, true),
        "{:?}",
        texts(&tree)
    );
}

/// The card's heading, as written before the renderer sets it in capitals.
fn heading(tree: &Node) -> Option<(String, TextStyle)> {
    paragraphs(tree)
        .into_iter()
        .find(|(_, style)| style.text_transform == TextTransform::Uppercase)
}

#[test]
fn the_card_heads_itself_in_capitals_as_its_language_writes_them() {
    let tree = in_status(retrying(12), &[]);
    assert_eq!(
        heading(&tree).map(|(text, _)| text).as_deref(),
        Some("Retrying in 12s")
    );
}

#[test]
fn not_connected_heads_the_card_in_grey() {
    let tree = in_status(NetworkStatus::Offline, &[]);
    let (_, style) = heading(&tree).expect("BUG: the card heads itself");
    assert_eq!(style.color, Theme::default().scheme.on_surface_variant);
}

#[test]
fn not_connected_offers_choosing_a_network() {
    let tree = in_status(NetworkStatus::Offline, &[]);
    assert_eq!(
        (
            shows(&tree, "Choose a network"),
            answers(&tree, RECONFIGURE_KEY)
        ),
        (true, true)
    );
}

#[test]
fn not_connected_says_so_under_network_in_the_column() {
    let tree = in_status(NetworkStatus::Offline, &[]);
    assert!(shows(&tree, "Not connected"), "{:?}", texts(&tree));
}

#[test]
fn the_hotspot_names_itself_with_its_open_password() {
    let tree = in_status(NetworkStatus::Hotspot("Braiins-Deck-Setup".to_owned()), &[]);
    let shown = texts(&tree);
    for text in [
        "Setup hotspot on",
        "Braiins-Deck-Setup",
        "Password",
        "None, open network",
    ] {
        assert!(
            shown.iter().any(|s| s == text),
            "{text} missing from {shown:?}"
        );
    }
}

#[test]
fn the_hotspot_says_so_under_network_in_the_column() {
    let tree = in_status(NetworkStatus::Hotspot("Braiins-Deck-Setup".to_owned()), &[]);
    assert!(shows(&tree, "Setup hotspot on"), "{:?}", texts(&tree));
}

#[test]
fn the_hotspot_offers_stopping_it_with_saved_networks_to_go_back_to() {
    let tree = in_status(
        NetworkStatus::Hotspot("Braiins-Deck-Setup".to_owned()),
        remembered(),
    );
    assert!(answers(&tree, STOP_HOTSPOT_KEY));
}

#[test]
fn the_hotspot_without_saved_networks_offers_no_stop() {
    let tree = in_status(NetworkStatus::Hotspot("Braiins-Deck-Setup".to_owned()), &[]);
    assert!(!answers(&tree, STOP_HOTSPOT_KEY));
}

#[test]
fn the_joined_saved_network_reads_joining() {
    let tree = in_status(NetworkStatus::Joining("Office".to_owned()), remembered());
    assert!(shows(&tree, "Joining…"), "{:?}", texts(&tree));
}

#[test]
fn the_saved_network_waited_on_reads_retrying() {
    let tree = in_status(retrying(5), remembered());
    let rows = texts(&tree)
        .iter()
        .filter(|text| *text == "Retrying")
        .count();
    assert_eq!(rows, 2, "the column's line and the saved row");
}

#[test]
fn the_connected_saved_network_reads_connected() {
    let tree = in_status(NetworkStatus::Connected("Home".to_owned()), remembered());
    assert!(shows(&tree, "Connected"), "{:?}", texts(&tree));
}

#[test]
fn the_reconfigure_row_answers_a_tap() {
    let tree = screen(Category::Network, true, network());
    assert!(answers(&tree, RECONFIGURE_KEY));
}

#[test]
fn a_deck_that_cannot_start_setup_says_so() {
    let tree = screen(
        Category::Network,
        true,
        NetworkPage {
            saved: &[],
            saved_page: 0,
            manages_saved: true,
            joinable: &[],
            hint: ReconfigureHint::Unavailable,
            ..network()
        },
    );
    assert!(shows(&tree, "Not available on this device"));
}

#[test]
fn running_setup_sends_the_owner_back_to_its_screen() {
    let tree = screen(
        Category::Network,
        true,
        NetworkPage {
            saved: &[],
            saved_page: 0,
            manages_saved: true,
            joinable: &[],
            hint: ReconfigureHint::SetupRunning,
            ..network()
        },
    );
    assert!(shows(&tree, "Setup is on: close Settings to continue"));
}

fn system_page(system: &SystemView) -> Node {
    let intl = english();
    SettingsScreen {
        intl: &intl,
        theme: &Theme::default(),
        width: 1_280.0,
        height: 480.0,
        category: Category::System,
        categories: Category::offered(true, true),
        icons: ForgeIcons::default(),
        press: None,
        network: network(),
        product_name: Some("Braiins Deck"),
        alarms: &AlarmData::default(),
        alarm_list: &AlarmListView::default(),
        editor: None,
        scenes: &crate::ui::settings::scenes::SceneData::default(),
        system,
        confirm: None,
    }
    .view()
}

fn restart(hint: RestartHint) -> SystemView {
    SystemView {
        hint,
        ..SystemView::default()
    }
}

#[test]
fn the_system_page_names_the_deck() {
    let tree = system_page(&SystemView::default());
    assert!(
        shows(&tree, "Braiins Deck"),
        "Braiins Deck missing from {:?}",
        texts(&tree)
    );
}

#[test]
fn the_restart_row_answers_a_tap() {
    let tree = system_page(&SystemView::default());
    assert!(answers(&tree, RESTART_KEY));
}

#[test]
fn a_confirmed_restart_says_the_deck_is_restarting() {
    let tree = system_page(&restart(RestartHint::Restarting));
    assert!(shows(&tree, "Restarting…"));
}

#[test]
fn a_declined_restart_gives_bmcs_reason() {
    let tree = system_page(&restart(RestartHint::Declined(RestartDeclined::Worded(
        "An upgrade is in progress".to_owned(),
    ))));
    assert!(shows(&tree, "Can't restart now: An upgrade is in progress"));
}

#[test]
fn a_failed_restart_asks_to_try_again() {
    let tree = system_page(&restart(RestartHint::Failed));
    assert!(shows(&tree, "Couldn't restart. Try again."));
}

#[test]
fn a_compositor_that_cannot_restart_says_so() {
    let tree = system_page(&restart(RestartHint::Unavailable));
    assert!(shows(&tree, "Not available on this device"));
}

#[test]
fn the_restart_question_says_what_will_happen() {
    let tree = asking(Question::Restart, RequestView::Idle);
    for text in [
        "Restart the device?",
        "The device will shut down and start again.",
    ] {
        assert!(shows(&tree, text), "{text} missing from {:?}", texts(&tree));
    }
}

#[test]
fn a_question_offers_its_action_and_a_way_out() {
    let forget = Question::ForgetWifi {
        ssid: "Office".to_owned(),
        connected: false,
    };
    for question in [Question::Restart, forget] {
        let tree = asking(question.clone(), RequestView::Idle);
        for key in [CONFIRM_KEY, CANCEL_KEY] {
            assert!(answers(&tree, key), "{question:?} lacks {key}");
        }
    }
}

#[test]
fn a_question_shows_only_over_its_own_page() {
    let confirm = ConfirmView {
        question: Question::Restart,
        answer: RequestView::Idle,
    };
    let tree = screen_asking(Category::Network, true, network(), Some(&confirm));
    assert!(!answers(&tree, CONFIRM_KEY));
}

#[test]
fn a_confirmed_restart_says_so_on_its_button() {
    let tree = asking(Question::Restart, RequestView::Pending);
    assert!(shows(&tree, "Restarting…"));
}

#[test]
fn a_refused_restart_gives_bmcs_reason_in_the_question() {
    let tree = asking(
        Question::Restart,
        RequestView::Failed(Some("An upgrade is in progress".to_owned())),
    );
    assert!(shows(&tree, "Can't restart now: An upgrade is in progress"));
}

#[test]
fn a_restart_that_never_came_asks_to_try_again_in_the_question() {
    let tree = asking(Question::Restart, RequestView::Failed(None));
    assert!(shows(&tree, "Couldn't restart. Try again."));
}

#[test]
fn a_cable_takes_the_cable_icon_and_a_network_the_wifi_one() {
    let id = |raw| SvgId::from_wire(raw).expect("BUG: test SvgId must be non-zero");
    let icons = ForgeIcons {
        ethernet: Some(id(1)),
        wifi: Some(id(2)),
        ..ForgeIcons::default()
    };
    assert_eq!(
        [
            Connection::Cable.icon(&icons),
            Connection::Wifi(Some("Home")).icon(&icons),
            Connection::Setup("Braiins-Deck-Setup").icon(&icons),
        ],
        [Some(id(1)), Some(id(2)), Some(id(2))]
    );
}
