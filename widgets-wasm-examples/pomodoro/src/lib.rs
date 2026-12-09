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

#![allow(
    clippy::cast_lossless,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]

//! Pomodoro timer widget with LED integration.
//!
//! Standard 25/5/15 pomodoro technique with configurable durations,
//! LED feedback per session, and daily session tracking via KV persistence.

use std::str::FromStr;

use bmc_wasm_sdk::figure::{CldrUnit, Figure, Part};
use bmc_wasm_sdk::prelude::*;
use bmc_wasm_sdk::*;

bmc_wasm_sdk::intl_handle!();

// ── Assets ───────────────────────────────────────────────────────────

const CHIME_WORK: Audio = include_audio!("assets/sounds/chime_work.wav");
const CHIME_BREAK: Audio = include_audio!("assets/sounds/chime_break.wav");
const CHIME_DONE: Audio = include_audio!("assets/sounds/chime_done.wav");

const ICON_PLAY: Svg = include_svg!("assets/icons/start.svg");
const ICON_PAUSE: Svg = include_svg!("assets/icons/pause.svg");
const ICON_STOP: Svg = include_svg!("assets/icons/stop.svg");
const ICON_SETTINGS: Svg = include_svg!("assets/icons/settings.svg");

// ── Constants ────────────────────────────────────────────────────────

const SESSIONS_PER_CYCLE: usize = 4;

// ── State ────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Session {
    Working,
    ShortBreak,
    LongBreak,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Clock {
    Running,
    Paused,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Timer {
    Idle,
    Active {
        session: Session,
        elapsed_ms: u32,
        clock: Clock,
    },
}

impl Timer {
    fn is_running(self) -> bool {
        matches!(
            self,
            Self::Active {
                clock: Clock::Running,
                ..
            }
        )
    }
}

struct Pomodoro {
    state: Timer,
    /// Sessions completed in the current 4-session cycle (0–3).
    session_count: usize,
    /// Total pomodoros completed today.
    total_completed: usize,
    durations: Durations,
    /// Whether the settings modal is open.
    settings_open: bool,
    intl: Intl,
}

/// Session lengths in minutes, edited in the settings modal.
#[derive(Clone, Copy)]
struct Durations {
    work: u32,
    short_break: u32,
    long_break: u32,
}

impl Durations {
    fn load() -> Self {
        Self {
            work: load("pomodoro_work_min", 25_u32).clamp(1, 60),
            short_break: load("pomodoro_short_break_min", 5_u32).clamp(1, 30),
            long_break: load("pomodoro_long_break_min", 15_u32).clamp(1, 60),
        }
    }

    fn save(self) {
        save("pomodoro_work_min", self.work);
        save("pomodoro_short_break_min", self.short_break);
        save("pomodoro_long_break_min", self.long_break);
    }

    fn session_ms(self, session: Session) -> u32 {
        let min = match session {
            Session::Working => self.work,
            Session::ShortBreak => self.short_break,
            Session::LongBreak => self.long_break,
        };
        min.saturating_mul(60).saturating_mul(1_000)
    }
}

// ── Persistence ──────────────────────────────────────────────────────

fn load<T: FromStr>(key: &str, default: T) -> T {
    kv::get_string(key)
        .and_then(|s| s.parse().ok())
        .unwrap_or(default)
}

fn save(key: &str, val: impl ufmt::uDisplay) {
    kv::set(key, fmt!("{val}").as_bytes());
}

/// Today as `YYYY-MM-DD` in the system's zone: a key for the saved count,
/// the same whatever language the device writes dates in.
/// `None` for a clock outside the years a local date holds.
fn today_key() -> Option<String> {
    let today = format::local_date_time_or_system(&SystemTime::now(), None)?;
    let mut key = fmt!("{}-", today.year);
    format::push_pad2(&mut key, i64::from(today.month));
    key.push('-');
    format::push_pad2(&mut key, i64::from(today.day));
    Some(key)
}

/// Today's saved count, or zero on a new day.
/// A day that cannot be told keeps the saved count.
fn load_total_completed() -> usize {
    let Some(today) = today_key() else {
        return load("pomodoro_total", 0);
    };
    if kv::get_string("pomodoro_date").as_deref() == Some(today.as_str()) {
        load("pomodoro_total", 0)
    } else {
        kv::set("pomodoro_date", today.as_bytes());
        save("pomodoro_total", 0_usize);
        0
    }
}

// ── LED helpers ──────────────────────────────────────────────────────

fn apply_led(timer: Timer) {
    let Timer::Active {
        session,
        clock: Clock::Running,
        ..
    } = timer
    else {
        led::stop();
        return;
    };
    match session {
        Session::Working => {
            led::set_effect(LedEffect::Breathe, RED_50, 4_000, None);
        }
        Session::ShortBreak => {
            led::set_effect(LedEffect::Solid, GREEN_50, 0, None);
        }
        Session::LongBreak => {
            led::set_effect(LedEffect::Solid, BLUE_50, 0, None);
        }
    }
}

fn led_session_complete() {
    led::set_effect(LedEffect::Chase, GREEN_50, 500, Some(2_000));
}

fn play_chime(audio: &Audio) {
    let id = ensure_audio_registered(audio);
    audio_play(id, Volume::FULL);
}

// ── Widget ───────────────────────────────────────────────────────────

#[widget(intl)]
impl Widget for Pomodoro {
    fn init(me: &Building<Self>) -> Self {
        Self {
            intl: me.intl(),
            state: Timer::Idle,
            session_count: 0,
            durations: Durations::load(),
            total_completed: load_total_completed(),
            settings_open: false,
        }
    }

    /// Re-render in response to touch — the host never renders on touch by
    /// itself, so an interactive widget must ask for the frame here.
    fn on_touch(&mut self) {
        request_frame();
    }

    /// Redraws the copy at once in a newly chosen language.
    fn on_system_update(&mut self) {
        request_frame();
    }

    fn render(&mut self, delta_ms: u32) {
        let size = widget_size();

        self.tick(delta_ms);

        let was_running = self.state.is_running();
        let result = render_ui(size.width, size.height, self.build_timer_ui(size));

        self.handle_interactions(&result);

        if was_running {
            request_frame_after(100); // 10 Hz
        } else {
            request_frame_after(1_000);
        }
    }
}

// ── Timer UI helpers ─────────────────────────────────────────────────

fn timer_label(intl: &Intl, timer: Timer) -> String {
    let Timer::Active { session, .. } = timer else {
        return format_message!(
            intl,
            default_message: "Idle",
            description: "Pomodoro widget, above the time, the timer's state when stopped; at most 220 px at 14 px type",
        );
    };
    match session {
        Session::Working => format_message!(
            intl,
            default_message: "Working",
            description: "Pomodoro widget, above the time left, the timer's state during a focused work session; at most 220 px at 14 px type",
        ),
        Session::ShortBreak => format_message!(
            intl,
            default_message: "Short Break",
            description: "Pomodoro widget, above the time left, the timer's state during the short break between work sessions; at most 220 px at 14 px type",
        ),
        Session::LongBreak => format_message!(
            intl,
            default_message: "Long Break",
            description: "Pomodoro widget, above the time left, the timer's state during the long break after four work sessions; at most 220 px at 14 px type",
        ),
    }
}

/// The widget's title, the same in every layout.
fn title(intl: &Intl) -> String {
    format_message!(
        intl,
        default_message: "Pomodoro",
        description: "Pomodoro widget, its title; the name of the time-management technique of timed work sessions",
    )
}

fn timer_color(timer: Timer) -> Color {
    match timer {
        Timer::Idle => GRAY_50,
        Timer::Active { session, .. } => match session {
            Session::Working => RED_50,
            Session::ShortBreak => GREEN_50,
            Session::LongBreak => BLUE_50,
        },
    }
}

/// A duration setting as the device language
/// writes minutes: `25 min`, `25分钟`.
fn minutes(count: u32) -> Option<String> {
    Figure::new(f64::from(count), Part::cldr(CldrUnit::DurationMinute), 0).format_text()
}

fn pad2_colon(mins: u32, secs: u32) -> String {
    let mut s = String::new();
    format::push_pad2(&mut s, i64::from(mins));
    s.push(':');
    format::push_pad2(&mut s, i64::from(secs));
    s
}

fn start_pause_button(running: bool) -> Node {
    if running {
        let icon_id = ensure_registered(&ICON_PAUSE);
        button!("start_pause", "", style: Secondary, size: Large, icon: icon_id)
    } else {
        let icon_id = ensure_registered(&ICON_PLAY);
        button!("start_pause", "", style: Primary, size: Large, icon: icon_id)
    }
}

fn stop_button() -> Node {
    let icon_id = ensure_registered(&ICON_STOP);
    button!("stop", "", style: Danger, size: Large, icon: icon_id)
}

fn settings_button() -> Node {
    let icon_id = ensure_registered(&ICON_SETTINGS);
    button!("settings", "", style: Ghost, size: Small, icon: icon_id)
}

/// Header row with optional title on the left and settings gear on the right.
fn header_row(title: Option<(&str, u32)>) -> Node {
    let mut children = Vec::new();
    if let Some((label, size)) = title {
        children.push(text(
            label.to_owned(),
            style!(size: size, weight: FontWeight::BOLD, color: GRAY_50),
        ));
    }
    children.push(spacer(1.0));
    children.push(settings_button());
    row(props!(), children)
}

/// Value bar color: bright neutral at 100% → red at 0%.
fn progress_color(frac: f32) -> Color {
    // Full = GRAY_30 (bright silver), depleted = RED_50 (urgent)
    let t = 1.0 - frac; // 0.0 at full, 1.0 at empty
    GRAY_30.mix(RED_50, t)
}

impl Pomodoro {
    /// Progress fraction (1.0 = full, 0.0 = expired).
    fn progress_fraction(&self) -> f32 {
        let Timer::Active {
            session,
            elapsed_ms,
            ..
        } = self.state
        else {
            return 1.0;
        };
        let duration = self.durations.session_ms(session);
        let remaining = duration.saturating_sub(elapsed_ms);
        remaining as f32 / duration as f32
    }

    fn start(&mut self, session: Session) {
        self.state = Timer::Active {
            session,
            elapsed_ms: 0,
            clock: Clock::Running,
        };
        apply_led(self.state);
    }

    fn stop(&mut self) {
        self.state = Timer::Idle;
        apply_led(self.state);
    }

    fn start_or_pause(&mut self) {
        match self.state {
            Timer::Idle => {
                self.start(Session::Working);
                play_chime(&CHIME_WORK);
            }
            Timer::Active {
                session,
                elapsed_ms,
                clock,
            } => {
                let clock = match clock {
                    Clock::Running => Clock::Paused,
                    Clock::Paused => Clock::Running,
                };
                self.state = Timer::Active {
                    session,
                    elapsed_ms,
                    clock,
                };
                apply_led(self.state);
            }
        }
    }

    fn persist_total(&self) {
        save("pomodoro_total", self.total_completed);
        if let Some(today) = today_key() {
            kv::set("pomodoro_date", today.as_bytes());
        }
    }

    // ── Session transitions ──────────────────────────────────────────

    /// Runs a running session on by `delta_ms`,
    /// into the next one once it is over.
    fn tick(&mut self, delta_ms: u32) {
        if let Timer::Active {
            session,
            elapsed_ms,
            clock: Clock::Running,
        } = self.state
        {
            let elapsed = elapsed_ms + delta_ms;

            if elapsed >= self.durations.session_ms(session) {
                match session {
                    Session::Working => self.transition_from_working(),
                    Session::ShortBreak => self.transition_from_short_break(),
                    Session::LongBreak => self.transition_from_long_break(),
                }
            } else {
                self.state = Timer::Active {
                    session,
                    elapsed_ms: elapsed,
                    clock: Clock::Running,
                };
            }
        }
    }

    fn transition_from_working(&mut self) {
        self.session_count += 1;
        self.total_completed += 1;
        self.persist_total();

        if self.session_count >= SESSIONS_PER_CYCLE {
            self.session_count = 0;

            led_session_complete();
            play_chime(&CHIME_DONE);
            self.start(Session::LongBreak);
        } else {
            play_chime(&CHIME_BREAK);
            self.start(Session::ShortBreak);
        }
    }

    fn transition_from_short_break(&mut self) {
        play_chime(&CHIME_WORK);
        self.start(Session::Working);
    }

    fn transition_from_long_break(&mut self) {
        self.stop();
    }

    // ── Interactions ─────────────────────────────────────────────────

    fn handle_interactions(&mut self, result: &TreeRenderResult) {
        self.handle_settings_interactions(result);

        if result.clicks.contains_key("start_pause") {
            self.start_or_pause();
        }

        if result.clicks.contains_key("stop") {
            self.stop();
            self.session_count = 0;
        }

        if result.clicks.contains_key("settings") {
            self.settings_open = true;
        }
    }

    fn handle_settings_interactions(&mut self, result: &TreeRenderResult) {
        let mut changed = false;

        let work_p = NumberInputProps {
            min: 1,
            max: 60,
            step: 1,
            ..Default::default()
        };
        let short_p = NumberInputProps {
            min: 1,
            max: 30,
            step: 1,
            ..Default::default()
        };
        let long_p = NumberInputProps {
            min: 1,
            max: 60,
            step: 1,
            ..Default::default()
        };

        if let Some(v) =
            number_input_handle("work", self.durations.work.cast_signed(), &work_p, result)
        {
            self.durations.work = v as u32;
            changed = true;
        }
        if let Some(v) = number_input_handle(
            "short",
            self.durations.short_break.cast_signed(),
            &short_p,
            result,
        ) {
            self.durations.short_break = v as u32;
            changed = true;
        }
        if let Some(v) = number_input_handle(
            "long",
            self.durations.long_break.cast_signed(),
            &long_p,
            result,
        ) {
            self.durations.long_break = v as u32;
            changed = true;
        }

        if changed {
            self.durations.save();
        }

        if result.clicks.contains_key("settings::close")
            || result.clicks.contains_key("settings::primary")
        {
            self.settings_open = false;
        }
    }

    // ── Timer UI ─────────────────────────────────────────────────────

    fn build_timer_ui(&self, size: WidgetSize) -> Node {
        match size.variant {
            SizeVariant::Small => self.build_small(size),
            SizeVariant::Medium => self.build_medium(size),
            SizeVariant::Full | SizeVariant::Large => self.build_large(size),
        }
    }

    fn remaining_text(&self) -> String {
        let Timer::Active {
            session,
            elapsed_ms,
            ..
        } = self.state
        else {
            return pad2_colon(self.durations.work, 0);
        };
        let remaining_ms = self
            .durations
            .session_ms(session)
            .saturating_sub(elapsed_ms);
        let total_secs = remaining_ms / 1_000;
        let mins = total_secs / 60;
        let secs = total_secs % 60;
        pad2_colon(mins, secs)
    }

    /// 4 session dots with label — tracks progress through a 4-session pomodoro cycle.
    fn session_dots(&self, dot_size: f32, label_size: u32) -> Node {
        let dots: Vec<Node> = (0..SESSIONS_PER_CYCLE)
            .map(|i| {
                let completed = i < self.session_count;
                let r = dot_size / 2.0;
                let color = if completed { GREEN_50 } else { GRAY_70 };
                let cell = dot_size + 4.0;
                let cx = cell / 2.0;
                let cy = cell / 2.0;
                canvas(
                    props!(width: cell, height: cell),
                    [Draw::circle(cx, cy, r, color)],
                )
            })
            .collect();
        row(
            props!(gap: 8.0),
            [
                text(
                    fmt!("{}/{}", self.session_count, SESSIONS_PER_CYCLE),
                    style!(size: label_size, color: GRAY_50),
                ),
                row(props!(gap: 6.0), dots),
            ],
        )
    }

    fn completed_text(&self) -> Node {
        let label = format_message!(
            self.intl,
            default_message: "{total, plural, one {{total} pomodoro today} other {{total} pomodoros today}}",
            description: "Pomodoro widget, how many work sessions were completed today; total is their count, e.g. 3",
            values: { total: self.total_completed },
        );
        row(
            props!(inset_bottom: 8.0, inset_left: 8.0),
            [text(label, style!(size: 14, color: GRAY_50))],
        )
    }

    /// Progress bar showing remaining time.
    ///
    /// Two layers: dark base track (GRAY_90) + centered value bar that shrinks
    /// from both sides as time depletes. Color transitions from bright neutral
    /// (GRAY_30) toward red as time runs out.
    fn time_progress(&self, track_h: f32) -> Node {
        let frac = self.progress_fraction();
        let value_color = progress_color(frac);

        let fill = (frac * 1_000.0) as u32;
        let gap = 1_000 - fill;
        let gap_left = gap / 2;
        let gap_right = gap - gap_left;

        let mut value_children: Vec<Node> = Vec::with_capacity(3);
        if gap_left > 0 {
            value_children.push(row(props!(flex: gap_left as f32, height: track_h), []));
        }
        if fill > 0 {
            value_children.push(row(
                props!(flex: fill as f32, background: value_color, height: track_h),
                [],
            ));
        }
        if gap_right > 0 {
            value_children.push(row(props!(flex: gap_right as f32, height: track_h), []));
        }

        col(
            props!(
                background: GRAY_90,
                height: track_h,
                inset_bottom: 0.0,
                inset_left: 0.0,
                inset_right: 0.0
            ),
            [row(
                props!(
                    inset_top: 0.0,
                    inset_bottom: 0.0,
                    inset_left: 0.0,
                    inset_right: 0.0
                ),
                value_children,
            )],
        )
    }

    fn settings_modal(&self, size: WidgetSize) -> Node {
        let Durations {
            work,
            short_break: short,
            long_break: long,
        } = self.durations;

        let is_half = matches!(size.variant, SizeVariant::Small | SizeVariant::Medium);
        let margin: u16 = if is_half { 12 } else { 48 };
        // 3 number inputs (~53px each) + 2 gaps (8px) + helper/error text (~32px)
        let content_h = 250.0;

        let intl = &self.intl;
        let heading = format_message!(
            intl,
            default_message: "Settings",
            description: "Pomodoro widget, title of the dialog setting how long work sessions and breaks last",
        );
        let work_label = format_message!(
            intl,
            default_message: "Work",
            description: "Pomodoro widget, settings dialog, label of how long a work session lasts",
        );
        let short_label = format_message!(
            intl,
            default_message: "Short break",
            description: "Pomodoro widget, settings dialog, label of how long the break between work sessions lasts",
        );
        let long_label = format_message!(
            intl,
            default_message: "Long break",
            description: "Pomodoro widget, settings dialog, label of how long the break after four work sessions lasts",
        );
        let save = format_message!(
            intl,
            default_message: "Save",
            description: "Pomodoro widget, settings dialog, button keeping the durations as set",
        );

        modal(
            "settings",
            self.settings_open,
            heading,
            vec![
                number_input!("work", work.cast_signed(), label: Some(work_label), written: minutes(work), min: 1, max: 60),
                number_input!("short", short.cast_signed(), label: Some(short_label), written: minutes(short), min: 1, max: 30),
                number_input!("long", long.cast_signed(), label: Some(long_label), written: minutes(long), min: 1, max: 60),
            ],
            Some(ModalProps {
                height: content_h,
                margin,
                max_width: SizeVariant::Medium.width() as u16,
                footer: Some(ModalFooter {
                    primary: ModalAction { label: save },
                    secondary: None,
                    danger: false,
                }),
                ..ModalProps::default()
            }),
        )
    }

    // ── Small layout (317×238) ───────────────────────────────────────

    fn build_small(&self, size: WidgetSize) -> Node {
        col(
            props!(background: GRAY_100, padding: 8.0, gap: 4.0),
            [
                header_row(Some((&title(&self.intl), 14))),
                spacer(2.0),
                row(
                    props!(gap: 8.0),
                    [
                        col(
                            props!(flex: 1.0, gap: 4.0),
                            [
                                center(
                                    props!(),
                                    [text(
                                        timer_label(&self.intl, self.state),
                                        style!(size: 14, weight: FontWeight::BOLD, color: timer_color(self.state)),
                                    )],
                                ),
                                center(
                                    props!(),
                                    [text(
                                        self.remaining_text(),
                                        style!(size: 48, weight: FontWeight::BOLD, color: WHITE),
                                    )],
                                ),
                                center(props!(), [self.session_dots(10.0, 12)]),
                            ],
                        ),
                        col(
                            props!(gap: 4.0),
                            [
                                spacer(1.0),
                                start_pause_button(self.state.is_running()),
                                stop_button(),
                                spacer(1.0),
                            ],
                        ),
                    ],
                ),
                spacer(6.0),
                self.completed_text(),
                self.time_progress(3.0),
                self.settings_modal(size),
            ],
        )
    }

    // ── Medium layout (638×238) ──────────────────────────────────────

    fn build_medium(&self, size: WidgetSize) -> Node {
        col(
            props!(background: GRAY_100, padding: 12.0, gap: 4.0),
            [
                header_row(Some((&title(&self.intl), 18))),
                row(
                    props!(gap: 12.0),
                    [
                        col(
                            props!(flex: 1.0, gap: 4.0),
                            [
                                center(
                                    props!(),
                                    [text(
                                        timer_label(&self.intl, self.state),
                                        style!(size: 16, weight: FontWeight::BOLD, color: timer_color(self.state)),
                                    )],
                                ),
                                center(
                                    props!(),
                                    [text(
                                        self.remaining_text(),
                                        style!(size: 64, weight: FontWeight::BOLD, color: WHITE),
                                    )],
                                ),
                                center(props!(), [self.session_dots(14.0, 14)]),
                            ],
                        ),
                        col(
                            props!(gap: 8.0),
                            [
                                spacer(1.0),
                                start_pause_button(self.state.is_running()),
                                stop_button(),
                                spacer(1.0),
                            ],
                        ),
                    ],
                ),
                self.completed_text(),
                self.time_progress(3.0),
                self.settings_modal(size),
            ],
        )
    }

    // ── Large/Full layout ────────────────────────────────────────────

    fn build_large(&self, size: WidgetSize) -> Node {
        let is_full = size.variant == SizeVariant::Full;
        let pad = if is_full { 20.0 } else { 16.0 };
        let timer_size: u32 = if is_full { 120 } else { 96 };
        let title_size: u32 = if is_full { 24 } else { 20 };
        let dot_size = if is_full { 20.0 } else { 16.0 };
        let track_h = if is_full { 4.0 } else { 3.0 };

        col(
            props!(background: GRAY_100, padding: pad, gap: 8.0),
            [
                header_row(Some((&title(&self.intl), title_size))),
                spacer(1.0),
                center(
                    props!(),
                    [text(
                        timer_label(&self.intl, self.state),
                        style!(size: 20, weight: FontWeight::BOLD, color: timer_color(self.state)),
                    )],
                ),
                row(
                    props!(gap: 16.0),
                    [
                        spacer(1.0),
                        col(
                            props!(gap: 4.0),
                            [
                                center(
                                    props!(),
                                    [text(
                                        self.remaining_text(),
                                        style!(size: timer_size, weight: FontWeight::BOLD, color: WHITE, line_height: 1.0),
                                    )],
                                ),
                                center(props!(), [self.session_dots(dot_size, 16)]),
                            ],
                        ),
                        col(
                            props!(gap: 8.0),
                            [
                                spacer(1.0),
                                start_pause_button(self.state.is_running()),
                                stop_button(),
                                spacer(1.0),
                            ],
                        ),
                        spacer(1.0),
                    ],
                ),
                spacer(2.0),
                self.time_progress(track_h),
                self.completed_text(),
                self.settings_modal(size),
            ],
        )
    }
}

#[cfg(test)]
mod tests {
    use bmc_wasm_sdk::wasm_test;

    use super::*;

    #[wasm_test]
    fn today_is_keyed_as_year_month_and_day() {
        let today =
            today_key().expect("BUG: the test host's clock is within the years a local date holds");
        let digits = |range: std::ops::Range<usize>| {
            today
                .get(range)
                .is_some_and(|part| part.bytes().all(|byte| byte.is_ascii_digit()))
        };
        assert!(
            today.len() == 10
                && digits(0..4)
                && today.get(4..5) == Some("-")
                && digits(5..7)
                && today.get(7..8) == Some("-")
                && digits(8..10),
            "{today} is no YYYY-MM-DD"
        );
    }

    fn pomodoro() -> Pomodoro {
        Pomodoro {
            state: Timer::Idle,
            session_count: 0,
            total_completed: 0,
            durations: Durations {
                work: 25,
                short_break: 5,
                long_break: 15,
            },
            settings_open: false,
            intl: intl(),
        }
    }

    fn running(session: Session, elapsed_ms: u32) -> Timer {
        Timer::Active {
            session,
            elapsed_ms,
            clock: Clock::Running,
        }
    }

    /// The paragraphs in the tree's columns, rows,
    /// centres and modal body, in order.
    fn texts(node: &Node) -> Vec<String> {
        let mut out = Vec::new();
        collect_texts(node, &mut out);
        out
    }

    fn collect_texts(node: &Node, out: &mut Vec<String>) {
        match node {
            Node::Column(_, children)
            | Node::Row(_, children)
            | Node::Center(_, children)
            | Node::Modal { body: children, .. } => {
                for child in children {
                    collect_texts(child, out);
                }
            }
            Node::Paragraph { spans, .. } => {
                out.push(
                    spans
                        .iter()
                        .map(|span| span.text().unwrap_or_default())
                        .collect(),
                );
            }
            _ => {}
        }
    }

    #[wasm_test]
    fn the_settings_show_each_duration_in_minutes_under_its_label() {
        let shown = texts(&pomodoro().settings_modal(WidgetSize::from_dimensions(1_280, 480)));
        for (label, count) in [("Work", 25), ("Short break", 5), ("Long break", 15)] {
            let nbsp = typography::NBSP;
            let minutes = fmt!("{count}{nbsp}min");
            assert!(
                shown
                    .windows(2)
                    .any(|pair| pair[0] == label && pair[1] == minutes),
                "{label} is not followed by {minutes} in {shown:?}"
            );
        }
    }

    #[wasm_test]
    fn a_work_session_short_of_the_cycle_earns_a_short_break() {
        let mut timer = pomodoro();
        timer.transition_from_working();
        assert_eq!(timer.state, running(Session::ShortBreak, 0));
        assert_eq!(timer.session_count, 1);
    }

    #[wasm_test]
    fn the_last_work_session_of_a_cycle_earns_the_long_break() {
        let mut timer = pomodoro();
        timer.session_count = SESSIONS_PER_CYCLE - 1;
        timer.transition_from_working();
        assert_eq!(timer.state, running(Session::LongBreak, 0));
        assert_eq!(
            timer.session_count, 0,
            "the session dots start the next cycle empty"
        );
    }

    #[wasm_test]
    fn only_work_sessions_count_towards_the_daily_total() {
        let mut timer = pomodoro();
        timer.transition_from_working();
        timer.transition_from_short_break();
        assert_eq!(timer.total_completed, 1);
    }

    #[wasm_test]
    fn the_daily_total_is_stored_as_decimal_text() {
        let mut timer = pomodoro();
        timer.total_completed = 11;
        timer.transition_from_working();
        assert_eq!(
            kv::get_string("pomodoro_total").as_deref(),
            Some("12"),
            "a newer widget version must read the total an older one saved"
        );
    }

    #[wasm_test]
    fn a_total_saved_today_is_read_back() {
        let today =
            today_key().expect("BUG: the test host's clock is within the years a local date holds");
        kv::set("pomodoro_date", today.as_bytes());
        kv::set("pomodoro_total", b"12");
        assert_eq!(
            load_total_completed(),
            12,
            "a newer widget version must read the total an older one saved"
        );
    }

    #[wasm_test]
    fn a_total_saved_on_an_earlier_day_reads_as_zero() {
        kv::set("pomodoro_date", b"2000-01-01");
        kv::set("pomodoro_total", b"12");
        assert_eq!(load_total_completed(), 0);
    }

    #[wasm_test]
    fn the_day_reset_clears_the_stored_total() {
        kv::set("pomodoro_date", b"2000-01-01");
        kv::set("pomodoro_total", b"12");
        let _ = load_total_completed();
        assert_eq!(
            kv::get_string("pomodoro_total").as_deref(),
            Some("0"),
            "yesterday's total would return under today's date on the next start"
        );
    }

    #[wasm_test]
    fn every_session_runs_from_its_start_as_it_is_entered() {
        let mut timer = pomodoro();
        for session in [Session::Working, Session::ShortBreak, Session::LongBreak] {
            timer.state = Timer::Active {
                session: Session::Working,
                elapsed_ms: 60_000,
                clock: Clock::Paused,
            };
            timer.start(session);
            assert_eq!(
                timer.state,
                running(session, 0),
                "{session:?} would sit paused or part-run at its start"
            );
        }
    }

    #[wasm_test]
    fn start_begins_a_work_session_and_then_pauses_and_resumes_it_where_it_was() {
        let mut timer = pomodoro();
        timer.start_or_pause();
        assert_eq!(timer.state, running(Session::Working, 0));
        timer.state = running(Session::Working, 60_000);
        timer.start_or_pause();
        assert_eq!(
            timer.state,
            Timer::Active {
                session: Session::Working,
                elapsed_ms: 60_000,
                clock: Clock::Paused,
            }
        );
        timer.start_or_pause();
        assert_eq!(timer.state, running(Session::Working, 60_000));
    }

    #[wasm_test]
    fn the_long_break_ends_in_idle() {
        let mut timer = pomodoro();
        timer.start(Session::LongBreak);
        timer.transition_from_long_break();
        assert_eq!(timer.state, Timer::Idle);
    }

    #[wasm_test]
    fn a_tick_short_of_a_sessions_end_runs_it_on() {
        let mut timer = pomodoro();
        timer.state = running(Session::Working, 1_499_000);
        timer.tick(999);
        assert_eq!(timer.state, running(Session::Working, 1_499_999));
    }

    #[wasm_test]
    fn a_tick_reaching_a_work_sessions_end_starts_the_short_break() {
        let mut timer = pomodoro();
        timer.state = running(Session::Working, 1_499_000);
        timer.tick(1_000);
        assert_eq!(timer.state, running(Session::ShortBreak, 0));
    }

    #[wasm_test]
    fn a_tick_ending_the_fourth_work_session_starts_the_long_break() {
        let mut timer = pomodoro();
        timer.session_count = SESSIONS_PER_CYCLE - 1;
        timer.state = running(Session::Working, 1_499_000);
        timer.tick(2_000);
        assert_eq!(timer.state, running(Session::LongBreak, 0));
    }

    #[wasm_test]
    fn a_tick_ending_the_short_break_starts_work_again() {
        let mut timer = pomodoro();
        timer.state = running(Session::ShortBreak, 299_000);
        timer.tick(1_000);
        assert_eq!(timer.state, running(Session::Working, 0));
    }

    #[wasm_test]
    fn a_tick_ending_the_long_break_stops_the_timer() {
        let mut timer = pomodoro();
        timer.state = running(Session::LongBreak, 899_000);
        timer.tick(1_000);
        assert_eq!(timer.state, Timer::Idle);
    }

    #[wasm_test]
    fn a_tick_leaves_a_paused_session_where_it_was() {
        let mut timer = pomodoro();
        let paused = Timer::Active {
            session: Session::Working,
            elapsed_ms: 1_499_000,
            clock: Clock::Paused,
        };
        timer.state = paused;
        timer.tick(10_000);
        assert_eq!(timer.state, paused);
    }

    #[wasm_test]
    fn idle_shows_a_full_work_session_ahead() {
        let timer = pomodoro();
        assert_eq!(timer.remaining_text(), "25:00");
        assert!((timer.progress_fraction() - 1.0).abs() < f32::EPSILON);
    }

    #[wasm_test]
    fn the_progress_bar_shrinks_as_a_session_runs_down() {
        let mut timer = pomodoro();
        timer.state = running(Session::ShortBreak, 150_000);
        assert_eq!(timer.remaining_text(), "02:30");
        assert!((timer.progress_fraction() - 0.5).abs() < f32::EPSILON);
    }
}
