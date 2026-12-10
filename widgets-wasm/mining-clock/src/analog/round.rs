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

//! Round analog dial — single canvas at the widget viewport size, with
//! all hands rotating around the canvas centre via `Draw::rotated`.
//!
//! The SDK rotation primitive pivots on canvas-centre only (no per-image
//! pivot), so each hand image is positioned such that its SVG-coordinate
//! pivot lands at the canvas centre — see `place_hand_at_pivot`.

use bmc_wasm_sdk::figure::{Affixed, Figure};
use bmc_wasm_sdk::prelude::*;
use bmc_wasm_sdk::types::{ElectricPower, Hashrate};
use bmc_wasm_sdk::*;

use crate::ClockHandTransition;
use crate::manifest_params::Params;
use crate::miner::MinerData;
use crate::shared::{
    ClockPalette, TzLabel, f32_from_u32, font_weight, local_or_system, push_utc_offset,
    resolve_tz_for_label,
};
use clocks::alarm::{AlarmAnchor, alarm_cell, alarm_row};
use mining::gauge;
use mining::style::{INACTIVE_TICK, ring_fill};

use super::{hour_angle, local_clock_components, minute_angle, second_angle};

// ── Asset ──────────────────────────────────────────────────────────────

const DIAL_ROUND: Svg = include_svg!("assets/analog/dial-round.svg");

// ── Dial sizing ─────────────────────────────────────────────────────────
//
// The dial fills a fraction of the viewport's shorter side, so it always
// fits — on a square round display as well as a landscape rectangular one —
// and downscales instead of overflowing. The single `DIAL_ROUND` asset has a
// 390-native viewBox; everything authored inside the dial (timezone label,
// date window, alarm row) is in those native coordinates and multiplied by
// `scale = dial / NATIVE_DIAL` to track the rendered dial.

const NATIVE_DIAL: f32 = 390.0;

// 364 / 480 — keeps about 10 px between the dial rim and the inner mining ring.
const DIAL_FRACTION: f32 = 0.758_333_3;

const HASHRATE_RADIUS: f32 = 216.0;
const POWER_RADIUS: f32 = 196.0;
const RING_WIDTH: f32 = 8.0;
const HASHRATE_LABEL_SIZE: u32 = 18;
const POWER_LABEL_SIZE: u32 = 16;
// Smallest visible outer-ring arc, so a zero or near-zero hashrate still shows a
// stub rather than nothing at all.
const OUTER_MIN_SWEEP: f32 = 4.0_f32.to_radians();
// Gap between a gauge's leading edge and its curved-text label, so each label
// reads as attached to the segment or arc it follows. The flat inner segments
// sit tighter to their label than the continuous outer ring.
const HASHRATE_LABEL_OFFSET: f32 = 4.0_f32.to_radians();
const POWER_LABEL_OFFSET: f32 = 1.0_f32.to_radians();
// Duration of the gauge sweep transition; the host animates each ring's
// end angle toward its target whenever the lit fraction changes.
const GAUGE_TRANSITION_MS: u32 = 500;
const LABEL_GRAY: Color = Color::from_rgb(0xA7, 0xA7, 0xA7);

// ── Per-size template parameters ───────────────────────────────────────

#[derive(Clone, Copy)]
pub(crate) struct AnalogRoundSizeParams {
    /// Show the date window (lower-half of the dial). Full / Large only.
    show_date_window: bool,
    /// Show the alarm row (left of dial centre).
    /// Full only when `next_alarm = Some(_)`.
    show_alarm: bool,
    /// Timezone label baseline as a fraction of the dial side, from its top.
    timezone_y_frac: f32,
    /// Timezone label font size.
    timezone_font_size: u32,
}

const ANALOG_ROUND_FULL: AnalogRoundSizeParams = AnalogRoundSizeParams {
    show_date_window: true,
    show_alarm: true,
    timezone_y_frac: 0.2667,
    timezone_font_size: 24,
};

const ANALOG_ROUND_LARGE: AnalogRoundSizeParams = AnalogRoundSizeParams {
    show_date_window: true,
    show_alarm: false,
    timezone_y_frac: 0.2872,
    timezone_font_size: 24,
};

const ANALOG_ROUND_MEDIUM: AnalogRoundSizeParams = AnalogRoundSizeParams {
    show_date_window: false,
    show_alarm: false,
    timezone_y_frac: 0.2718,
    timezone_font_size: 16,
};

const ANALOG_ROUND_SMALL: AnalogRoundSizeParams = AnalogRoundSizeParams {
    show_date_window: false,
    show_alarm: false,
    timezone_y_frac: 0.2718,
    timezone_font_size: 16,
};

fn pick_size(variant: SizeVariant) -> &'static AnalogRoundSizeParams {
    match variant {
        SizeVariant::Full => &ANALOG_ROUND_FULL,
        SizeVariant::Large => &ANALOG_ROUND_LARGE,
        SizeVariant::Medium => &ANALOG_ROUND_MEDIUM,
        SizeVariant::Small => &ANALOG_ROUND_SMALL,
    }
}

// ── Render ─────────────────────────────────────────────────────────────

#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "render entry threads the clock context, miner snapshot, and overlay in one pass"
)]
pub(crate) fn render(
    intl: &Intl,
    now: SystemTime,
    params: &Params,
    variant: SizeVariant,
    w: u32,
    h: u32,
    tz: Option<&Tz>,
    palette: &ClockPalette,
    hand_transition: ClockHandTransition,
    miner: &MinerData,
    seed_gauges: bool,
    overlay: Option<mining::overlay::OverlayKind>,
) -> Node {
    let size = pick_size(variant);
    let viewport_w = f32_from_u32(w);
    let viewport_h = f32_from_u32(h);
    // Dial side as a fraction of the shorter viewport axis, so it always fits
    // and downscales rather than overflowing. `scale` maps the dial's native
    // 390 coordinates (hands, internal offsets) into rendered pixels.
    let dial = viewport_w.min(viewport_h) * DIAL_FRACTION;
    let scale = dial / NATIVE_DIAL;
    // Single canvas at the widget viewport size — the SDK's `Draw::rotated`
    // pivots around canvas centre, so making the canvas match the widget
    // and centering the dial at the canvas centre lets every hand rotate
    // around the dial midpoint without nested layout.
    let centre_x = viewport_w / 2.0;
    let centre_y = viewport_h / 2.0;
    let dial_top_y = centre_y - dial / 2.0;
    let label = resolve_tz_for_label(tz, now.unix_secs);
    let offset_secs = match &label {
        TzLabel::Resolved { offset_secs, .. } => *offset_secs,
        TzLabel::Unknown {
            system_offset_secs, ..
        } => *system_offset_secs,
    };
    let (hour12, minute, second) = local_clock_components(&now, offset_secs);

    let mut draws: Vec<Draw> = Vec::with_capacity(20);
    push_gauges_and_labels(intl, &mut draws, centre_x, centre_y, miner, seed_gauges);

    // Dial — single 390-native SVG, rendered at the viewport-derived `dial`
    // side and centred. Per-path `.fill()` overrides recolour the named paths
    // to the active palette; the SVG's stored colours act only as fallback.
    let dial_x = centre_x - dial / 2.0;
    let dial_y = centre_y - dial / 2.0;
    draws.push(
        Draw::svg(dial_x, dial_y, dial, dial, &DIAL_ROUND, TRANSPARENT)
            .with_anti_alias()
            .fill("ticks-small", palette.tick_small)
            .fill("ticks-large", palette.tick_large)
            .fill("rim-outer", palette.dial_rim),
    );

    // Timezone label inside the dial: two stacked lines, city on top,
    // signed `±HH:MM` offset below. The IANA region prefix is dropped
    // so the city fits the dial inner-rect on Small/Medium; the offset
    // line disambiguates same-named cities across regions.
    if params.show_timezone {
        let (city, offset_str, tz_color) = match &label {
            TzLabel::Resolved { city, offset_secs } => {
                let mut s = String::new();
                push_utc_offset(&mut s, *offset_secs);
                (city.clone(), s, palette.text)
            }
            TzLabel::Unknown { city, .. } => {
                let unknown = format_message!(
                    intl,
                    default_message: "unknown",
                    description: "Mining Clock widget, small red text inside the dial, under the name of a timezone the clock does not know, in place of its UTC offset",
                );
                (city.clone(), unknown, RED_50)
            }
        };
        let city_size = size.timezone_font_size;
        let offset_size = city_size.saturating_mul(85) / 100;
        let line_h =
            f32::from(u16::try_from(city_size).expect("BUG: timezone font size fits in u16"))
                * 1.05;
        let group_centre_y = dial_top_y + dial * size.timezone_y_frac;
        let weight = font_weight(params.numbers_font_style);
        draws.push(Draw::text(
            centre_x,
            group_centre_y - line_h / 2.0,
            city,
            style!(
                size: city_size,
                weight: weight,
                color: tz_color,
                align: TextAlign::Center,
                valign: VerticalAlign::Center,
            ),
        ));
        draws.push(Draw::text(
            centre_x,
            group_centre_y + line_h / 2.0,
            offset_str,
            style!(
                size: offset_size,
                weight: weight,
                color: tz_color,
                align: TextAlign::Center,
                valign: VerticalAlign::Center,
            ),
        ));
    }

    // Date window (Full / Large only, when `show_date` is set).
    // 60×60 hollow circle with the day-of-month text inside;
    // the border ring is a 32-point Catmull-Rom closed path stroked at 1px.
    //
    // Drawn before the hands so the hour/minute/second hands sweep
    // over it; the design has the date window living *under* the hands.
    let numbers_weight = font_weight(params.numbers_font_style);
    if size.show_date_window && params.show_date {
        date_window(
            centre_x,
            dial_top_y,
            scale,
            &now,
            offset_secs,
            palette,
            numbers_weight,
            &mut draws,
        );
    }

    // Alarm row (Full only when an alarm is scheduled).
    // Right-anchored next to the dial's left edge so the group
    // reads as a satellite of the dial without overlapping it.
    let alarm = size
        .show_alarm
        .then(|| {
            let dial_left_x = centre_x - dial / 2.0;
            let margin_to_dial = 32.0 * scale;
            let bell = 24.0 * scale;
            alarm_row(bell, numbers_weight, palette.alarm_bell).map(|row| {
                alarm_cell(
                    AlarmAnchor::RightX(dial_left_x - margin_to_dial),
                    centre_y,
                    viewport_w,
                    bell,
                    row,
                )
            })
        })
        .flatten();

    let h_ang = hour_angle(hour12, minute);
    let m_ang = minute_angle(minute);
    let s_ang = params.show_seconds.then(|| second_angle(second));
    super::push_hands_and_centre(
        centre_x,
        centre_y,
        scale,
        h_ang,
        m_ang,
        s_ang,
        palette,
        hand_transition,
        true,
        &mut draws,
    );

    let dial = canvas(props!(width: viewport_w, height: viewport_h), draws);
    // The alarm cell lays itself over the dial by its insets.
    let face = match alarm {
        Some(alarm) => col(props!(width: viewport_w, height: viewport_h), [dial, alarm]),
        None => dial,
    };
    apply_overlay(intl, face, viewport_w, viewport_h, overlay)
}

// The overlay banner needs a Column root to attach to,
// so wrap the face only when a banner is shown. The clock is always round.
fn apply_overlay(
    intl: &Intl,
    face: Node,
    viewport_w: f32,
    viewport_h: f32,
    overlay: Option<mining::overlay::OverlayKind>,
) -> Node {
    match overlay {
        Some(kind) => mining::overlay::apply_overlay(
            intl,
            col(props!(width: viewport_w, height: viewport_h), [face]),
            Some(kind),
            ViewportShape::Round,
        ),
        None => face,
    }
}

fn push_gauges_and_labels(
    intl: &Intl,
    draws: &mut Vec<Draw>,
    centre_x: f32,
    centre_y: f32,
    miner: &MinerData,
    seed_gauges: bool,
) {
    // The gauge state and outer ring are driven by the 1-minute hashrate average
    // against the hashrate target; the dial label below shows the same value. The
    // inner ring is positioned by the power target independently, but shares the
    // single hashrate-derived color.
    let state = gauge::gauge_state(miner.hashrate_ths, miner.constraints.hashrate.as_ref());
    let hashrate_fraction = miner
        .hashrate_ths
        .zip(miner.constraints.hashrate)
        .map_or(0.0, |(hashrate, range)| {
            gauge::target_fraction(hashrate, &range)
        });

    // Lit states color both rings with the state fill. NotAvailable has no color:
    // both rings fill with the neutral gray track and the inner power label is
    // suppressed.
    let (fill, outer_fraction, show_power_label) = match ring_fill(state) {
        Some(fill) => (fill, hashrate_fraction, true),
        None => (ArcFill::Solid(INACTIVE_TICK), 1.0, false),
    };
    let hashrate_text = hashrate_label(intl, miner.hashrate_ths);
    let outer = place_label(
        (std::f32::consts::TAU * outer_fraction).max(OUTER_MIN_SWEEP),
        estimated_advance(&hashrate_text, HASHRATE_LABEL_SIZE) / HASHRATE_RADIUS,
        HASHRATE_LABEL_OFFSET,
    );
    let inner_fraction = miner
        .power_w
        .zip(miner.constraints.power)
        .map_or(0.0, |(power, range)| gauge::target_fraction(power, &range));
    let inner_end = std::f32::consts::TAU * inner_fraction;
    let power_text = show_power_label.then(|| power_label(intl, miner.power_w));
    let inner = power_text.as_deref().map(|text| {
        place_label(
            inner_end,
            estimated_advance(text, POWER_LABEL_SIZE) / POWER_RADIUS,
            POWER_LABEL_OFFSET,
        )
    });

    push_gauge_arc(
        draws,
        centre_x,
        centre_y,
        HASHRATE_RADIUS,
        seeded_end(outer.arc_end, seed_gauges),
        fill,
        &ArcSegments::Continuous,
        ArcCap::Round,
        "hashrate-gauge",
    );

    let inner_segments = ArcSegments::Explicit(gauge::TICK_SPANS.to_vec());
    push_gauge_arc(
        draws,
        centre_x,
        centre_y,
        POWER_RADIUS,
        seeded_end(
            inner.as_ref().map_or(inner_end, |ring| ring.arc_end),
            seed_gauges,
        ),
        fill,
        &inner_segments,
        ArcCap::Butt,
        "power-gauge",
    );

    draws.push(Draw::curved_text(
        centre_x,
        centre_y,
        HASHRATE_RADIUS,
        outer.label_angle,
        outer.label_anchor,
        text_facing_for_angle(outer.label_angle),
        hashrate_text,
        style!(size: HASHRATE_LABEL_SIZE, weight: FontWeight::REGULAR, color: LABEL_GRAY),
    ));
    if let Some((ring, text)) = inner.zip(power_text) {
        draws.push(Draw::curved_text(
            centre_x,
            centre_y,
            POWER_RADIUS,
            ring.label_angle,
            ring.label_anchor,
            text_facing_for_angle(ring.label_angle),
            text,
            style!(size: POWER_LABEL_SIZE, weight: FontWeight::REGULAR, color: LABEL_GRAY),
        ));
    }
}

/// Where a ring's arc ends, and where its label goes.
struct LabeledRing {
    arc_end: f32,
    label_angle: f32,
    label_anchor: ArcAnchor,
}

/// The label rides the end of the arc.
/// An arc that would run into it stops short, and the label is centered in the cutout.
fn place_label(arc_end: f32, label_sweep: f32, gap: f32) -> LabeledRing {
    let cutout = label_sweep + 2.0 * gap;
    let arc_limit = std::f32::consts::TAU - cutout;
    if arc_end >= arc_limit {
        return LabeledRing {
            arc_end: arc_limit,
            label_angle: arc_limit + cutout / 2.0,
            label_anchor: ArcAnchor::Center,
        };
    }
    let label_angle = arc_end + gap;
    LabeledRing {
        arc_end,
        label_angle,
        label_anchor: text_anchor_for_angle(label_angle),
    }
}

/// Only the host can measure text, so this sums rounded-up advances
/// of Braiins Deck Sans, in ems.
fn estimated_advance(text: &str, size: u32) -> f32 {
    let advance = |c: char| match c {
        '.' | ',' => 0.28,
        '/' | '-' => 0.4,
        'M' | 'W' => 0.9,
        'A'..='Z' => 0.71,
        // CJK, whose fallback glyphs are full-width.
        '\u{2E80}'.. => 1.0,
        _ if c.is_whitespace() => 0.26,
        _ => 0.6,
    };
    text.chars().map(advance).sum::<f32>() * f32_from_u32(size)
}

// On the seed frame the ring draws empty so the host's end-angle transition has a
// zero baseline to animate the real fill in from, even when miner data is already
// present on the first frame. Labels and gradients keep their real values so only
// the sweep grows into place.
fn seeded_end(arc_end: f32, seed: bool) -> f32 {
    if seed { 0.0 } else { arc_end }
}

fn text_anchor_for_angle(angle: f32) -> ArcAnchor {
    if text_facing_for_angle(angle) == ArcTextFacing::Inward {
        ArcAnchor::End
    } else {
        ArcAnchor::Start
    }
}

fn text_facing_for_angle(angle: f32) -> ArcTextFacing {
    let angle = angle.rem_euclid(std::f32::consts::TAU);
    if (90.0_f32.to_radians()..=270.0_f32.to_radians()).contains(&angle) {
        ArcTextFacing::Inward
    } else {
        ArcTextFacing::Outward
    }
}

fn hashrate_label(intl: &Intl, value: Option<f64>) -> String {
    ring_label(intl, value, |ths| {
        Hashrate::from_terahashes_per_second(ths).figure(2)
    })
}

fn power_label(intl: &Intl, value: Option<f64>) -> String {
    ring_label(intl, value, |watts| {
        ElectricPower::from_watts(watts).figure(0)
    })
}

/// A missing reading keeps its unit, which tells the two rings apart.
fn ring_label(intl: &Intl, value: Option<f64>, figure: impl Fn(f64) -> Figure) -> String {
    let reading = value.and_then(|value| figure(value).format());
    let missing = || {
        Some(Affixed {
            digits: format_lazy(intl, &NOT_AVAILABLE),
            ..figure(0.0).format()?
        })
    };
    reading.or_else(missing).map_or_else(
        || format_lazy(intl, &NOT_AVAILABLE),
        |written| written.text(),
    )
}

const NOT_AVAILABLE: Message = message_descriptor!(
    default_message: "N/A",
    description: "Mining Clock widget, curved along a ring around the dial, in place of the number in the miner's hashrate or power when it is not known; its unit follows, such as N/A TH/s. Short",
);

// The ring is always emitted, even at a zero sweep, so the host keeps a stable
// transition slot for it across data loads and animates the end angle in place.
// Explicit segments hold absolute positions; the renderer clips them to the
// (possibly interpolated) end angle, so the full span set is passed through.
#[expect(
    clippy::too_many_arguments,
    reason = "flat gauge geometry helper keeps render call sites readable"
)]
fn push_gauge_arc(
    draws: &mut Vec<Draw>,
    centre_x: f32,
    centre_y: f32,
    radius: f32,
    arc_end: f32,
    fill: ArcFill,
    segments: &ArcSegments,
    cap: ArcCap,
    transition_id: &str,
) {
    draws.push(
        Draw::arc(
            centre_x,
            centre_y,
            radius,
            0.0,
            arc_end,
            RING_WIDTH,
            fill,
            segments.clone(),
            cap,
        )
        .transition(transition_id, GAUGE_TRANSITION_MS, Easing::EaseOutCubic),
    );
}

// ── Date window ────────────────────────────────────────────────────────

const FRAC_1_SQRT_2: f32 = std::f32::consts::FRAC_1_SQRT_2;
const RING_POINTS_UNIT: [(f32, f32); 32] = [
    (1.0, 0.0),
    (0.980_785_25, 0.195_090_32),
    (0.923_879_5, 0.382_683_43),
    (0.831_469_6, 0.555_570_24),
    (FRAC_1_SQRT_2, FRAC_1_SQRT_2),
    (0.555_570_24, 0.831_469_6),
    (0.382_683_43, 0.923_879_5),
    (0.195_090_32, 0.980_785_25),
    (0.0, 1.0),
    (-0.195_090_32, 0.980_785_25),
    (-0.382_683_43, 0.923_879_5),
    (-0.555_570_24, 0.831_469_6),
    (-FRAC_1_SQRT_2, FRAC_1_SQRT_2),
    (-0.831_469_6, 0.555_570_24),
    (-0.923_879_5, 0.382_683_43),
    (-0.980_785_25, 0.195_090_32),
    (-1.0, 0.0),
    (-0.980_785_25, -0.195_090_32),
    (-0.923_879_5, -0.382_683_43),
    (-0.831_469_6, -0.555_570_24),
    (-FRAC_1_SQRT_2, -FRAC_1_SQRT_2),
    (-0.555_570_24, -0.831_469_6),
    (-0.382_683_43, -0.923_879_5),
    (-0.195_090_32, -0.980_785_25),
    (0.0, -1.0),
    (0.195_090_32, -0.980_785_25),
    (0.382_683_43, -0.923_879_5),
    (0.555_570_24, -0.831_469_6),
    (FRAC_1_SQRT_2, -FRAC_1_SQRT_2),
    (0.831_469_6, -0.555_570_24),
    (0.923_879_5, -0.382_683_43),
    (0.980_785_25, -0.195_090_32),
];

#[expect(
    clippy::too_many_arguments,
    reason = "flat geometry helper that forwards explicit dial-space metrics"
)]
fn date_window(
    centre_x: f32,
    dial_top_y: f32,
    scale: f32,
    now: &SystemTime,
    offset_secs: i32,
    palette: &ClockPalette,
    weight: FontWeight,
    draws: &mut Vec<Draw>,
) {
    // The date window is a 60×60 box anchored inside the dial inner-rect
    // (390-native); top-left y=250 puts its centre at native y=280. All these
    // native offsets scale with the dial, and `dial_top_y` then translates
    // into widget viewport coords.
    let cx = centre_x;
    let cy = dial_top_y + 280.0 * scale;
    let radius = 30.0 * scale;
    // 32-point closed smooth path → visually round 1px border.
    let ring_pts: Vec<(f32, f32)> = RING_POINTS_UNIT
        .iter()
        .map(|&(ux, uy)| (cx + ux * radius, cy + uy * radius))
        .collect();
    draws.push(Draw::path(
        ring_pts,
        1.0,
        palette.date_window,
        true,
        Interpolation::CatmullRom,
    ));
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "scaled day-font size is a small positive widget-pixel value"
    )]
    let day_font = (24.0 * scale) as u32;
    // `VerticalAlign::Center` keeps the digit visually centred
    // on the ring instead of sitting half a font-size below it.
    let day_str = bmc_wasm_sdk::fmt!("{}", local_or_system(now, offset_secs).day);
    draws.push(Draw::text(
        cx,
        cy,
        day_str,
        style!(
            size: day_font,
            weight: weight,
            color: palette.date_window,
            align: TextAlign::Center,
            valign: VerticalAlign::Center,
        ),
    ));
}

#[cfg(test)]
mod tests {
    use bmc_wasm_sdk::typography::NBSP;
    use bmc_wasm_sdk::wasm_test;

    use super::*;

    /// Words every message in English, having no files.
    fn english() -> Intl {
        Intl::__with_files(&[], None)
    }

    fn power(value: Option<f64>) -> String {
        power_label(&english(), value)
    }

    #[wasm_test]
    fn a_ring_with_room_for_its_label_keeps_its_arc() {
        let ring = place_label(5.0, 0.5, 0.1);
        assert!((ring.arc_end - 5.0).abs() < 1e-4);
        assert!((ring.label_angle - 5.1).abs() < 1e-4);
        assert_eq!(ring.label_anchor, ArcAnchor::Start);
    }

    #[wasm_test]
    fn a_full_ring_is_cut_out_around_its_label() {
        let tau = std::f32::consts::TAU;
        for (label_sweep, gap) in [(0.5, 0.1), (0.25, 0.02)] {
            let ring = place_label(tau, label_sweep, gap);
            let label_start = ring.label_angle - label_sweep / 2.0;
            let label_end = ring.label_angle + label_sweep / 2.0;
            assert_eq!(ring.label_anchor, ArcAnchor::Center);
            assert!((label_start - ring.arc_end - gap).abs() < 1e-4);
            assert!((tau - label_end - gap).abs() < 1e-4);
        }
    }

    #[wasm_test]
    fn a_reading_is_labelled_with_its_unit() {
        let hashrate = hashrate_label(&english(), Some(122.48));
        assert_eq!(hashrate, format!("122,48{NBSP}TH/s"));
        assert_eq!(power(Some(41.2)), format!("41{NBSP}W"));
        assert_eq!(power(Some(3_600.0)), format!("3{NBSP}600{NBSP}W"));
        assert_eq!(power(Some(-5.0)), format!("-5{NBSP}W"));
    }

    #[wasm_test]
    fn a_missing_reading_keeps_its_unit() {
        let hashrate = hashrate_label(&english(), None);
        assert_eq!(hashrate, format!("N/A{NBSP}TH/s"));
        assert_eq!(power(None), format!("N/A{NBSP}W"));
    }

    #[wasm_test]
    fn a_reading_that_is_no_number_is_labelled_as_missing() {
        assert_eq!(power(Some(f64::NAN)), power(None));
    }
}
