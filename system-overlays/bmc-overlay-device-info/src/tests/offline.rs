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

//! A setup on the list alone, the device on no network and with no setup AP:
//! the browser's way starts the AP at once, as there is no network to leave.

use super::*;

/// A first boot's list showing `entries`, with no setup AP up.
fn offline_setup(entries: &[WifiScanEntry]) -> DeviceInfoOverlay {
    let mut overlay = wifi_only_board();
    overlay.on_device_state(DeviceState::FactoryDefault, false);
    overlay.tick(t0());
    let _ = overlay.drain_wifi_setup_requests();
    for entry in entries {
        overlay.on_wifi_network(entry);
    }
    overlay.on_wifi_scan_done();
    overlay
}

fn shown_ways(overlay: &DeviceInfoOverlay) -> Option<SetupWays> {
    shown_list(overlay).map(|(_, ways)| ways)
}

fn tap_browser_way(overlay: &mut DeviceInfoOverlay) {
    let at = list_target(overlay, &ui::ListKey::Mode(SetupMode::Browser));
    let _ = tap_drawing_the_press(overlay, at);
}

/// A join from the list that failed.
fn fail_a_join(overlay: &mut DeviceInfoOverlay) {
    overlay.on_setup_progress(SetupStep::ConnectingToWifi, "HomeNet");
    overlay.on_setup_progress(SetupStep::WifiConnectionFailed, "");
}

#[test]
fn an_offline_setup_offers_the_browser_way() {
    let overlay = offline_setup(&[entry(1, "HomeNet")]);
    assert_eq!(shown_ways(&overlay), Some(SetupWays::Offline));
}

#[test]
fn the_browser_way_offline_starts_the_setup_ap_without_asking() {
    let mut overlay = offline_setup(&[entry(1, "HomeNet")]);
    tap_browser_way(&mut overlay);
    assert_eq!(
        overlay.drain_wifi_setup_requests(),
        [WifiSetupRequest::StartAccessPoint]
    );
}

#[test]
fn the_browser_way_offline_shows_it_starting() {
    let mut overlay = offline_setup(&[entry(1, "HomeNet")]);
    tap_browser_way(&mut overlay);
    assert_eq!(
        shown_ways(&overlay),
        Some(SetupWays::ApStarting {
            shown: SetupMode::Browser,
            staying_on: None,
        })
    );
}

#[test]
fn the_setup_ap_started_offline_shows_the_browser_way() {
    let mut overlay = offline_setup(&[entry(1, "HomeNet")]);
    tap_browser_way(&mut overlay);
    overlay.on_access_point(Some(&setup_ap()));
    assert_eq!(
        shown_ways(&overlay),
        Some(SetupWays::Both {
            browser: BrowserSetup::JoinAp {
                ssid: setup_ap().ssid
            },
            shown: SetupMode::Browser,
        })
    );
}

#[test]
fn a_setup_ap_that_never_comes_gives_the_list_back() {
    let mut overlay = offline_setup(&[entry(1, "HomeNet")]);
    tap_browser_way(&mut overlay);
    let _ = overlay.tick(t0());
    let _ = overlay.tick(t0() + crate::wifi_setup::AP_START_WAIT);
    assert_eq!(shown_ways(&overlay), Some(SetupWays::Offline));
}

#[test]
fn a_setup_ap_still_coming_keeps_the_list_waiting() {
    let mut overlay = offline_setup(&[entry(1, "HomeNet")]);
    tap_browser_way(&mut overlay);
    let _ = overlay.tick(t0());
    let wait = crate::wifi_setup::AP_START_WAIT;
    let _ = overlay.tick(t0() + wait.saturating_sub(Duration::from_secs(1)));
    assert_eq!(
        shown_ways(&overlay),
        Some(SetupWays::ApStarting {
            shown: SetupMode::Browser,
            staying_on: None,
        })
    );
}

#[test]
fn a_failed_join_offline_waits_for_no_setup_ap() {
    let mut overlay = offline_setup(&[entry(1, "HomeNet")]);
    fail_a_join(&mut overlay);
    assert_eq!(shown_ways(&overlay), Some(SetupWays::Offline));
}

#[test]
fn a_failed_join_once_the_setup_ap_served_waits_for_it() {
    let mut overlay = offline_setup(&[entry(1, "HomeNet")]);
    overlay.on_access_point(Some(&setup_ap()));
    overlay.on_access_point(None);
    fail_a_join(&mut overlay);
    assert_eq!(
        shown_ways(&overlay),
        Some(SetupWays::ApStarting {
            shown: SetupMode::OnDevice,
            staying_on: None,
        })
    );
}

#[test]
fn an_offline_setup_keeps_scanning() {
    let mut overlay = offline_setup(&[entry(1, "HomeNet")]);
    let _ = overlay.tick(t0() + Duration::from_secs(60));
    assert!(
        overlay
            .drain_wifi_setup_requests()
            .contains(&WifiSetupRequest::Scan)
    );
}

/// A set-up device's list opened offline, as auto-join's fallback or Reconfigure Wi-Fi opens it.
fn offline_reconfiguration(entries: &[WifiScanEntry]) -> DeviceInfoOverlay {
    let mut overlay = wifi_only_board();
    overlay.on_wifi_staying_on(None);
    overlay.on_device_state(DeviceState::WifiReconfiguration, false);
    overlay.tick(t0());
    let _ = overlay.drain_wifi_setup_requests();
    for entry in entries {
        overlay.on_wifi_network(entry);
    }
    overlay.on_wifi_scan_done();
    overlay
}

fn offers_close(overlay: &mut DeviceInfoOverlay) -> bool {
    let _ = overlay.render(
        &mut recorder_for(PANEL),
        PANEL,
        &english(),
        FrameKind::Fresh,
    );
    overlay
        .render_state
        .element_bounds(&ui::ListKey::Close.key())
        .is_some()
}

#[test]
fn a_set_up_devices_offline_list_offers_close() {
    let mut overlay = offline_reconfiguration(&[entry(1, "HomeNet")]);
    assert!(offers_close(&mut overlay));
}

#[test]
fn close_on_the_offline_list_returns_to_the_clock() {
    let mut overlay = offline_reconfiguration(&[entry(1, "HomeNet")]);
    let at = list_target(&mut overlay, &ui::ListKey::Close);
    let _ = tap_drawing_the_press(&mut overlay, at);
    assert_eq!(
        overlay.drain_wifi_setup_requests(),
        [WifiSetupRequest::Close]
    );
}

#[test]
fn a_first_boots_offline_list_offers_no_close() {
    let mut overlay = offline_setup(&[entry(1, "HomeNet")]);
    assert!(!offers_close(&mut overlay));
}

#[test]
fn a_failed_join_from_a_set_up_devices_offline_list_returns_to_the_list() {
    let mut overlay = offline_reconfiguration(&[entry(1, "HomeNet")]);
    fail_a_join(&mut overlay);
    assert_eq!(shown_ways(&overlay), Some(SetupWays::Offline));
}
