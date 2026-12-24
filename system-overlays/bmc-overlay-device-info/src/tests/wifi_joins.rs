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

//! Joins the list asks for: their answers, failures and the dialog.

use super::*;

/// The list's failure dialog, when the list is the screen.
pub(super) fn shown_failure(overlay: &DeviceInfoOverlay) -> Option<FailedJoin> {
    let DeviceInfoView::ChooseWifi { failure, .. } = overlay.view() else {
        return None;
    };
    failure
}

const BUSY: bmc_system_overlay::WifiConnectDeclined =
    bmc_system_overlay::WifiConnectDeclined::Reason(
        bmc_system_overlay::WifiConnectDeclineReason::Busy,
    );

/// A first setup that asked to join Cafe Guest, open, from its list.
fn joining_cafe_guest() -> DeviceInfoOverlay {
    joining_cafe_guest_in(DeviceState::FactoryDefault)
}

/// The setup flow `state` opens, after asking to join Cafe Guest from its list.
fn joining_cafe_guest_in(state: DeviceState) -> DeviceInfoOverlay {
    let mut overlay = list_showing_in(state, &[entry(1, "HomeNet"), open(2, "Cafe Guest")]);
    let cafe = list_target(&mut overlay, &ui::ListKey::network(&open(2, "Cafe Guest")));
    let _ = tap_drawing_the_press(&mut overlay, cafe);
    let _ = overlay.drain_wifi_setup_requests();
    overlay
}

const SETUP_FLOWS: [DeviceState; 2] = [
    DeviceState::FactoryDefault,
    DeviceState::WifiReconfiguration,
];

/// The network whose row shows a join under way, when the list is the screen.
fn joining_row(overlay: &DeviceInfoOverlay) -> Option<String> {
    let DeviceInfoView::ChooseWifi { joining, .. } = overlay.view() else {
        return None;
    };
    joining
}

#[test]
fn a_join_the_list_asks_for_shows_on_its_row_at_once() {
    for state in SETUP_FLOWS {
        let overlay = joining_cafe_guest_in(state);
        assert_eq!(
            joining_row(&overlay).as_deref(),
            Some("Cafe Guest"),
            "{state:?}: on the list, with no wait for bmc's own progress"
        );
    }
}

#[test]
fn bmc_naming_the_join_keeps_it_on_its_row() {
    for state in SETUP_FLOWS {
        let mut overlay = joining_cafe_guest_in(state);
        overlay.on_setup_progress(SetupStep::ConnectingToWifi, "Cafe Guest");
        assert_eq!(
            joining_row(&overlay).as_deref(),
            Some("Cafe Guest"),
            "{state:?}"
        );
    }
}

#[test]
fn another_row_tapped_while_a_join_runs_joins_it_instead() {
    for state in SETUP_FLOWS {
        let mut overlay = list_showing_in(state, &[open(1, "Library"), open(2, "Cafe Guest")]);
        let cafe = list_target(&mut overlay, &ui::ListKey::network(&open(2, "Cafe Guest")));
        let _ = tap_drawing_the_press(&mut overlay, cafe);
        let library = list_target(&mut overlay, &ui::ListKey::network(&open(1, "Library")));
        let _ = overlay.drain_wifi_setup_requests();

        let _ = tap_drawing_the_press(&mut overlay, library);

        assert_eq!(
            (
                overlay.drain_wifi_setup_requests(),
                joining_row(&overlay).as_deref()
            ),
            (
                vec![WifiSetupRequest::Connect {
                    ticket: WifiJoinTicket(1),
                    id: bmc_system_overlay::WifiNetworkId::new(1),
                    password: None
                }],
                Some("Library")
            ),
            "{state:?}"
        );
    }
}

#[test]
fn a_secured_row_tapped_while_a_join_runs_asks_for_its_password() {
    let mut overlay = joining_cafe_guest();
    let home = list_target(&mut overlay, &ui::ListKey::network(&entry(1, "HomeNet")));
    let _ = tap_drawing_the_press(&mut overlay, home);
    assert!(overlay.wifi.typing());
}

#[test]
fn the_joining_row_stops_the_join() {
    for state in SETUP_FLOWS {
        let mut overlay = joining_cafe_guest_in(state);
        let stop = list_target(&mut overlay, &ui::ListKey::StopJoin);
        let _ = tap_drawing_the_press(&mut overlay, stop);
        assert_eq!(
            overlay.drain_wifi_setup_requests(),
            [WifiSetupRequest::StopJoin],
            "{state:?}"
        );
    }
}

#[test]
fn a_stopped_join_goes_back_to_the_list_at_once() {
    for state in SETUP_FLOWS {
        let mut overlay = joining_cafe_guest_in(state);
        let stop = list_target(&mut overlay, &ui::ListKey::StopJoin);
        let _ = tap_drawing_the_press(&mut overlay, stop);
        assert_eq!(
            (shown_list(&overlay).is_some(), joining_row(&overlay)),
            (true, None),
            "{state:?}"
        );
    }
}

#[test]
fn bmc_saying_idle_after_a_stop_shows_no_failure() {
    for state in SETUP_FLOWS {
        let mut overlay = joining_cafe_guest_in(state);
        overlay.on_setup_progress(SetupStep::ConnectingToWifi, "Cafe Guest");
        let stop = list_target(&mut overlay, &ui::ListKey::StopJoin);
        let _ = tap_drawing_the_press(&mut overlay, stop);
        overlay.on_setup_progress(SetupStep::Idle, "");
        assert_eq!(
            (shown_failure(&overlay), joining_row(&overlay)),
            (None, None),
            "{state:?}"
        );
    }
}

#[test]
fn a_join_bmc_says_was_stopped_goes_back_to_the_list() {
    for state in SETUP_FLOWS {
        let mut overlay = joining_cafe_guest_in(state);
        overlay.on_setup_progress(SetupStep::ConnectingToWifi, "Cafe Guest");
        overlay.on_setup_progress(SetupStep::Idle, "");
        assert_eq!(
            (
                shown_list(&overlay).is_some(),
                joining_row(&overlay),
                shown_failure(&overlay)
            ),
            (true, None, None),
            "{state:?}"
        );
    }
}

#[test]
fn the_way_switch_takes_no_tap_while_a_join_runs() {
    for state in SETUP_FLOWS {
        let mut overlay = joining_cafe_guest_in(state);
        let mut bare = list_showing_in(state, &[entry(1, "HomeNet"), open(2, "Cafe Guest")]);
        let browser = list_target(&mut bare, &ui::ListKey::Mode(SetupMode::Browser));
        let _ = tap_drawing_the_press(&mut overlay, browser);
        assert_eq!(overlay.wifi.mode(), SetupMode::OnDevice, "{state:?}");
    }
}

#[test]
fn a_join_that_fails_on_its_row_shows_the_dialog_over_the_list() {
    for state in SETUP_FLOWS {
        let mut overlay = joining_cafe_guest_in(state);
        overlay.on_setup_progress(SetupStep::ConnectingToWifi, "Cafe Guest");
        overlay.on_setup_progress(SetupStep::WifiConnectionFailed, "");
        assert_eq!(
            shown_failure(&overlay),
            Some(FailedJoin {
                ssid: Some("Cafe Guest".to_owned()),
                why: JoinFailure::Failed,
            }),
            "{state:?}"
        );
        assert_eq!(joining_row(&overlay), None, "{state:?}: the join is over");
    }
}

#[test]
fn a_typed_password_joins_on_the_networks_row() {
    let mut overlay = typing_for_home_net();
    type_and_confirm(&mut overlay, "pw");
    assert_eq!(joining_row(&overlay).as_deref(), Some("HomeNet"));
}

#[test]
fn a_join_on_the_list_moves_to_the_connect_screen_once_the_wizard_takes_over() {
    let mut overlay = joining_cafe_guest();
    overlay.on_device_state(DeviceState::SetupPending, false);
    assert_eq!(
        overlay.view(),
        DeviceInfoView::SetupConnecting {
            link: Link::Wifi {
                ssid: Some("Cafe Guest".to_owned())
            }
        }
    );
}

#[test]
fn a_first_boot_join_on_the_list_still_reports_its_success() {
    let mut overlay = joining_cafe_guest();
    overlay.on_setup_progress(SetupStep::WifiConnectionSuccess, "");
    assert_eq!(
        overlay.view(),
        DeviceInfoView::SetupConnected {
            ssid: Some("Cafe Guest".to_owned())
        }
    );
}

#[test]
fn a_declined_join_returns_to_the_list_with_its_reason() {
    let mut overlay = joining_cafe_guest();
    overlay.on_wifi_join_answered(WifiJoinTicket(0), WifiJoinAnswer::Declined(BUSY));
    assert_eq!(
        shown_failure(&overlay),
        Some(FailedJoin {
            ssid: Some("Cafe Guest".to_owned()),
            why: JoinFailure::Declined(BUSY),
        })
    );
}

/// A phone's join took the screen and failed while the list's first join waited behind it.
/// That join's `started` arrives once a second join waits for its own answer.
#[test]
fn an_answer_to_an_earlier_join_leaves_the_one_asked_after_it_alone() {
    let mut overlay = joining_cafe_guest();
    overlay.on_setup_progress(SetupStep::ConnectingToWifi, "PhoneNet");
    overlay.on_setup_progress(SetupStep::WifiConnectionFailed, "");
    let close = list_target(&mut overlay, &ui::ListKey::DismissFailure);
    let _ = tap_drawing_the_press(&mut overlay, close);
    let cafe = list_target(&mut overlay, &ui::ListKey::network(&open(2, "Cafe Guest")));
    let _ = tap_drawing_the_press(&mut overlay, cafe);
    assert_eq!(
        overlay.drain_wifi_setup_requests(),
        [WifiSetupRequest::Connect {
            ticket: WifiJoinTicket(1),
            id: bmc_system_overlay::WifiNetworkId::new(2),
            password: None
        }]
    );
    overlay.on_wifi_join_answered(WifiJoinTicket(0), WifiJoinAnswer::Started);
    overlay.on_wifi_join_answered(WifiJoinTicket(1), WifiJoinAnswer::Declined(BUSY));
    assert_eq!(
        shown_failure(&overlay),
        Some(FailedJoin {
            ssid: Some("Cafe Guest".to_owned()),
            why: JoinFailure::Declined(BUSY),
        }),
        "the second join still waited for its own answer"
    );
}

#[test]
fn progress_from_a_new_join_closes_the_failure_left_by_the_last() {
    let mut overlay = joining_cafe_guest();
    overlay.on_wifi_join_answered(WifiJoinTicket(0), WifiJoinAnswer::Declined(BUSY));
    assert!(
        shown_failure(&overlay).is_some(),
        "the decline shows its dialog"
    );
    overlay.on_setup_progress(SetupStep::ConnectingToWifi, "PhoneNet");
    assert_eq!(overlay.wifi.failure(), None);
}

/// A phone's join won the device first: bmc reports it, then declines ours.
#[test]
fn a_decline_after_bmc_took_up_another_join_leaves_that_join_on_screen() {
    let mut overlay = joining_cafe_guest();
    overlay.on_setup_progress(SetupStep::ConnectingToWifi, "PhoneNet");
    overlay.on_wifi_join_answered(WifiJoinTicket(0), WifiJoinAnswer::Declined(BUSY));
    assert_eq!(
        overlay.view(),
        DeviceInfoView::SetupConnecting {
            link: Link::Wifi {
                ssid: Some("PhoneNet".to_owned())
            }
        }
    );
}

#[test]
fn a_join_that_fails_before_it_names_its_network_fails_unnamed() {
    let mut overlay = joining_cafe_guest();
    overlay.on_setup_progress(SetupStep::SwitchingUplink, "");
    overlay.on_setup_progress(SetupStep::WifiConnectionFailed, "");
    assert_eq!(
        shown_failure(&overlay).map(|failure| failure.ssid),
        Some(None)
    );
}

#[test]
fn a_failed_join_returns_to_the_list_with_the_dialog() {
    let mut overlay = joining_cafe_guest();
    // Named as bmc reports it, which outlives the join the list asked for.
    overlay.on_setup_progress(SetupStep::ConnectingToWifi, "PhoneNet");
    overlay.on_setup_progress(SetupStep::WifiConnectionFailed, "");
    assert_eq!(
        shown_failure(&overlay),
        Some(FailedJoin {
            ssid: Some("PhoneNet".to_owned()),
            why: JoinFailure::Failed,
        }),
        "the list, not a screen that closes on its own"
    );
}

#[test]
fn after_a_failed_join_the_list_scans_once_the_ap_is_back() {
    let mut overlay = joining_cafe_guest();
    overlay.on_setup_progress(SetupStep::WifiConnectionFailed, "");
    overlay.tick(t0());
    assert_eq!(
        overlay.drain_wifi_setup_requests(),
        [],
        "bmc is still bringing the setup AP back"
    );
    overlay.on_access_point(Some(&setup_ap()));
    overlay.tick(t0());
    assert_eq!(
        overlay.drain_wifi_setup_requests(),
        [WifiSetupRequest::Scan]
    );
}

#[test]
fn a_failed_reconfiguration_join_returns_to_its_list_with_the_dialog() {
    let mut overlay = wifi_only_board();
    overlay.on_device_state(DeviceState::WifiReconfiguration, false);
    overlay.on_setup_progress(SetupStep::ConnectingToWifi, "HomeNet");
    overlay.on_setup_progress(SetupStep::WifiConnectionFailed, "");
    assert_eq!(
        shown_failure(&overlay).map(|failure| failure.why),
        Some(JoinFailure::Failed)
    );
}

#[test]
fn a_tap_anywhere_closes_the_dialog_and_picks_nothing_beneath_it() {
    let mut overlay = joining_cafe_guest();
    overlay.on_setup_progress(SetupStep::WifiConnectionFailed, "");
    // Where Cafe Guest's row sits under the dialog's dimmed backdrop.
    let mut bare = list_showing(&[entry(1, "HomeNet"), open(2, "Cafe Guest")]);
    let row = list_target(&mut bare, &ui::ListKey::network(&open(2, "Cafe Guest")));
    let _ = overlay.render(
        &mut recorder_for(PANEL),
        PANEL,
        &english(),
        FrameKind::Fresh,
    );
    let _ = tap_drawing_the_press(&mut overlay, row);

    assert_eq!(overlay.drain_wifi_setup_requests(), [], "the row beneath");
    assert_eq!(shown_failure(&overlay), None, "the tap closed the dialog");
    assert!(shown_list(&overlay).is_some());
}

#[test]
fn a_new_setup_flow_opens_without_the_keyboard() {
    let mut overlay = typing_for_home_net();
    overlay.on_device_state(DeviceState::WifiReconfiguration, false);
    assert!(
        shown_list(&overlay).is_some(),
        "the new flow is on its list"
    );
    assert!(!overlay.covers_scene());
}

#[test]
fn the_keyboard_closes_when_a_join_takes_the_screen() {
    let mut overlay = typing_for_home_net();
    overlay.on_setup_progress(SetupStep::ConnectingToWifi, "Cafe Guest");
    let _ = overlay.render(
        &mut recorder_for(PANEL),
        PANEL,
        &english(),
        FrameKind::Fresh,
    );
    assert!(!overlay.covers_scene());
    assert_eq!(
        overlay.render_state.element_bounds(KEYBOARD_CANCEL),
        None,
        "the join's screen draws without the keyboard"
    );
}

#[test]
fn the_language_switch_and_the_list_share_a_screen_without_mistaking_each_others_taps() {
    let mut overlay = list_showing(&[open(2, "Cafe Guest")]);
    overlay.on_languages(&[Language::EN_GB, Language::EN_US]);
    overlay.on_language(Some(Language::EN_GB));

    let american = chip_center(&mut overlay, Language::EN_US);
    let _ = tap(&mut overlay, american);
    assert_eq!(
        overlay.drain_localization_requests(),
        vec![LocalizationRequest::SetLanguage(Language::EN_US)]
    );
    assert_eq!(overlay.drain_wifi_setup_requests(), [], "a chip is no row");

    let cafe = list_target(&mut overlay, &ui::ListKey::network(&open(2, "Cafe Guest")));
    let _ = tap_drawing_the_press(&mut overlay, cafe);
    assert!(
        overlay.drain_localization_requests().is_empty(),
        "a row is no chip"
    );
    assert_eq!(
        overlay.drain_wifi_setup_requests(),
        [WifiSetupRequest::Connect {
            ticket: WifiJoinTicket(0),
            id: bmc_system_overlay::WifiNetworkId::new(2),
            password: None
        }]
    );
}

#[test]
fn a_reconfiguration_join_on_the_list_returns_to_the_clock() {
    for operational_first in [true, false] {
        let mut overlay = joining_cafe_guest_in(DeviceState::WifiReconfiguration);
        overlay.on_setup_progress(SetupStep::ConnectingToWifi, "Cafe Guest");
        if operational_first {
            overlay.on_device_state(DeviceState::Operational, false);
            overlay.on_setup_progress(SetupStep::WifiReconfigSuccess, "");
        } else {
            overlay.on_setup_progress(SetupStep::WifiReconfigSuccess, "");
            overlay.on_device_state(DeviceState::Operational, false);
        }
        let tick = overlay.tick(t0());
        assert_eq!(
            overlay.view(),
            DeviceInfoView::Done,
            "operational first: {operational_first}"
        );
        assert!(!tick.visible, "operational first: {operational_first}");
    }
}
