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

use bmc_render::renderer::test_support::ShapingRecorder;
use bmc_render::ui::TouchHit;

use super::*;
use crate::ui::settings::RequestView;
use crate::ui::settings::confirm::{self, ConfirmView, Question};
use crate::*;

const DECK_CAPS: bmc_system_overlay::SettingsCaps = bmc_system_overlay::SettingsCaps {
    brightness: true,
    sound: true,
    wifi_setup: true,
};

const HIT: TouchHit = TouchHit {
    x: 10.0,
    y: 10.0,
    width: 288.0,
    height: 68.0,
};

fn overlay(t0: Instant) -> SettingsTrayOverlay {
    let mut overlay = SettingsTrayOverlay::new(None, t0);
    overlay.env = Box::new(NoNetworkEnv);
    overlay.on_capabilities(DECK_CAPS);
    overlay.on_alarm_management_offered();
    overlay
}

fn tap_night(overlay: &mut SettingsTrayOverlay, now: Instant) {
    overlay.apply_input(
        TrayInput {
            night_mode_tapped: true,
            ..TrayInput::default()
        },
        now,
    );
}

fn nav(overlay: &mut SettingsTrayOverlay, nav: Nav, now: Instant) {
    overlay.apply_input(
        TrayInput {
            nav: Some(nav),
            ..TrayInput::default()
        },
        now,
    );
}

fn in_settings(t0: Instant) -> SettingsTrayOverlay {
    let mut overlay = overlay(t0);
    nav(&mut overlay, Nav::OpenSettings, t0);
    overlay
}

fn touches(held: Option<&str>, click: Option<&str>) -> TouchInput {
    TouchInput {
        held: held.map(|key| (key.to_owned(), HIT)),
        click: click.map(|key| (key.to_owned(), HIT)),
        strokes: Vec::new(),
        arrived: true,
    }
}

fn alarm() -> ListedAlarm {
    ListedAlarm {
        id: "a1".to_owned(),
        hour: 7,
        minute: 0,
        days: crate::ui::settings::clock::Weekday::WEEKDAYS,
        enabled: true,
        next_ring: None,
    }
}

#[test]
fn the_alarm_list_reaches_the_view() {
    let t0 = Instant::now();
    let mut overlay = overlay(t0);
    assert_eq!(overlay.view(t0, &english()).alarm_data.alarms, None);
    overlay.on_alarms(&[alarm()]);
    assert_eq!(
        overlay.view(t0, &english()).alarm_data.alarms,
        Some(vec![alarm()])
    );
}

#[test]
fn the_same_alarm_list_again_asks_for_no_repaint() {
    let mut overlay = overlay(Instant::now());
    overlay.on_alarms(&[alarm()]);
    overlay.content_dirty = false;
    overlay.on_alarms(&[alarm()]);
    assert!(!overlay.content_dirty);
}

#[test]
fn the_view_reads_the_injected_wall_clock() {
    struct FixedClock;
    impl Env for FixedClock {
        fn snapshot_if_changed(&self, _seen: Option<SnapshotVersion>) -> Option<VersionedSnapshot> {
            None
        }

        fn wall_clock(&self) -> SystemTime {
            SystemTime::UNIX_EPOCH + Duration::from_hours(500_000)
        }
    }
    let t0 = Instant::now();
    let mut overlay = overlay(t0);
    overlay.env = Box::new(FixedClock);
    assert_eq!(
        overlay.view(t0, &english()).alarm_data.now,
        SystemTime::UNIX_EPOCH + Duration::from_hours(500_000)
    );
}

#[test]
fn the_12_hour_clock_reaches_the_view() {
    let t0 = Instant::now();
    let mut overlay = overlay(t0);
    overlay.on_time_system(TimeSystem::Hour12);
    assert_eq!(
        overlay.view(t0, &english()).alarm_data.clock,
        HourFormat::H12
    );
}

#[test]
fn an_open_editor_asks_bmc_when_its_draft_rings_and_shows_the_answer() {
    let t0 = Instant::now();
    let mut overlay = overlay(t0);
    overlay.on_alarms(&[]);
    let _ = overlay
        .alarms
        .on_touches(&touches(None, Some(crate::alarm_list::ADD_KEY)), &[], t0);
    let _ = overlay.tick(t0);
    let requests = overlay.drain_alarm_management_requests();
    let [AlarmManagementRequest::QueryDraftRing { serial, .. }] = requests.as_slice() else {
        panic!("expected one question about the draft, got {requests:?}");
    };
    let ring = Some(SystemTime::now() + Duration::from_hours(1));
    overlay.on_draft_ring(DraftRing {
        serial: *serial,
        ring,
    });
    assert_eq!(overlay.view(t0, &english()).alarm_data.draft_ring, ring);
}

#[test]
fn the_alarms_tile_opens_settings_on_alarms() {
    let t0 = Instant::now();
    let mut overlay = overlay(t0);
    overlay.apply_input(
        TrayInput::from_touches(&touches(None, Some(ui::main_page::ALARMS_KEY))),
        t0,
    );
    assert_eq!(overlay.screen, Screen::Settings(Category::Alarms));
}

#[test]
fn continue_setup_closes_the_tray_onto_the_setup_screen() {
    let t0 = Instant::now();
    let mut overlay = overlay(t0);
    overlay.apply_input(
        TrayInput::from_touches(&touches(None, Some(ui::main_page::CONTINUE_SETUP_KEY))),
        t0,
    );
    let _ = overlay.tick(t0 + Duration::from_millis(1));
    assert!(overlay.slide.is_dismissing());
}

#[test]
fn a_volume_drag_writes_once_per_stop_it_reaches() {
    let t0 = Instant::now();
    let mut overlay = overlay(t0);
    overlay.volume.value = 40;
    let drag = |fraction| TrayInput {
        volume_drag: Some(fraction),
        ..TrayInput::default()
    };
    overlay.apply_input(drag(0.41), t0);
    assert!(
        overlay.drain_settings_requests().is_empty(),
        "a finger inside the stop it started on writes nothing"
    );
    overlay.apply_input(drag(0.5), t0);
    assert_eq!(
        overlay.drain_settings_requests(),
        vec![SettingsRequest::SetVolume(50)]
    );
}

#[test]
fn night_mode_shows_the_state_it_was_turned_to_at_once() {
    let t0 = Instant::now();
    let mut overlay = overlay(t0);
    tap_night(&mut overlay, t0);
    let view = overlay.view(t0, &english());
    assert!(view.night_mode.is_some_and(|night| night.active));
    assert!(!view.night_pending, "a quick answer never shows the wait");
    assert!(
        overlay
            .view(t0 + PENDING_SHOWS_AFTER, &english())
            .night_pending
    );
}

#[test]
fn night_mode_confirmed_by_bmc_stops_waiting() {
    let t0 = Instant::now();
    let mut overlay = overlay(t0);
    tap_night(&mut overlay, t0);
    overlay.on_night_mode(true, Some("06:30"));
    assert!(
        !overlay
            .view(t0 + PENDING_SHOWS_AFTER, &english())
            .night_pending
    );
}

#[test]
fn night_mode_unanswered_falls_back_to_what_bmc_said() {
    let t0 = Instant::now();
    let mut overlay = overlay(t0);
    tap_night(&mut overlay, t0);
    let late = t0 + NIGHT_REQUEST_TIMEOUT;
    let _ = overlay.tick(late);
    let view = overlay.view(late, &english());
    assert!(view.night_mode.is_some_and(|night| !night.active));
}

#[test]
fn the_first_day_of_the_week_reaches_the_view() {
    let t0 = Instant::now();
    let mut overlay = overlay(t0);
    overlay.on_first_day_of_week(bmc_system_overlay::Weekday::Sunday);
    assert_eq!(
        overlay.view(t0, &english()).alarm_data.first_day,
        crate::ui::settings::clock::Weekday::Sunday
    );
}

#[test]
fn the_same_first_day_of_the_week_again_asks_for_no_repaint() {
    let mut overlay = overlay(Instant::now());
    overlay.on_first_day_of_week(bmc_system_overlay::Weekday::Sunday);
    overlay.content_dirty = false;
    overlay.on_first_day_of_week(bmc_system_overlay::Weekday::Sunday);
    assert!(!overlay.content_dirty);
}

fn tap(overlay: &mut SettingsTrayOverlay, key: &str, now: Instant) {
    overlay.apply_input(TrayInput::from_touches(&touches(None, Some(key))), now);
}

fn question(overlay: &SettingsTrayOverlay, now: Instant) -> Option<ConfirmView> {
    overlay.view(now, &english()).confirm
}

/// The tray on `category`'s page with `key`'s question open long enough to be answered at `t0`.
fn asking(category: Category, key: &str, t0: Instant) -> SettingsTrayOverlay {
    let opened = t0
        .checked_sub(CONFIRM_ARMS_AFTER)
        .expect("BUG: the test clock runs past the confirm guard");
    let mut overlay = in_settings(opened);
    nav(&mut overlay, Nav::Category(category), opened);
    tap(&mut overlay, key, opened);
    overlay
}

fn asking_restart(t0: Instant) -> SettingsTrayOverlay {
    asking(Category::System, ui::settings::system::RESTART_KEY, t0)
}

#[test]
fn a_tap_on_restart_asks_first() {
    let t0 = Instant::now();
    let overlay = asking_restart(t0);
    assert_eq!(
        question(&overlay, t0),
        Some(ConfirmView {
            question: Question::Restart,
            answer: RequestView::Idle,
        })
    );
}

#[test]
fn asking_sends_nothing() {
    let t0 = Instant::now();
    let mut overlay = asking_restart(t0);
    assert!(overlay.drain_settings_requests().is_empty());
}

#[test]
fn confirming_restart_sends_it() {
    let t0 = Instant::now();
    let mut overlay = asking_restart(t0);
    tap(&mut overlay, confirm::CONFIRM_KEY, t0);
    assert_eq!(
        overlay.drain_settings_requests(),
        vec![SettingsRequest::Restart]
    );
}

#[test]
fn a_confirmed_restart_waits_in_its_question() {
    let t0 = Instant::now();
    let mut overlay = asking_restart(t0);
    tap(&mut overlay, confirm::CONFIRM_KEY, t0);
    assert_eq!(
        question(&overlay, t0 + PENDING_SHOWS_AFTER).map(|view| view.answer),
        Some(RequestView::Pending)
    );
}

#[test]
fn a_quick_restart_answer_never_shows_the_wait_in_its_question() {
    let t0 = Instant::now();
    let mut overlay = asking_restart(t0);
    tap(&mut overlay, confirm::CONFIRM_KEY, t0);
    assert_eq!(
        question(&overlay, t0).map(|view| view.answer),
        Some(RequestView::Idle)
    );
}

#[test]
fn a_second_confirm_while_the_restart_is_out_sends_nothing_more() {
    let t0 = Instant::now();
    let mut overlay = asking_restart(t0);
    tap(&mut overlay, confirm::CONFIRM_KEY, t0);
    tap(&mut overlay, confirm::CONFIRM_KEY, t0);
    assert_eq!(overlay.drain_settings_requests().len(), 1);
}

#[test]
fn cancel_closes_the_question_without_acting() {
    let t0 = Instant::now();
    let mut overlay = asking_restart(t0);
    tap(&mut overlay, confirm::CANCEL_KEY, t0);
    assert_eq!(question(&overlay, t0), None);
    assert!(overlay.drain_settings_requests().is_empty());
}

#[test]
fn a_tap_beside_the_question_cancels_it() {
    let t0 = Instant::now();
    let mut overlay = asking_restart(t0);
    tap(&mut overlay, confirm::OUTSIDE_KEY, t0);
    assert_eq!(question(&overlay, t0), None);
}

#[test]
fn a_refused_restart_stays_in_its_question_after_the_rows_hint_clears() {
    let t0 = Instant::now();
    let mut overlay = asking_restart(t0);
    tap(&mut overlay, confirm::CONFIRM_KEY, t0);
    overlay.on_restart_declined(RestartDeclined::Worded(
        "An upgrade is in progress".to_owned(),
    ));
    overlay.advance_buttons(t0 + fsm::ERROR_DISPLAY + Duration::from_secs(1));
    assert_eq!(
        question(&overlay, t0).map(|view| view.answer),
        Some(RequestView::Failed(Some(
            "An upgrade is in progress".to_owned()
        )))
    );
}

#[test]
fn a_restart_the_deck_never_carried_out_fails_in_its_question() {
    let t0 = Instant::now();
    let mut overlay = asking_restart(t0);
    tap(&mut overlay, confirm::CONFIRM_KEY, t0);
    overlay.advance_buttons(t0 + fsm::RESTART_TIMEOUT);
    assert_eq!(
        question(&overlay, t0).map(|view| view.answer),
        Some(RequestView::Failed(None))
    );
}

#[test]
fn a_failed_restart_can_be_confirmed_again() {
    let t0 = Instant::now();
    let mut overlay = asking_restart(t0);
    tap(&mut overlay, confirm::CONFIRM_KEY, t0);
    let failed = t0 + fsm::RESTART_TIMEOUT;
    overlay.advance_buttons(failed);
    let _ = overlay.drain_settings_requests();
    tap(&mut overlay, confirm::CONFIRM_KEY, failed);
    assert_eq!(
        overlay.drain_settings_requests(),
        vec![SettingsRequest::Restart]
    );
}

#[test]
fn a_restart_already_on_its_way_asks_nothing() {
    let t0 = Instant::now();
    let mut overlay = in_settings(t0);
    nav(&mut overlay, Nav::Category(Category::System), t0);
    overlay.restart.fsm = RestartState::Pending { since: t0 };
    tap(&mut overlay, ui::settings::system::RESTART_KEY, t0);
    assert_eq!(question(&overlay, t0), None);
}

#[test]
fn a_deck_without_wifi_setup_never_starts_it() {
    let t0 = Instant::now();
    let mut overlay = in_settings(t0);
    overlay.on_capabilities(bmc_system_overlay::SettingsCaps {
        wifi_setup: false,
        ..DECK_CAPS
    });
    nav(&mut overlay, Nav::Category(Category::Network), t0);
    tap(&mut overlay, ui::settings::RECONFIGURE_KEY, t0);
    assert!(overlay.drain_settings_requests().is_empty());
}

#[test]
fn leaving_the_page_closes_its_question() {
    let t0 = Instant::now();
    let mut overlay = asking_restart(t0);
    nav(&mut overlay, Nav::Back, t0);
    assert_eq!(question(&overlay, t0), None);
}

#[test]
fn a_dismiss_closes_the_question() {
    let t0 = Instant::now();
    let mut overlay = asking_restart(t0);
    overlay.begin_dismiss();
    assert_eq!(question(&overlay, t0), None);
}

/// The tray on the Alarms page with the editor open on its one alarm.
fn editing(t0: Instant) -> SettingsTrayOverlay {
    let mut overlay = in_settings(t0);
    overlay.on_alarms(&[alarm()]);
    let _ = overlay.alarms.on_touches(
        &touches(None, Some(&crate::alarm_list::row_key("a1"))),
        &[alarm()],
        t0,
    );
    assert!(overlay.view(t0, &english()).editor.is_some());
    overlay
}

#[test]
fn a_dismiss_drops_an_open_draft() {
    let t0 = Instant::now();
    let mut overlay = editing(t0);
    overlay.begin_dismiss();
    assert!(overlay.view(t0, &english()).editor.is_none());
}

#[test]
fn an_alarm_closes_settings() {
    let mut overlay = in_settings(Instant::now());
    overlay.on_preempted(true);
    assert!(overlay.slide.is_dismissing());
}

#[test]
fn an_alarm_closes_the_alarm_editor() {
    let t0 = Instant::now();
    let mut overlay = editing(t0);
    overlay.on_preempted(true);
    assert!(overlay.view(t0, &english()).editor.is_none());
}

#[test]
fn a_reveal_never_shows_an_editor_left_open() {
    let t0 = Instant::now();
    let mut overlay = editing(t0);
    overlay.on_reveal();
    assert!(overlay.view(t0, &english()).editor.is_none());
}

#[test]
fn settings_opens_on_alarms() {
    let overlay = in_settings(Instant::now());
    assert_eq!(overlay.screen, Screen::Settings(Category::Alarms));
}

#[test]
fn settings_opens_on_scenes_where_there_are_no_alarms() {
    let t0 = Instant::now();
    let mut overlay = SettingsTrayOverlay::new(None, t0);
    overlay.env = Box::new(NoNetworkEnv);
    overlay.on_capabilities(DECK_CAPS);
    overlay.on_scenes(&[]);
    nav(&mut overlay, Nav::OpenSettings, t0);
    assert_eq!(overlay.screen, Screen::Settings(Category::Scenes));
}

#[test]
fn settings_leaves_scenes_out_where_the_compositor_lists_none() {
    let t0 = Instant::now();
    let mut overlay = SettingsTrayOverlay::new(None, t0);
    overlay.env = Box::new(NoNetworkEnv);
    overlay.on_capabilities(DECK_CAPS);
    nav(&mut overlay, Nav::OpenSettings, t0);
    assert_eq!(overlay.screen, Screen::Settings(Category::Network));
}

#[test]
fn a_category_tap_shows_its_page_and_back_returns_to_the_main_page() {
    let t0 = Instant::now();
    let mut overlay = in_settings(t0);
    nav(&mut overlay, Nav::Category(Category::Network), t0);
    assert_eq!(overlay.screen, Screen::Settings(Category::Network));
    nav(&mut overlay, Nav::Back, t0);
    assert_eq!(overlay.screen, Screen::Main);
}

#[test]
fn every_reveal_starts_on_the_main_page() {
    let mut overlay = in_settings(Instant::now());
    overlay.on_reveal();
    assert_eq!(overlay.screen, Screen::Main);
}

#[test]
fn settings_outlasts_the_main_page_timeout() {
    let t0 = Instant::now();
    let mut overlay = in_settings(t0);
    let _ = overlay.tick(t0 + INACTIVITY_TIMEOUT + Duration::from_secs(1));
    assert!(!overlay.slide.is_dismissing());
    let _ = overlay.tick(t0 + SETTINGS_INACTIVITY_TIMEOUT);
    assert!(overlay.slide.is_dismissing());
}

#[test]
fn the_main_page_keeps_its_short_timeout() {
    let t0 = Instant::now();
    let mut overlay = overlay(t0);
    let _ = overlay.tick(t0 + INACTIVITY_TIMEOUT);
    assert!(overlay.slide.is_dismissing());
}

fn swipe_up(overlay: &mut SettingsTrayOverlay, t0: Instant) {
    for (event, at) in [
        (
            TouchEvent::Down {
                id: 0,
                x: 640.0,
                y: 400.0,
            },
            0,
        ),
        (
            TouchEvent::Motion {
                id: 0,
                x: 640.0,
                y: 100.0,
            },
            50,
        ),
        (TouchEvent::Up { id: 0 }, 60),
    ] {
        overlay.on_touch_at(event, t0 + Duration::from_millis(at));
    }
}

#[test]
fn a_swipe_up_closes_the_main_page() {
    let t0 = Instant::now();
    let mut overlay = overlay(t0);
    swipe_up(&mut overlay, t0);
    assert!(overlay.slide.is_dismissing());
}

#[test]
fn a_swipe_up_leaves_settings_open() {
    let t0 = Instant::now();
    let mut overlay = in_settings(t0);
    swipe_up(&mut overlay, t0);
    assert!(!overlay.slide.is_dismissing());
}

#[test]
fn a_press_on_a_category_ripples_until_it_fades_after_the_lift() {
    let t0 = Instant::now();
    let mut overlay = in_settings(t0);
    let key = Category::Network.key();
    overlay.advance_motion(&touches(Some(key), None), t0);
    assert!(
        overlay.motion_moving(t0),
        "the ripple spreads under the finger"
    );
    overlay.advance_motion(&touches(None, Some(key)), t0 + FRAME);
    let faded = t0 + FRAME + Duration::from_secs(1);
    overlay.advance_motion(&TouchInput::default(), faded);
    assert!(!overlay.motion_moving(faded));
    assert_eq!(overlay.press, None);
}

#[test]
fn a_dismiss_lets_the_close_buttons_ripple_go() {
    let t0 = Instant::now();
    let mut overlay = in_settings(t0);
    overlay.advance_motion(&touches(None, Some(ui::CLOSE_KEY)), t0);
    assert!(overlay.motion_moving(t0), "the tap ripples");
    overlay.begin_dismiss();
    assert!(
        !overlay.motion_moving(t0),
        "the slide-out needs no new tree"
    );
}

#[test]
fn a_tap_resolved_at_once_still_ripples() {
    let t0 = Instant::now();
    let mut overlay = in_settings(t0);
    overlay.advance_motion(&touches(None, Some(ui::settings::BACK_KEY)), t0);
    assert!(overlay.view(t0, &english()).press.is_some());
}

#[test]
fn a_press_on_a_control_without_a_ripple_draws_none() {
    let t0 = Instant::now();
    let mut overlay = in_settings(t0);
    overlay.advance_motion(&touches(Some("network_ip"), None), t0);
    assert_eq!(overlay.press, None);
}

/// The row shows the cable rather than the setup network, so once the tray is pulled down again
/// the hold works as it does without a setup.
#[test]
fn a_setup_the_cable_parked_can_be_started_again() {
    let t0 = Instant::now();
    let mut overlay = overlay(t0);
    overlay.on_wifi_ap(Some("Braiins-Deck-Setup"));
    overlay.cable = Cable {
        carries_uplink: true,
        parks_setup_ap: true,
    };
    overlay.on_reveal();
    assert_eq!(overlay.reconfigure_hint(t0), ReconfigureHint::Rest);
    assert!(overlay.reconfigure_answers());
}

#[test]
fn setup_running_when_the_tray_reopens_keeps_the_row_from_starting_it_again() {
    let t0 = Instant::now();
    let mut overlay = overlay(t0);
    overlay.on_wifi_ap(Some("Braiins-Deck-Setup"));
    overlay.on_reveal();
    nav(&mut overlay, Nav::OpenSettings, t0);
    nav(&mut overlay, Nav::Category(Category::Network), t0);
    assert_eq!(overlay.reconfigure_hint(t0), ReconfigureHint::SetupRunning);
    let viewport = OverlayViewport::rectangular(1_280, 480);
    let mut warm_up = ShapingRecorder::new(1_280.0, 480.0);
    let _ = overlay.render(&mut warm_up, viewport, &english(), FrameKind::Fresh);
    let title = warm_up
        .paragraphs
        .iter()
        .find(|paragraph| paragraph.text == "Reconfigure Wi-Fi")
        .expect("BUG: the Network page draws its Reconfigure Wi-Fi row");
    overlay.on_touch(TouchEvent::Down {
        id: 0,
        x: f64::from(title.x + 10.0),
        y: f64::from(title.y + 10.0),
    });
    let _ = overlay.render(
        &mut ShapingRecorder::new(1_280.0, 480.0),
        viewport,
        &english(),
        FrameKind::Fresh,
    );
    let _ = overlay.tick(t0 + Duration::from_secs(10));
    assert!(overlay.drain_settings_requests().is_empty());
}

#[test]
fn an_unavailable_row_asks_for_no_repaints() {
    let t0 = Instant::now();
    let mut overlay = in_settings(t0);
    overlay.on_capabilities(bmc_system_overlay::SettingsCaps {
        wifi_setup: false,
        ..DECK_CAPS
    });
    nav(&mut overlay, Nav::Category(Category::Network), t0);
    let _ = overlay.render(
        &mut ShapingRecorder::new(1_280.0, 480.0),
        OverlayViewport::rectangular(1_280, 480),
        &english(),
        FrameKind::Fresh,
    );
    overlay.content_dirty = false;
    assert!(!overlay.tick(t0 + Duration::from_secs(1)).wants_render);
}

/// Renders the page on show, then taps where the paragraph reading `text` was drawn.
fn tap_drawn_text(overlay: &mut SettingsTrayOverlay, text: &str) {
    let viewport = OverlayViewport::rectangular(1_280, 480);
    let mut warm_up = ShapingRecorder::new(1_280.0, 480.0);
    let _ = overlay.render(&mut warm_up, viewport, &english(), FrameKind::Fresh);
    let drawn = warm_up
        .paragraphs
        .iter()
        .find(|paragraph| paragraph.text == text)
        .unwrap_or_else(|| panic!("BUG: the page draws {text}"));
    overlay.on_touch(TouchEvent::Down {
        id: 0,
        x: f64::from(drawn.x + 10.0),
        y: f64::from(drawn.y + 10.0),
    });
    overlay.on_touch(TouchEvent::Up { id: 0 });
    let _ = overlay.render(
        &mut ShapingRecorder::new(1_280.0, 480.0),
        viewport,
        &english(),
        FrameKind::Fresh,
    );
}

/// The Deck's tray on Settings › Network, on its Wi-Fi network with an address or offline.
fn on_network(online: bool, t0: Instant) -> SettingsTrayOverlay {
    let mut overlay = in_settings(t0);
    nav(&mut overlay, Nav::Category(Category::Network), t0);
    if online {
        overlay.ssid = Some("Home".to_owned());
        overlay.station_ip = Some(Ipv4Addr::new(192, 168, 1, 42));
        overlay.ip = Some("192.168.1.42".to_owned());
    }
    overlay
}

/// Touches through real frames: setup opens on the screen under the tray, so the tray gets out of its way.
#[test]
fn reconfigure_while_connected_closes_the_tray_at_once() {
    let t0 = Instant::now();
    let mut overlay = on_network(true, t0);
    tap_drawn_text(&mut overlay, "Reconfigure Wi-Fi");
    let _ = overlay.tick(t0 + Duration::from_millis(1));
    assert_eq!(
        (
            overlay.drain_settings_requests(),
            question(&overlay, t0),
            overlay.slide.is_dismissing()
        ),
        (vec![SettingsRequest::ReconfigureWifi], None, true)
    );
}

#[test]
fn reconfigure_while_offline_shows_starting_and_stays_open() {
    let t0 = Instant::now();
    let mut overlay = on_network(false, t0);
    tap(&mut overlay, ui::settings::RECONFIGURE_KEY, t0);
    let shown = t0 + PENDING_SHOWS_AFTER;
    let _ = overlay.tick(shown);
    assert_eq!(
        (
            overlay.drain_settings_requests(),
            overlay.reconfigure_hint(shown),
            overlay.slide.is_dismissing()
        ),
        (
            vec![SettingsRequest::ReconfigureWifi],
            ReconfigureHint::Starting,
            false
        )
    );
}

#[test]
fn the_tray_closes_once_the_setup_ap_is_up() {
    let t0 = Instant::now();
    let mut overlay = on_network(false, t0);
    tap(&mut overlay, ui::settings::RECONFIGURE_KEY, t0);
    overlay.on_wifi_ap(Some("Braiins-Deck-Setup-A1B2C3"));
    let _ = overlay.tick(t0 + Duration::from_millis(1));
    assert!(overlay.slide.is_dismissing());
}

#[test]
fn a_setup_ap_the_tray_did_not_ask_for_leaves_it_open() {
    let t0 = Instant::now();
    let mut overlay = on_network(false, t0);
    overlay.on_wifi_ap(Some("Braiins-Deck-Setup-A1B2C3"));
    let _ = overlay.tick(t0 + Duration::from_millis(1));
    assert!(!overlay.slide.is_dismissing());
}

#[test]
fn a_setup_that_never_starts_reads_failed() {
    let t0 = Instant::now();
    let mut overlay = on_network(false, t0);
    tap(&mut overlay, ui::settings::RECONFIGURE_KEY, t0);
    let timed_out = t0 + fsm::RECONFIGURE_TIMEOUT;
    overlay.advance_buttons(timed_out);
    assert_eq!(overlay.reconfigure_hint(timed_out), ReconfigureHint::Failed);
}

#[test]
fn a_setup_hotspot_already_up_keeps_the_tray_from_starting_another() {
    let t0 = Instant::now();
    let mut overlay = on_network(true, t0);
    overlay.on_wifi_ap(Some("Braiins-Deck-Setup-A1B2C3"));
    tap(&mut overlay, ui::settings::RECONFIGURE_KEY, t0);
    assert!(overlay.drain_settings_requests().is_empty());
}

fn on_system(t0: Instant) -> SettingsTrayOverlay {
    let mut overlay = in_settings(t0);
    nav(&mut overlay, Nav::Category(Category::System), t0);
    overlay
}

/// Renders the System page, then taps its Restart row where it was drawn.
fn tap_restart(overlay: &mut SettingsTrayOverlay) {
    let viewport = OverlayViewport::rectangular(1_280, 480);
    let mut warm_up = ShapingRecorder::new(1_280.0, 480.0);
    let _ = overlay.render(&mut warm_up, viewport, &english(), FrameKind::Fresh);
    let title = warm_up
        .paragraphs
        .iter()
        .find(|paragraph| paragraph.text == "Restart")
        .expect("BUG: the System page draws its Restart row");
    overlay.on_touch(TouchEvent::Down {
        id: 0,
        x: f64::from(title.x + 10.0),
        y: f64::from(title.y + 10.0),
    });
    overlay.on_touch(TouchEvent::Up { id: 0 });
    let _ = overlay.render(
        &mut ShapingRecorder::new(1_280.0, 480.0),
        viewport,
        &english(),
        FrameKind::Fresh,
    );
}

/// Touches through real frames: the row the System page draws asks its question.
#[test]
fn a_tap_on_the_drawn_restart_row_asks_first() {
    let t0 = Instant::now();
    let mut overlay = on_system(t0);
    tap_restart(&mut overlay);
    assert_eq!(
        question(&overlay, t0).map(|view| view.question),
        Some(Question::Restart)
    );
}

#[test]
fn a_compositor_without_restart_never_asks_to_restart() {
    let t0 = Instant::now();
    let mut overlay = SettingsTrayOverlay::new(None, t0);
    overlay.env = Box::new(NoNetworkEnv);
    nav(&mut overlay, Nav::OpenSettings, t0);
    nav(&mut overlay, Nav::Category(Category::System), t0);
    tap_restart(&mut overlay);
    assert_eq!(question(&overlay, t0), None);
}

#[test]
fn a_quick_restart_never_shows_the_wait() {
    let t0 = Instant::now();
    let mut overlay = on_system(t0);
    overlay.restart.fsm = RestartState::Pending { since: t0 };
    assert_eq!(overlay.restart_hint(t0), RestartHint::Rest);
    assert_eq!(
        overlay.restart_hint(t0 + PENDING_SHOWS_AFTER),
        RestartHint::Restarting
    );
}

#[test]
fn the_restart_wait_showing_repaints_the_system_page() {
    let t0 = Instant::now();
    let mut overlay = on_system(t0);
    overlay.restart.fsm = RestartState::Pending { since: t0 };
    let early = overlay.tick(t0);
    assert_eq!(early.next_wake, Some(t0 + PENDING_SHOWS_AFTER));
    overlay.content_dirty = false;
    let shown = overlay.tick(t0 + PENDING_SHOWS_AFTER);
    assert!(shown.wants_render);
}

#[test]
fn a_declined_restart_reaches_the_page_with_bmcs_reason() {
    let t0 = Instant::now();
    let mut overlay = on_system(t0);
    overlay.on_restart_declined(RestartDeclined::Reason(
        bmc_system_overlay::DeclineReason::UpgradeInProgress,
    ));
    assert_eq!(
        overlay.view(Instant::now(), &english()).restart,
        RestartHint::Declined(RestartDeclined::Reason(
            bmc_system_overlay::DeclineReason::UpgradeInProgress,
        ))
    );
}

#[test]
fn a_decline_the_tray_has_no_words_for_reads_as_a_failure() {
    let t0 = Instant::now();
    let mut overlay = on_system(t0);
    overlay.on_restart_declined(RestartDeclined::Unknown);
    assert_eq!(overlay.restart_hint(Instant::now()), RestartHint::Failed);
}

#[test]
fn a_restart_bmc_never_answers_fails_and_clears() {
    let t0 = Instant::now();
    let mut overlay = on_system(t0);
    overlay.restart.fsm = RestartState::Pending { since: t0 };
    let timed_out = t0 + fsm::RESTART_TIMEOUT;
    let _ = overlay.tick(timed_out);
    assert_eq!(overlay.restart_hint(timed_out), RestartHint::Failed);
    let cleared = timed_out + fsm::ERROR_DISPLAY;
    let _ = overlay.tick(cleared);
    assert_eq!(overlay.restart_hint(cleared), RestartHint::Rest);
}

#[test]
fn a_double_tap_on_the_reconfigure_row_starts_setup_once() {
    let t0 = Instant::now();
    let mut overlay = in_settings(t0);
    nav(&mut overlay, Nav::Category(Category::Network), t0);
    tap_drawn_text(&mut overlay, "Choose a network");
    tap_drawn_text(&mut overlay, "Choose a network");
    assert_eq!(
        overlay.drain_settings_requests(),
        vec![SettingsRequest::ReconfigureWifi]
    );
}

/// The tray on Settings › Network, remembering `saved` and on `connected`.
fn remembering(saved: &[&str], connected: Option<&str>, t0: Instant) -> SettingsTrayOverlay {
    let opened = t0
        .checked_sub(CONFIRM_ARMS_AFTER)
        .expect("BUG: the test clock runs past the confirm guard");
    let mut overlay = in_settings(opened);
    overlay.saved_networks = saved.iter().map(|&ssid| ssid.to_owned()).collect();
    overlay.ssid = connected.map(str::to_owned);
    overlay.station_ip = connected.map(|_| Ipv4Addr::new(192, 168, 1, 42));
    nav(&mut overlay, Nav::Category(Category::Network), opened);
    overlay
}

fn asking_to_forget(index: usize, t0: Instant) -> SettingsTrayOverlay {
    let mut overlay = remembering(&["Home", "Office"], Some("Home"), t0);
    let opened = t0
        .checked_sub(CONFIRM_ARMS_AFTER)
        .expect("BUG: the test clock runs past the confirm guard");
    tap(&mut overlay, &ui::settings::forget_key(index), opened);
    overlay
}

#[test]
fn the_trash_button_asks_to_forget() {
    let t0 = Instant::now();
    let overlay = asking_to_forget(1, t0);
    assert_eq!(
        question(&overlay, t0).map(|view| view.question),
        Some(Question::ForgetWifi {
            ssid: "Office".to_owned(),
            connected: false,
        })
    );
}

#[test]
fn forgetting_the_network_the_deck_is_on_says_so() {
    let t0 = Instant::now();
    let overlay = asking_to_forget(0, t0);
    assert_eq!(
        question(&overlay, t0).map(|view| view.question),
        Some(Question::ForgetWifi {
            ssid: "Home".to_owned(),
            connected: true,
        })
    );
}

#[test]
fn the_network_a_setup_hotspot_replaced_is_not_the_one_the_deck_is_on() {
    let t0 = Instant::now();
    let mut overlay = remembering(&["Home"], Some("Home"), t0);
    overlay.on_wifi_ap(Some("Braiins-Deck-Setup-A1B2C3"));
    tap(&mut overlay, &ui::settings::forget_key(0), t0);
    assert_eq!(
        question(&overlay, t0).map(|view| view.question),
        Some(Question::ForgetWifi {
            ssid: "Home".to_owned(),
            connected: false,
        })
    );
}

#[test]
fn confirming_a_forget_sends_it_and_closes_the_question() {
    let t0 = Instant::now();
    let mut overlay = asking_to_forget(1, t0);
    tap(&mut overlay, confirm::CONFIRM_KEY, t0);
    assert_eq!(
        (overlay.drain_settings_requests(), question(&overlay, t0)),
        (vec![SettingsRequest::ForgetWifi("Office".to_owned())], None)
    );
}

#[test]
fn cancelling_a_forget_sends_nothing() {
    let t0 = Instant::now();
    let mut overlay = asking_to_forget(1, t0);
    tap(&mut overlay, confirm::CANCEL_KEY, t0);
    assert!(overlay.drain_settings_requests().is_empty());
}

#[test]
fn a_deck_without_wifi_setup_never_asks_to_forget() {
    let t0 = Instant::now();
    let mut overlay = remembering(&["Home"], None, t0);
    overlay.on_capabilities(bmc_system_overlay::SettingsCaps {
        wifi_setup: false,
        ..DECK_CAPS
    });
    tap(&mut overlay, &ui::settings::forget_key(0), t0);
    assert_eq!(question(&overlay, t0), None);
}

#[test]
fn a_row_past_the_saved_list_asks_nothing() {
    let t0 = Instant::now();
    let mut overlay = remembering(&["Home"], None, t0);
    tap(&mut overlay, &ui::settings::forget_key(3), t0);
    assert_eq!(question(&overlay, t0), None);
}

#[test]
fn the_saved_list_pages_down_and_stops_at_the_last_page() {
    let t0 = Instant::now();
    let saved = ["A", "B", "C", "D", "E"];
    let mut overlay = remembering(&saved, None, t0);
    tap(&mut overlay, ui::settings::SAVED_PAGE_DOWN_KEY, t0);
    tap(&mut overlay, ui::settings::SAVED_PAGE_DOWN_KEY, t0);
    assert_eq!(overlay.view(t0, &english()).saved_page, 1);
}

#[test]
fn a_saved_list_that_shrinks_pulls_the_page_back() {
    struct ShrunkEnv;
    impl Env for ShrunkEnv {
        fn snapshot_if_changed(&self, seen: Option<SnapshotVersion>) -> Option<VersionedSnapshot> {
            seen.is_none().then(|| VersionedSnapshot {
                version: SnapshotVersion::FIRST,
                snapshot: bmc_system_overlay::Snapshot {
                    ipv4: None,
                    station_ipv4: None,
                    station_ssid: None,
                    saved_ssids: vec!["Home".to_owned()],
                    wifi_signal_dbm: None,
                    cable_uplink: false,
                },
            })
        }
    }
    let t0 = Instant::now();
    let mut overlay = remembering(&["A", "B", "C", "D", "E"], None, t0);
    tap(&mut overlay, ui::settings::SAVED_PAGE_DOWN_KEY, t0);
    overlay.env = Box::new(ShrunkEnv);
    let _ = overlay.tick(t0);
    let view = overlay.view(t0, &english());
    assert_eq!(
        (view.saved_networks, view.saved_page),
        (vec!["Home".to_owned()], 0)
    );
}

/// Touches through real frames: a saved network's row joins it,
/// and the tray stays on the Network page, which shows the join.
#[test]
fn tapping_a_saved_network_joins_it_and_keeps_the_tray_open() {
    let t0 = Instant::now();
    let mut overlay = remembering(&["Home", "Office"], Some("Home"), t0);
    tap_drawn_text(&mut overlay, "Office");
    let _ = overlay.tick(t0 + Duration::from_millis(1));
    assert_eq!(
        (
            overlay.drain_settings_requests(),
            question(&overlay, t0),
            overlay.slide.is_dismissing()
        ),
        (
            vec![SettingsRequest::JoinWifi("Office".to_owned())],
            None,
            false
        )
    );
}

/// The tray on Settings › Network, on Home, having asked at `t0` to join Office.
fn joining_office(t0: Instant) -> SettingsTrayOverlay {
    let mut overlay = remembering(&["Home", "Office", "Cafe"], Some("Home"), t0);
    overlay.on_wifi_status_at(
        WifiStatus {
            state: WifiState::Connected,
            ssid: "Home".to_owned(),
            retry_in: Duration::ZERO,
        },
        t0,
    );
    tap(&mut overlay, &ui::settings::saved_key(1), t0);
    overlay.drain_settings_requests();
    overlay
}

fn wifi(state: WifiState, ssid: &str) -> WifiStatus {
    WifiStatus {
        state,
        ssid: ssid.to_owned(),
        retry_in: Duration::ZERO,
    }
}

#[test]
fn a_tapped_network_shows_joining_before_bmc_says_so() {
    let t0 = Instant::now();
    let overlay = joining_office(t0);
    assert_eq!(
        overlay.view(t0, &english()).wifi_status,
        Some(NetworkStatus::Joining("Office".to_owned()))
    );
}

#[test]
fn another_network_tapped_while_a_join_is_asked_for_replaces_it() {
    let t0 = Instant::now();
    let mut overlay = joining_office(t0);
    tap(&mut overlay, &ui::settings::saved_key(2), t0);
    assert_eq!(
        overlay.drain_settings_requests(),
        vec![SettingsRequest::JoinWifi("Cafe".to_owned())]
    );
}

#[test]
fn another_network_tapped_shows_joining_it_at_once() {
    let t0 = Instant::now();
    let mut overlay = joining_office(t0);
    overlay.on_wifi_status_at(wifi(WifiState::Joining, "Office"), t0);
    tap(&mut overlay, &ui::settings::saved_key(2), t0);
    assert_eq!(
        overlay.view(t0, &english()).wifi_status,
        Some(NetworkStatus::Joining("Cafe".to_owned()))
    );
}

#[test]
fn the_other_rows_stay_live_while_bmc_joins() {
    let t0 = Instant::now();
    let mut overlay = joining_office(t0);
    overlay.on_wifi_status_at(wifi(WifiState::Joining, "Office"), t0);
    assert_eq!(
        overlay.view(t0, &english()).saved_joinable,
        [false, false, true],
        "another network joins; neither the one the Deck is on nor the one it joins"
    );
}

#[test]
fn stop_joining_asks_bmc_to_stop() {
    let t0 = Instant::now();
    let mut overlay = joining_office(t0);
    overlay.on_wifi_status_at(wifi(WifiState::Joining, "Office"), t0);
    tap(&mut overlay, ui::settings::STOP_JOIN_KEY, t0);
    assert_eq!(
        overlay.drain_settings_requests(),
        vec![SettingsRequest::StopWifiJoin]
    );
}

#[test]
fn stop_joining_before_bmc_takes_the_join_up_shows_the_network_the_deck_is_on() {
    let t0 = Instant::now();
    let mut overlay = joining_office(t0);
    tap(&mut overlay, ui::settings::STOP_JOIN_KEY, t0);
    assert_eq!(
        overlay.view(t0, &english()).wifi_status,
        Some(NetworkStatus::Connected("Home".to_owned()))
    );
}

#[test]
fn a_stopped_join_shows_no_failure_once_bmc_is_back() {
    let t0 = Instant::now();
    let mut overlay = joining_office(t0);
    overlay.on_wifi_status_at(wifi(WifiState::Joining, "Office"), t0);
    tap(&mut overlay, ui::settings::STOP_JOIN_KEY, t0);
    overlay.on_wifi_status_at(wifi(WifiState::Connected, "Home"), t0);
    assert_eq!(
        overlay.view(t0, &english()).wifi_status,
        Some(NetworkStatus::Connected("Home".to_owned()))
    );
}

#[test]
fn stop_joining_sends_nothing_with_no_join_under_way() {
    let t0 = Instant::now();
    let mut overlay = remembering(&["Home", "Office"], Some("Home"), t0);
    overlay.on_wifi_status_at(wifi(WifiState::Connected, "Home"), t0);
    tap(&mut overlay, ui::settings::STOP_JOIN_KEY, t0);
    assert!(overlay.drain_settings_requests().is_empty());
}

#[test]
fn reconfigure_is_held_while_a_join_runs() {
    let t0 = Instant::now();
    let overlay = joining_office(t0);
    assert_eq!(overlay.reconfigure_hint(t0), ReconfigureHint::Joining);
}

#[test]
fn a_tap_on_reconfigure_sends_nothing_while_a_join_runs() {
    let t0 = Instant::now();
    let mut overlay = joining_office(t0);
    tap(&mut overlay, ui::settings::RECONFIGURE_KEY, t0);
    assert!(overlay.drain_settings_requests().is_empty());
}

#[test]
fn the_join_bmc_reports_follows_the_one_asked_for() {
    let t0 = Instant::now();
    let mut overlay = joining_office(t0);
    overlay.on_wifi_status_at(wifi(WifiState::Joining, "Office"), t0);
    overlay.on_wifi_status_at(wifi(WifiState::Connected, "Office"), t0);
    assert_eq!(
        overlay.view(t0, &english()).wifi_status,
        Some(NetworkStatus::Connected("Office".to_owned()))
    );
}

#[test]
fn a_failed_join_shows_on_the_page() {
    let t0 = Instant::now();
    let mut overlay = joining_office(t0);
    overlay.on_wifi_status_at(wifi(WifiState::Joining, "Office"), t0);
    overlay.on_wifi_status_at(wifi(WifiState::Connected, "Home"), t0);
    overlay.on_wifi_join_failed_at("Office", t0);
    assert_eq!(
        overlay.view(t0, &english()).wifi_status,
        Some(NetworkStatus::JoinFailed("Office".to_owned()))
    );
}

#[test]
fn a_failed_join_keeps_the_tray_open() {
    let t0 = Instant::now();
    let mut overlay = joining_office(t0);
    overlay.on_wifi_join_failed_at("Office", t0);
    let _ = overlay.tick(t0 + Duration::from_millis(1));
    assert!(!overlay.slide.is_dismissing());
}

#[test]
fn a_failed_join_can_be_tried_again() {
    let t0 = Instant::now();
    let mut overlay = joining_office(t0);
    overlay.on_wifi_join_failed_at("Office", t0);
    tap(&mut overlay, &ui::settings::saved_key(1), t0);
    assert_eq!(
        overlay.drain_settings_requests(),
        vec![SettingsRequest::JoinWifi("Office".to_owned())]
    );
}

#[test]
fn a_failed_join_gives_way_to_the_wifi_status_after_a_while() {
    let t0 = Instant::now();
    let mut overlay = joining_office(t0);
    overlay.on_wifi_status_at(wifi(WifiState::Connected, "Home"), t0);
    overlay.on_wifi_join_failed_at("Office", t0);
    let later = t0 + Duration::from_secs(10);
    let _ = overlay.tick(later);
    assert_eq!(
        overlay.view(later, &english()).wifi_status,
        Some(NetworkStatus::Connected("Home".to_owned()))
    );
}

#[test]
fn a_failed_join_wakes_the_tray_when_it_clears() {
    let t0 = Instant::now();
    let mut overlay = joining_office(t0);
    overlay.on_wifi_join_failed_at("Office", t0);
    assert_eq!(
        overlay.tick(t0 + Duration::from_millis(9_500)).next_wake,
        Some(t0 + Duration::from_secs(10))
    );
}

#[test]
fn another_join_takes_over_from_a_failed_one() {
    let t0 = Instant::now();
    let mut overlay = joining_office(t0);
    overlay.on_wifi_join_failed_at("Office", t0);
    overlay.on_wifi_status_at(wifi(WifiState::Joining, "Cafe"), t0);
    assert_eq!(
        overlay.view(t0, &english()).wifi_status,
        Some(NetworkStatus::Joining("Cafe".to_owned()))
    );
}

#[test]
fn a_join_bmc_never_takes_up_stops_showing() {
    let t0 = Instant::now();
    let mut overlay = joining_office(t0);
    let later = t0 + Duration::from_secs(10);
    let _ = overlay.tick(later);
    assert_eq!(
        overlay.view(later, &english()).wifi_status,
        Some(NetworkStatus::Connected("Home".to_owned()))
    );
}

/// Touches through real frames: the trash button the row draws asks rather than joins.
#[test]
fn a_tap_on_a_drawn_trash_button_asks_to_forget() {
    let t0 = Instant::now();
    let mut overlay = remembering(&["Home", "Office"], Some("Home"), t0);
    let viewport = OverlayViewport::rectangular(1_280, 480);
    let frame = |overlay: &mut SettingsTrayOverlay| {
        let _ = overlay.render(
            &mut ShapingRecorder::new(1_280.0, 480.0),
            viewport,
            &english(),
            FrameKind::Fresh,
        );
    };
    frame(&mut overlay);
    let (x, y) = overlay
        .render_state
        .tree
        .element_bounds(&ui::settings::forget_key(1))
        .expect("BUG: Office's row lays out its trash button")
        .centre();
    overlay.on_touch(TouchEvent::Down {
        id: 0,
        x: f64::from(x),
        y: f64::from(y),
    });
    overlay.on_touch(TouchEvent::Up { id: 0 });
    frame(&mut overlay);
    assert_eq!(
        (
            overlay.drain_settings_requests(),
            question(&overlay, t0).map(|view| view.question)
        ),
        (
            Vec::new(),
            Some(Question::ForgetWifi {
                ssid: "Office".to_owned(),
                connected: false,
            })
        )
    );
}

#[test]
fn the_connected_network_row_does_not_join() {
    let t0 = Instant::now();
    let mut overlay = remembering(&["Home", "Office"], Some("Home"), t0);
    tap(&mut overlay, &ui::settings::saved_key(0), t0);
    assert_eq!(
        (overlay.drain_settings_requests(), overlay.dismissing),
        (Vec::new(), false)
    );
}

#[test]
fn a_network_the_station_has_no_address_on_still_joins() {
    let t0 = Instant::now();
    let mut overlay = remembering(&["Home", "Office"], Some("Home"), t0);
    overlay.station_ip = None;
    tap(&mut overlay, &ui::settings::saved_key(0), t0);
    assert_eq!(
        overlay.drain_settings_requests(),
        vec![SettingsRequest::JoinWifi("Home".to_owned())]
    );
}

#[test]
fn a_deck_without_wifi_setup_never_joins() {
    let t0 = Instant::now();
    let mut overlay = remembering(&["Home", "Office"], None, t0);
    overlay.on_capabilities(bmc_system_overlay::SettingsCaps {
        wifi_setup: false,
        ..DECK_CAPS
    });
    tap(&mut overlay, &ui::settings::saved_key(1), t0);
    assert!(overlay.drain_settings_requests().is_empty());
}

#[test]
fn no_saved_network_is_joined_while_the_setup_hotspot_runs() {
    let t0 = Instant::now();
    let mut overlay = remembering(&["Home"], Some("Home"), t0);
    overlay.on_wifi_ap(Some("Braiins-Deck-Setup-A1B2C3"));
    tap(&mut overlay, &ui::settings::saved_key(0), t0);
    assert!(overlay.drain_settings_requests().is_empty());
}

#[test]
fn only_a_network_the_deck_is_not_on_joins() {
    let t0 = Instant::now();
    let overlay = remembering(&["Home", "Office"], Some("Home"), t0);
    assert_eq!(overlay.view(t0, &english()).saved_joinable, [false, true]);
}

/// The tray on Settings › Network, bmc waiting `wait` from `t0` before it tries Home again.
fn retrying_for(wait: Duration, t0: Instant) -> SettingsTrayOverlay {
    let mut overlay = on_network(false, t0);
    overlay.on_wifi_status_at(
        WifiStatus {
            state: WifiState::Retrying,
            ssid: "Home".to_owned(),
            retry_in: wait,
        },
        t0,
    );
    overlay.drawn_retry = overlay.retry_seconds(t0);
    overlay.content_dirty = false;
    overlay
}

#[test]
fn the_countdown_wakes_the_tray_when_its_second_changes() {
    let t0 = Instant::now();
    let mut overlay = retrying_for(Duration::from_millis(2_500), t0);
    assert_eq!(
        overlay.tick(t0).next_wake,
        Some(t0 + Duration::from_millis(500))
    );
}

#[test]
fn the_countdown_asks_for_no_repaint_within_a_second() {
    let t0 = Instant::now();
    let mut overlay = retrying_for(Duration::from_millis(2_500), t0);
    assert!(!overlay.tick(t0 + Duration::from_millis(400)).wants_render);
}

#[test]
fn the_countdown_repaints_once_its_second_changes() {
    let t0 = Instant::now();
    let mut overlay = retrying_for(Duration::from_millis(2_500), t0);
    assert!(overlay.tick(t0 + Duration::from_millis(500)).wants_render);
}

#[test]
fn the_countdown_stops_at_zero() {
    let t0 = Instant::now();
    let overlay = retrying_for(Duration::from_secs(3), t0);
    let late = t0 + Duration::from_secs(5);
    assert_eq!(
        (overlay.retry_seconds(late), overlay.next_retry_second(late)),
        (Some(0), None)
    );
}

#[test]
fn the_countdown_reaches_the_page() {
    let t0 = Instant::now();
    let overlay = retrying_for(Duration::from_secs(30), t0);
    assert_eq!(
        overlay
            .view(t0 + Duration::from_millis(10_500), &english())
            .wifi_status,
        Some(NetworkStatus::Retrying {
            ssid: "Home".to_owned(),
            seconds: 20,
            wait: 30,
        })
    );
}

#[test]
fn without_a_wifi_status_the_page_reads_a_connected_snapshot() {
    let t0 = Instant::now();
    let overlay = on_network(true, t0);
    assert_eq!(
        crate::tree::network_status(&overlay.view(t0, &english())),
        NetworkStatus::Connected("Home".to_owned())
    );
}

#[test]
fn without_a_wifi_status_or_an_address_the_page_reads_not_connected() {
    let t0 = Instant::now();
    let overlay = on_network(false, t0);
    assert_eq!(
        crate::tree::network_status(&overlay.view(t0, &english())),
        NetworkStatus::Offline
    );
}

fn reported(overlay: &mut SettingsTrayOverlay, state: WifiState, ssid: &str, t0: Instant) {
    overlay.on_wifi_status_at(
        WifiStatus {
            state,
            ssid: ssid.to_owned(),
            retry_in: Duration::from_secs(20),
        },
        t0,
    );
}

#[test]
fn try_now_asks_bmc_to_retry_at_once() {
    let t0 = Instant::now();
    let mut overlay = on_network(false, t0);
    reported(&mut overlay, WifiState::Retrying, "Home", t0);
    tap(&mut overlay, ui::settings::RETRY_NOW_KEY, t0);
    assert_eq!(
        overlay.drain_settings_requests(),
        vec![SettingsRequest::RetryWifiNow]
    );
}

#[test]
fn a_round_bmc_looks_for_networks_in_reads_as_looking() {
    let t0 = Instant::now();
    let mut overlay = on_network(false, t0);
    reported(&mut overlay, WifiState::Looking, "", t0);
    assert_eq!(
        crate::tree::network_status(&overlay.view(t0, &english())),
        NetworkStatus::Looking
    );
}

#[test]
fn try_now_while_bmc_already_looks_sends_nothing() {
    let t0 = Instant::now();
    let mut overlay = on_network(false, t0);
    reported(&mut overlay, WifiState::Looking, "", t0);
    tap(&mut overlay, ui::settings::RETRY_NOW_KEY, t0);
    assert!(overlay.drain_settings_requests().is_empty());
}

#[test]
fn stop_the_hotspot_asks_bmc_to_leave_it() {
    let t0 = Instant::now();
    let mut overlay = remembering(&["Home"], None, t0);
    reported(&mut overlay, WifiState::Hotspot, "Braiins-Deck-Setup", t0);
    tap(&mut overlay, ui::settings::STOP_HOTSPOT_KEY, t0);
    assert_eq!(
        overlay.drain_settings_requests(),
        vec![SettingsRequest::StopWifiHotspot]
    );
}

#[test]
fn stop_the_hotspot_without_saved_networks_sends_nothing() {
    let t0 = Instant::now();
    let mut overlay = on_network(false, t0);
    reported(&mut overlay, WifiState::Hotspot, "Braiins-Deck-Setup", t0);
    tap(&mut overlay, ui::settings::STOP_HOTSPOT_KEY, t0);
    assert!(overlay.drain_settings_requests().is_empty());
}

#[test]
fn a_join_from_the_hotspot_reads_as_joining() {
    let t0 = Instant::now();
    let mut overlay = remembering(&["Home"], None, t0);
    overlay.on_wifi_ap(Some("Braiins-Deck-Setup-A1B2C3"));
    reported(&mut overlay, WifiState::Joining, "Home", t0);
    assert_eq!(
        crate::tree::network_status(&overlay.view(t0, &english())),
        NetworkStatus::Joining("Home".to_owned())
    );
}

#[test]
fn a_join_from_the_hotspot_offers_no_stop() {
    let t0 = Instant::now();
    let mut overlay = remembering(&["Home"], None, t0);
    overlay.on_wifi_ap(Some("Braiins-Deck-Setup-A1B2C3"));
    reported(&mut overlay, WifiState::Joining, "Home", t0);
    tap(&mut overlay, ui::settings::STOP_HOTSPOT_KEY, t0);
    assert!(overlay.drain_settings_requests().is_empty());
}

const STORE_INSTALLED: StoreStatus = StoreStatus {
    available: true,
    open: false,
};

#[test]
fn tapping_the_store_opens_it_and_closes_the_tray() {
    let t0 = Instant::now();
    let mut overlay = overlay(t0);
    overlay.on_store(STORE_INSTALLED);
    tap(&mut overlay, ui::main_page::STORE_KEY, t0);
    assert_eq!(
        (
            overlay.drain_settings_requests(),
            overlay.slide.is_dismissing()
        ),
        (vec![SettingsRequest::OpenStore], true)
    );
}

#[test]
fn tapping_the_open_store_closes_it() {
    let t0 = Instant::now();
    let mut overlay = overlay(t0);
    overlay.on_store(StoreStatus {
        open: true,
        ..STORE_INSTALLED
    });
    tap(&mut overlay, ui::main_page::STORE_KEY, t0);
    assert_eq!(
        overlay.drain_settings_requests(),
        vec![SettingsRequest::CloseStore]
    );
}

#[test]
fn the_store_tile_shows_only_while_the_store_is_installed() {
    let t0 = Instant::now();
    let mut overlay = overlay(t0);
    let before = overlay.view(t0, &english()).store_open;
    overlay.on_store(STORE_INSTALLED);
    assert_eq!(
        (before, overlay.view(t0, &english()).store_open),
        (None, Some(false))
    );
}

#[test]
fn a_store_that_went_away_is_not_asked_to_open() {
    let t0 = Instant::now();
    let mut overlay = overlay(t0);
    overlay.on_store(STORE_INSTALLED);
    overlay.on_store(StoreStatus::default());
    tap(&mut overlay, ui::main_page::STORE_KEY, t0);
    assert!(overlay.drain_settings_requests().is_empty());
}
