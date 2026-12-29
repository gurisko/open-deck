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

//! A setup the device opened while it stays on its network:
//! the phone's way a question away, Close, and saved networks.

use super::*;

/// A reconfiguration opened while the device stays on Home,
/// its list showing `entries`, of which those in `saved` the device has saved.
fn staying_on_home(entries: &[WifiScanEntry], saved: &[u32]) -> DeviceInfoOverlay {
    let mut overlay = wifi_only_board();
    // In the order bmc sends them.
    overlay.on_wifi_staying_on(Some("Home".to_owned()));
    overlay.on_device_state(DeviceState::WifiReconfiguration, false);
    overlay.tick(t0());
    let _ = overlay.drain_wifi_setup_requests();
    for entry in entries {
        overlay.on_wifi_network(entry);
    }
    for &id in saved {
        overlay.on_wifi_network_remembered(bmc_system_overlay::WifiNetworkId::new(id));
    }
    overlay.on_wifi_scan_done();
    overlay
}

fn tap_target(overlay: &mut DeviceInfoOverlay, target: &ui::ListKey) {
    let at = list_target(overlay, target);
    let _ = tap_drawing_the_press(overlay, at);
}

/// The phone's way tapped, its question open.
fn asked_to_leave() -> DeviceInfoOverlay {
    let mut overlay = staying_on_home(&[entry(1, "HomeNet")], &[]);
    tap_target(&mut overlay, &ui::ListKey::Mode(SetupMode::Browser));
    overlay
}

#[test]
fn staying_on_offers_the_phone_way_without_waiting() {
    let mut overlay = staying_on_home(&[entry(1, "HomeNet")], &[]);
    let _ = overlay.render(
        &mut recorder_for(PANEL),
        PANEL,
        &english(),
        FrameKind::Fresh,
    );
    assert!(
        overlay
            .render_state
            .element_bounds(&ui::ListKey::Mode(SetupMode::Browser).key())
            .is_some(),
        "the phone's segment takes a tap with no setup AP up"
    );
}

#[test]
fn the_phone_way_asks_before_leaving_the_network() {
    let mut overlay = asked_to_leave();
    assert_eq!(
        overlay.drain_wifi_setup_requests(),
        [],
        "the tap alone leaves nothing"
    );
    assert_eq!(
        shown_list(&overlay).map(|(_, ways)| ways),
        Some(SetupWays::StayingOn {
            network: "Home".to_owned(),
            leaving: Leaving::Asking,
        })
    );
}

#[test]
fn cancelling_the_question_stays_on_the_list() {
    let mut overlay = asked_to_leave();
    tap_target(&mut overlay, &ui::ListKey::KeepNetwork);
    assert_eq!(
        shown_list(&overlay).map(|(_, ways)| ways),
        Some(SetupWays::StayingOn {
            network: "Home".to_owned(),
            leaving: Leaving::Not,
        })
    );
}

#[test]
fn confirming_sends_start_access_point() {
    let mut overlay = asked_to_leave();
    tap_target(&mut overlay, &ui::ListKey::LeaveNetwork);
    assert_eq!(
        overlay.drain_wifi_setup_requests(),
        [WifiSetupRequest::StartAccessPoint]
    );
}

#[test]
fn the_setup_ap_started_from_the_question_shows_the_phones_way() {
    let mut overlay = asked_to_leave();
    tap_target(&mut overlay, &ui::ListKey::LeaveNetwork);
    overlay.on_access_point(Some(&setup_ap()));
    assert_eq!(
        shown_list(&overlay).map(|(_, ways)| ways),
        Some(SetupWays::Both {
            browser: BrowserSetup::JoinAp {
                ssid: setup_ap().ssid
            },
            shown: SetupMode::Browser,
        })
    );
}

#[test]
fn close_sends_close_and_hides_the_setup() {
    let mut overlay = staying_on_home(&[entry(1, "HomeNet")], &[]);
    tap_target(&mut overlay, &ui::ListKey::Close);
    assert_eq!(
        overlay.drain_wifi_setup_requests(),
        [WifiSetupRequest::Close]
    );
    overlay.on_device_state(DeviceState::Operational, false);
    assert_eq!(overlay.view(), DeviceInfoView::Done);
}

#[test]
fn a_setup_without_staying_on_offers_no_close() {
    let mut overlay = list_showing(&[entry(1, "HomeNet")]);
    let _ = overlay.render(
        &mut recorder_for(PANEL),
        PANEL,
        &english(),
        FrameKind::Fresh,
    );
    assert_eq!(
        overlay
            .render_state
            .element_bounds(&ui::ListKey::Close.key()),
        None
    );
}

#[test]
fn a_remembered_network_joins_without_the_keyboard() {
    let mut overlay = staying_on_home(&[entry(1, "HomeNet")], &[1]);
    tap_target(&mut overlay, &ui::ListKey::network(&entry(1, "HomeNet")));
    assert_eq!(
        overlay.drain_wifi_setup_requests(),
        [WifiSetupRequest::Connect {
            ticket: WifiJoinTicket(0),
            id: bmc_system_overlay::WifiNetworkId::new(1),
            password: None,
        }]
    );
}

#[test]
fn a_remembered_network_that_failed_asks_for_its_password() {
    let mut overlay = staying_on_home(&[entry(1, "HomeNet")], &[1]);
    tap_target(&mut overlay, &ui::ListKey::network(&entry(1, "HomeNet")));
    overlay.on_setup_progress(SetupStep::ConnectingToWifi, "HomeNet");
    overlay.on_setup_progress(SetupStep::WifiConnectionFailed, "");
    tap_target(&mut overlay, &ui::ListKey::DismissFailure);
    let _ = overlay.drain_wifi_setup_requests();
    tap_target(&mut overlay, &ui::ListKey::network(&entry(1, "HomeNet")));
    assert!(overlay.covers_scene(), "its password keyboard is up");
}

#[test]
fn a_network_remembered_by_an_earlier_scan_only_asks_for_its_password() {
    let mut overlay = staying_on_home(&[entry(1, "HomeNet")], &[1]);
    overlay.on_wifi_network(&entry(1, "HomeNet"));
    overlay.on_wifi_scan_done();
    tap_target(&mut overlay, &ui::ListKey::network(&entry(1, "HomeNet")));
    assert!(
        overlay.covers_scene(),
        "the last scan named it no saved one"
    );
}

#[test]
fn a_failed_join_while_staying_on_returns_to_the_list() {
    let mut overlay = staying_on_home(&[open(2, "Cafe Guest")], &[]);
    tap_target(&mut overlay, &ui::ListKey::network(&open(2, "Cafe Guest")));
    overlay.on_setup_progress(SetupStep::ConnectingToWifi, "Cafe Guest");
    overlay.tick(t0());
    overlay.on_setup_progress(SetupStep::WifiConnectionFailed, "");
    let _ = overlay.drain_wifi_setup_requests();
    overlay.tick(t0());
    assert_eq!(
        overlay.drain_wifi_setup_requests(),
        [WifiSetupRequest::Scan],
        "no setup AP to wait for: the list scans at once"
    );
}

#[test]
fn a_failed_join_after_the_station_lost_its_address_returns_to_the_list() {
    let mut overlay = staying_on_home(&[open(2, "Cafe Guest")], &[]);
    overlay.on_wifi_staying_on(None);
    tap_target(&mut overlay, &ui::ListKey::network(&open(2, "Cafe Guest")));
    overlay.on_setup_progress(SetupStep::ConnectingToWifi, "Cafe Guest");
    overlay.tick(t0());
    overlay.on_setup_progress(SetupStep::WifiConnectionFailed, "");
    let _ = overlay.drain_wifi_setup_requests();
    overlay.tick(t0());
    assert_eq!(
        overlay.drain_wifi_setup_requests(),
        [WifiSetupRequest::Scan],
        "no setup AP to wait for: the list scans at once"
    );
}

#[test]
fn the_on_screen_setup_steps_aside_when_the_device_goes_operational() {
    let mut overlay = staying_on_home(&[entry(1, "HomeNet")], &[]);
    overlay.on_device_state(DeviceState::Operational, false);
    assert_eq!(overlay.view(), DeviceInfoView::Done);
}

const BUSY: bmc_system_overlay::WifiConnectDeclined =
    bmc_system_overlay::WifiConnectDeclined::Reason(
        bmc_system_overlay::WifiConnectDeclineReason::Busy,
    );
const NO_PASSWORD: bmc_system_overlay::WifiConnectDeclined =
    bmc_system_overlay::WifiConnectDeclined::Reason(
        bmc_system_overlay::WifiConnectDeclineReason::MissingPassword,
    );

fn has_target(overlay: &mut DeviceInfoOverlay, target: &ui::ListKey) -> bool {
    let _ = overlay.render(
        &mut recorder_for(PANEL),
        PANEL,
        &english(),
        FrameKind::Fresh,
    );
    overlay.render_state.element_bounds(&target.key()).is_some()
}

/// Saved HomeNet tapped, and bmc's answer to that join.
fn saved_join_answered(answer: WifiJoinAnswer) -> DeviceInfoOverlay {
    let mut overlay = staying_on_home(&[entry(1, "HomeNet")], &[1]);
    tap_target(&mut overlay, &ui::ListKey::network(&entry(1, "HomeNet")));
    let _ = overlay.drain_wifi_setup_requests();
    overlay.on_wifi_join_answered(WifiJoinTicket(0), answer);
    tap_target(&mut overlay, &ui::ListKey::DismissFailure);
    overlay
}

#[test]
fn a_saved_join_declined_for_its_password_asks_for_it() {
    let mut overlay = saved_join_answered(WifiJoinAnswer::Declined(NO_PASSWORD));
    tap_target(&mut overlay, &ui::ListKey::network(&entry(1, "HomeNet")));
    assert!(overlay.covers_scene(), "its password keyboard is up");
}

#[test]
fn a_saved_join_declined_as_busy_still_joins_without_the_keyboard() {
    let mut overlay = saved_join_answered(WifiJoinAnswer::Declined(BUSY));
    tap_target(&mut overlay, &ui::ListKey::network(&entry(1, "HomeNet")));
    assert_eq!(
        overlay.drain_wifi_setup_requests(),
        [WifiSetupRequest::Connect {
            ticket: WifiJoinTicket(1),
            id: bmc_system_overlay::WifiNetworkId::new(1),
            password: None,
        }]
    );
}

#[test]
fn a_saved_network_heard_more_quietly_than_its_row_joins_as_the_one_saved() {
    let louder = WifiScanEntry {
        signal_dbm: -40,
        ..entry(3, "HomeNet")
    };
    let mut overlay = staying_on_home(&[entry(1, "HomeNet"), louder.clone()], &[1]);
    tap_target(&mut overlay, &ui::ListKey::network(&louder));
    assert_eq!(
        overlay.drain_wifi_setup_requests(),
        [WifiSetupRequest::Connect {
            ticket: WifiJoinTicket(0),
            id: bmc_system_overlay::WifiNetworkId::new(1),
            password: None,
        }]
    );
}

#[test]
fn the_network_the_device_stays_on_joins_nothing() {
    let mut overlay = staying_on_home(&[entry(1, "Home")], &[1]);
    overlay.wifi.act_on(WifiTap::Network {
        id: bmc_system_overlay::WifiNetworkId::new(1),
    });
    overlay.follow_join();
    assert_eq!(overlay.drain_wifi_setup_requests(), []);
    assert!(
        shown_list(&overlay).is_some(),
        "still the list, no keyboard"
    );
}

/// Cafe Guest joined from the list while staying on, bmc reporting it under way.
fn joining_while_staying_on() -> DeviceInfoOverlay {
    let mut overlay = staying_on_home(&[open(2, "Cafe Guest")], &[]);
    tap_target(&mut overlay, &ui::ListKey::network(&open(2, "Cafe Guest")));
    overlay.on_setup_progress(SetupStep::ConnectingToWifi, "Cafe Guest");
    overlay
}

#[test]
fn a_join_while_staying_on_returns_to_the_clock_when_operational_comes_after_success() {
    let mut overlay = joining_while_staying_on();
    overlay.on_setup_progress(SetupStep::WifiReconfigSuccess, "");
    overlay.on_device_state(DeviceState::Operational, false);
    assert_eq!(overlay.view(), DeviceInfoView::Done);
}

#[test]
fn a_join_while_staying_on_returns_to_the_clock_when_operational_comes_first() {
    let mut overlay = joining_while_staying_on();
    overlay.on_device_state(DeviceState::Operational, false);
    overlay.on_setup_progress(SetupStep::WifiReconfigSuccess, "");
    assert_eq!(overlay.view(), DeviceInfoView::Done);
}

#[test]
fn a_list_without_staying_on_steps_aside_when_the_device_goes_operational() {
    let mut overlay = wifi_only_board();
    overlay.on_device_state(DeviceState::WifiReconfiguration, false);
    overlay.on_access_point(Some(&setup_ap()));
    overlay.on_device_state(DeviceState::Operational, false);
    assert_eq!(overlay.view(), DeviceInfoView::Done);
}

#[test]
fn after_start_close_stays_until_the_setup_ap_is_up() {
    let mut overlay = asked_to_leave();
    tap_target(&mut overlay, &ui::ListKey::LeaveNetwork);
    assert!(
        has_target(&mut overlay, &ui::ListKey::Close),
        "a start bmc refuses leaves the device on its network"
    );
}

#[test]
fn after_start_the_phones_way_shows_while_its_setup_ap_comes_up() {
    let mut overlay = asked_to_leave();
    tap_target(&mut overlay, &ui::ListKey::LeaveNetwork);
    assert_eq!(
        shown_list(&overlay).map(|(_, ways)| ways),
        Some(SetupWays::ApStarting {
            shown: SetupMode::Browser,
            staying_on: Some("Home".to_owned()),
        })
    );
}

#[test]
fn after_start_the_list_is_a_tap_away_and_back_without_asking_again() {
    let mut overlay = asked_to_leave();
    tap_target(&mut overlay, &ui::ListKey::LeaveNetwork);
    tap_target(&mut overlay, &ui::ListKey::Mode(SetupMode::OnDevice));
    assert_eq!(overlay.wifi.mode(), SetupMode::OnDevice);
    tap_target(&mut overlay, &ui::ListKey::Mode(SetupMode::Browser));
    assert_eq!(
        (overlay.wifi.mode(), overlay.wifi.leaving()),
        (SetupMode::Browser, Leaving::ApStarting)
    );
}

/// bmc's events while it raises the setup AP after Start, in the order it sends them:
/// the station losing its address on the way, its scan answering,
/// then the AP up, which closes the on-screen setup and names the AP.
#[test]
fn after_start_the_phones_way_stays_through_bmcs_events_until_its_setup_ap_is_up() {
    let mut overlay = asked_to_leave();
    tap_target(&mut overlay, &ui::ListKey::LeaveNetwork);
    let mut shown = Vec::new();
    let mut seen = |overlay: &mut DeviceInfoOverlay| {
        let _ = overlay.tick(t0());
        shown.push(shown_list(overlay).map(|(_, ways)| ways));
    };
    overlay.on_wifi_staying_on(None);
    overlay.on_device_state(DeviceState::WifiReconfiguration, false);
    overlay.on_access_point(None);
    overlay.on_wifi_setup_client(false);
    seen(&mut overlay);
    overlay.on_wifi_network(&entry(1, "HomeNet"));
    overlay.on_wifi_scan_done();
    seen(&mut overlay);
    overlay.on_device_state(DeviceState::WifiReconfiguration, false);
    overlay.on_access_point(None);
    overlay.on_wifi_staying_on(None);
    overlay.on_device_state(DeviceState::WifiReconfiguration, false);
    overlay.on_access_point(Some(&setup_ap()));
    seen(&mut overlay);
    let starting = Some(SetupWays::ApStarting {
        shown: SetupMode::Browser,
        staying_on: None,
    });
    let up = Some(SetupWays::Both {
        browser: BrowserSetup::JoinAp {
            ssid: setup_ap().ssid,
        },
        shown: SetupMode::Browser,
    });
    assert_eq!(shown, [starting.clone(), starting, up]);
}

#[test]
fn after_close_the_list_keeps_close_once_bmc_names_no_network() {
    let mut overlay = staying_on_home(&[entry(1, "HomeNet")], &[]);
    tap_target(&mut overlay, &ui::ListKey::Close);
    overlay.on_wifi_staying_on(None);
    assert!(
        has_target(&mut overlay, &ui::ListKey::Close),
        "no frame of the phone's way starting before the setup ends"
    );
}

#[test]
fn the_list_stays_on_no_network_once_bmc_names_none() {
    let mut overlay = staying_on_home(&[entry(1, "HomeNet")], &[]);
    overlay.on_wifi_staying_on(None);
    assert_eq!(overlay.setup_ways(), SetupWays::Offline);
}

#[test]
fn a_join_from_the_list_keeps_the_network_while_bmc_names_none() {
    let mut overlay = staying_on_home(&[open(2, "Cafe Guest")], &[]);
    tap_target(&mut overlay, &ui::ListKey::network(&open(2, "Cafe Guest")));
    overlay.on_wifi_staying_on(None);
    assert_eq!(overlay.wifi.staying_on(), Some("Home"));
}

#[test]
fn the_list_stops_scanning_once_the_setup_ap_is_asked_for() {
    let mut overlay = asked_to_leave();
    tap_target(&mut overlay, &ui::ListKey::LeaveNetwork);
    let _ = overlay.drain_wifi_setup_requests();
    let _ = overlay.tick(t0() + Duration::from_secs(60));
    assert!(
        !overlay
            .drain_wifi_setup_requests()
            .contains(&WifiSetupRequest::Scan),
        "a scan would hold up the setup AP coming up"
    );
}

/// A touch somewhere on the setup screen.
fn touch_the_screen(overlay: &mut DeviceInfoOverlay) {
    overlay.on_touch(TouchEvent::Down {
        id: 0,
        x: 1.0,
        y: 1.0,
    });
    overlay.on_touch(TouchEvent::Up { id: 0 });
}

fn asks_to_close(overlay: &mut DeviceInfoOverlay) -> bool {
    overlay
        .drain_wifi_setup_requests()
        .contains(&WifiSetupRequest::Close)
}

#[test]
fn an_untouched_on_screen_setup_closes_itself() {
    let mut overlay = staying_on_home(&[entry(1, "HomeNet")], &[]);
    let _ = overlay.tick(t0() + crate::wifi_setup::ON_SCREEN_SETUP_IDLE);
    assert!(asks_to_close(&mut overlay));
}

#[test]
fn a_touch_puts_off_closing_the_on_screen_setup() {
    let mut overlay = staying_on_home(&[entry(1, "HomeNet")], &[]);
    let minute = Duration::from_secs(60);
    let touched = t0() + crate::wifi_setup::ON_SCREEN_SETUP_IDLE.saturating_sub(minute);
    let _ = overlay.tick(touched);
    touch_the_screen(&mut overlay);
    let _ = overlay.tick(touched);
    let _ = overlay.tick(touched + minute + minute);
    assert!(!asks_to_close(&mut overlay));
}

#[test]
fn a_setup_off_the_network_never_closes_itself() {
    let mut overlay = list_showing(&[entry(1, "HomeNet")]);
    let _ = overlay.tick(t0() + crate::wifi_setup::ON_SCREEN_SETUP_IDLE);
    assert!(!asks_to_close(&mut overlay));
}
