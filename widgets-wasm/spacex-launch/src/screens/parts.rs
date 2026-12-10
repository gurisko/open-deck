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

//! Reusable layout pieces: the label/value tables and the rocket panel.

use bmc_wasm_sdk::*;

use crate::model::{Landing, LaunchData, MissionType};
use crate::screens::words;

const FALCON_9: Bitmap = include_bitmap!("assets/falcon-9.png");
const FALCON_HEAVY: Bitmap = include_bitmap!("assets/falcon-heavy.png");
const UNKNOWN_ROCKET: Bitmap = include_bitmap!("assets/unknown.png");

/// The brand, joined so it never breaks across a line.
pub(super) const BRAND: &str = "Space\u{a0}X";

/// How a table sets its rows: the type of the label and of the value.
#[derive(Clone, Copy)]
pub(super) struct RowStyle {
    pub(super) size: u32,
    pub(super) line_height: f32,
    pub(super) label_color: Color,
    pub(super) value_color: Color,
    pub(super) value_weight: FontWeight,
    /// Where a value's lines sit once it wraps.
    pub(super) value_align: TextAlign,
}

impl RowStyle {
    /// The Deck tables: gray label, bold value.
    const fn deck(size: u32) -> Self {
        Self {
            size,
            line_height: 1.2,
            label_color: GRAY_30,
            value_color: GRAY_10,
            value_weight: FontWeight::BOLD,
            value_align: TextAlign::Left,
        }
    }
}

/// The countdown to the net time, and the status beside it.
/// Computed per render, so the timer keeps ticking between nexus refreshes;
/// once the net time passes, the status reads `Launched`.
pub(super) fn countdown(intl: &Intl, data: &LaunchData, now_secs: i64) -> (String, String) {
    let remaining = data.launch_unix - now_secs;
    let status = if remaining <= 0 {
        format_message!(
            intl,
            default_message: "Launched",
            description: "SpaceX Launch widget, the value of the row labelled Status once the launch time has passed; at most 140 px at 16 px type",
        )
    } else if let Some(status) = &data.status {
        status.clone()
    } else {
        format_message!(
            intl,
            default_message: "TBD",
            description: "SpaceX Launch widget, the value of the row labelled Status when the launch's status is not known yet; English abbreviates To Be Determined; at most 140 px at 16 px type",
        )
    };
    (launch_clock(remaining), status)
}

/// The time left as a launch countdown writes it, in no language:
/// `T-30:01:54:05` in days, hours, minutes and seconds, `T-0` once it is up.
/// Every field takes at least two digits, so `T-00:20:…` does not read as `T-0`.
/// All four always show, as a three-field `T-120:05:30` would read as hours, minutes and seconds.
fn launch_clock(remaining_secs: i64) -> String {
    if remaining_secs <= 0 {
        return String::from("T-0");
    }
    let mut out = String::from("T-");
    format::push_pad2(&mut out, remaining_secs.div_euclid(86_400));
    for part in [
        remaining_secs.rem_euclid(86_400).div_euclid(3_600),
        remaining_secs.rem_euclid(3_600).div_euclid(60),
        remaining_secs.rem_euclid(60),
    ] {
        out.push(':');
        format::push_pad2(&mut out, part);
    }
    out
}

fn table_row(label: &str, value: &str, style: RowStyle) -> Node {
    let label = text(
        label,
        style!(size: style.size, color: style.label_color, line_height: style.line_height),
    );
    let value = text(
        value,
        style!(
            size: style.size,
            color: style.value_color,
            weight: style.value_weight,
            align: style.value_align,
            line_height: style.line_height,
        ),
    );
    // The gap is what keeps the two apart once the value grows enough to
    // wrap: the spacer collapses to nothing at that point, and without it
    // the label and the value touch.
    row(props!(gap: 8.0), [label, spacer(1.0), value])
}

pub(super) const DIVIDER_THICKNESS: f32 = 1.0;

/// Thin horizontal separator line.
pub(super) fn divider() -> Node {
    col(props!(height: DIVIDER_THICKNESS, background: GRAY_90), [])
}

/// The left table's rows, ruled apart: Scheduled, Status, Rocket, Place.
pub(super) fn launch_info_rows(
    intl: &Intl,
    data: &LaunchData,
    countdown: &str,
    status: &str,
    style: RowStyle,
) -> [Node; 7] {
    let scheduled_label = format_message!(
        intl,
        default_message: "Scheduled",
        description: "SpaceX Launch widget, the label of the row counting down to the launch, such as T-00:20:28:39; at most 110 px at 20 px type",
    );
    let status_label = format_message!(
        intl,
        default_message: "Status",
        description: "SpaceX Launch widget, the label of the row saying whether the launch goes ahead, such as Go for Launch; at most 80 px at 20 px type",
    );
    let rocket_label = format_message!(
        intl,
        default_message: "Rocket",
        description: "SpaceX Launch widget, the label of the row naming the rocket, such as Falcon 9 Block 5; at most 80 px at 20 px type",
    );
    let place_label = format_message!(
        intl,
        default_message: "Place",
        description: "SpaceX Launch widget, the label of the row naming where the rocket launches from, such as VSFB SLC-4E; at most 80 px at 20 px type",
    );
    let rocket = data.rocket.clone().unwrap_or_else(|| {
        format_message!(
            intl,
            default_message: "Unknown",
            description: "SpaceX Launch widget, the value of the row labelled Rocket when the rocket is not known; at most 140 px at 16 px type",
        )
    });
    let place = data.place.clone().unwrap_or_else(|| {
        format_message!(
            intl,
            default_message: "Unknown",
            description: "SpaceX Launch widget, the value of the row labelled Place when the launch site is not known; at most 140 px at 16 px type",
        )
    });
    [
        table_row(&scheduled_label, countdown, style),
        divider(),
        table_row(&status_label, status, style),
        divider(),
        table_row(&rocket_label, &rocket, style),
        divider(),
        table_row(&place_label, &place, style),
    ]
}

/// The right table's rows, ruled apart: Landing, Booster, Payload, Spacecraft.
pub(super) fn detail_rows(intl: &Intl, data: &LaunchData, style: RowStyle) -> [Node; 7] {
    let landing_label = format_message!(
        intl,
        default_message: "Landing",
        description: "SpaceX Launch widget, the label of the row saying where the rocket's booster comes down, such as RTLS; at most 70 px at 16 px type",
    );
    let booster_label = format_message!(
        intl,
        default_message: "Booster",
        description: "SpaceX Launch widget, the label of the row counting the flights of the rocket's first stage, this launch included; at most 70 px at 16 px type",
    );
    let payload_label = format_message!(
        intl,
        default_message: "Payload",
        description: "SpaceX Launch widget, the label of the row naming the kind of mission, such as Comms or Resupply; at most 70 px at 16 px type",
    );
    let spacecraft_label = format_message!(
        intl,
        default_message: "Spacecraft",
        description: "SpaceX Launch widget, the label of the row naming the capsule or ship on the rocket, such as Dragon C208; at most 80 px at 16 px type",
    );
    let payload = data
        .payload
        .as_ref()
        .map_or_else(|| words::not_available(intl), |kind| payload(intl, kind));
    let spacecraft = data
        .spacecraft
        .clone()
        .unwrap_or_else(|| words::not_available(intl));
    [
        table_row(&landing_label, &landing(intl, &data.landing), style),
        divider(),
        table_row(&booster_label, &booster(intl, data.booster_flight), style),
        divider(),
        table_row(&payload_label, &payload, style),
        divider(),
        table_row(&spacecraft_label, &spacecraft, style),
    ]
}

fn landing(intl: &Intl, landing: &Landing) -> String {
    match landing {
        Landing::NotConfirmed => format_message!(
            intl,
            default_message: "Not confirmed",
            description: "SpaceX Launch widget, the value of the row labelled Landing when it is not known yet whether the rocket's booster will land; at most 110 px at 16 px type",
        ),
        Landing::NoAttempt => format_message!(
            intl,
            default_message: "No attempt",
            description: "SpaceX Launch widget, the value of the row labelled Landing when the rocket's booster will not try to land; at most 110 px at 16 px type",
        ),
        Landing::Unknown => format_message!(
            intl,
            default_message: "Unknown",
            description: "SpaceX Launch widget, the value of the row labelled Landing when the rocket's booster will try to land but where is not known; at most 110 px at 16 px type",
        ),
        Landing::At(place) => place.clone(),
    }
}

/// A debut as such, else the booster's flights, this launch included.
fn booster(intl: &Intl, flight: Option<i64>) -> String {
    match flight {
        None => words::not_available(intl),
        Some(..=1) => format_message!(
            intl,
            default_message: "Flight #1",
            description: "SpaceX Launch widget, the value of the row labelled Booster when the rocket's first stage has never flown before; at most 110 px at 16 px type",
        ),
        Some(flights) => format_message!(
            intl,
            default_message: "{flights}× flown",
            description: "SpaceX Launch widget, the value of the row labelled Booster; flights counts the flights of the rocket's first stage with this launch as the last, a whole number from 2; at most 110 px at 16 px type",
            values: { flights: flights },
        ),
    }
}

fn payload(intl: &Intl, kind: &MissionType) -> String {
    match kind {
        MissionType::Classified => format_message!(
            intl,
            default_message: "Classified",
            description: "SpaceX Launch widget, the value of the row labelled Payload for a secret government mission; at most 110 px at 16 px type",
        ),
        MissionType::Communications => format_message!(
            intl,
            default_message: "Comms",
            description: "SpaceX Launch widget, the value of the row labelled Payload for a communications mission, such as a batch of Starlink satellites; English shortens communications; at most 110 px at 16 px type",
        ),
        MissionType::Rideshare => format_message!(
            intl,
            default_message: "Rideshare",
            description: "SpaceX Launch widget, the value of the row labelled Payload for a mission many customers' small satellites share; at most 110 px at 16 px type",
        ),
        MissionType::Crewed => format_message!(
            intl,
            default_message: "Crewed",
            description: "SpaceX Launch widget, the value of the row labelled Payload for a mission with people on board; at most 110 px at 16 px type",
        ),
        MissionType::Robotic => format_message!(
            intl,
            default_message: "Robotic",
            description: "SpaceX Launch widget, the value of the row labelled Payload for a mission exploring space by robot; at most 110 px at 16 px type",
        ),
        MissionType::Planetary => format_message!(
            intl,
            default_message: "Planetary",
            description: "SpaceX Launch widget, the value of the row labelled Payload for a planetary science mission; at most 110 px at 16 px type",
        ),
        MissionType::Lunar => format_message!(
            intl,
            default_message: "Lunar",
            description: "SpaceX Launch widget, the value of the row labelled Payload for a mission exploring the Moon; at most 110 px at 16 px type",
        ),
        MissionType::Materials => format_message!(
            intl,
            default_message: "Materials",
            description: "SpaceX Launch widget, the value of the row labelled Payload for a materials science mission; at most 110 px at 16 px type",
        ),
        MissionType::SituationalAwareness => format_message!(
            intl,
            default_message: "SSA",
            description: "SpaceX Launch widget, the value of the row labelled Payload for a mission tracking objects in orbit; English abbreviates Space Situational Awareness; at most 110 px at 16 px type",
        ),
        MissionType::Extension => format_message!(
            intl,
            default_message: "Extension",
            description: "SpaceX Launch widget, the value of the row labelled Payload for a mission keeping a spacecraft already in orbit in service for longer; at most 110 px at 16 px type",
        ),
        MissionType::Other(kind) => kind.clone(),
    }
}

/// Left table: Scheduled, Status, Rocket, Place.
pub(super) fn launch_info_table(
    intl: &Intl,
    font_size: u32,
    gap: f32,
    data: &LaunchData,
    countdown: &str,
    status: &str,
) -> Node {
    col(
        props!(gap: gap, flex: 1.0),
        launch_info_rows(intl, data, countdown, status, RowStyle::deck(font_size)),
    )
}

/// Right table: Landing, Booster, Payload, Spacecraft.
pub(super) fn detail_table(intl: &Intl, font_size: u32, gap: f32, data: &LaunchData) -> Node {
    col(
        props!(gap: gap, flex: 1.0),
        detail_rows(intl, data, RowStyle::deck(font_size)),
    )
}

/// Rocket image panel (right side, full-height canvas with bitmap).
pub(super) fn rocket_panel(rocket_name: Option<&str>, h: f32) -> Node {
    let bmp = rocket_name.map_or(&UNKNOWN_ROCKET, rocket_bitmap);
    canvas(
        props!(width: 320.0, height: h),
        [Draw::bitmap(0.0, 0.0, 320.0, h, bmp)],
    )
}

fn rocket_bitmap(name: &str) -> &'static Bitmap {
    let lower = name.as_bytes();
    let has_falcon = name.contains("Falcon") || name.contains("falcon");
    if has_falcon && (contains_bytes(lower, b"heavy") || contains_bytes(lower, b"Heavy")) {
        &FALCON_HEAVY
    } else if has_falcon && (contains_bytes(lower, b"9") || contains_bytes(lower, b"nine")) {
        &FALCON_9
    } else {
        &UNKNOWN_ROCKET
    }
}

fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

#[cfg(test)]
mod tests {
    use bmc_wasm_sdk::wasm_test;

    use super::{MissionType, booster, payload};

    #[wasm_test]
    fn booster_reads_first_flight_then_flown_count() {
        let reads = |flight| booster(&crate::intl(), Some(flight));
        assert_eq!(reads(0), "Flight #1");
        assert_eq!(reads(1), "Flight #1");
        assert_eq!(reads(3), "3× flown");
    }

    /// Every mission type Launch Library 2 lists, and what the widget reads for it.
    const LL2_MISSION_TYPES: [(&str, &str); 22] = [
        ("Earth Science", "Earth Science"),
        ("Planetary Science", "Planetary"),
        ("Astrophysics", "Astrophysics"),
        ("Heliophysics", "Heliophysics"),
        ("Human Exploration", "Crewed"),
        ("Robotic Exploration", "Robotic"),
        ("Government/Top Secret", "Classified"),
        ("Tourism", "Tourism"),
        ("Unknown", "Unknown"),
        ("Communications", "Comms"),
        ("Resupply", "Resupply"),
        ("Suborbital", "Suborbital"),
        ("Test Flight", "Test Flight"),
        ("Dedicated Rideshare", "Rideshare"),
        ("Navigation", "Navigation"),
        ("Test Target", "Test Target"),
        ("Lunar Exploration", "Lunar"),
        ("Materials Science", "Materials"),
        ("Biology", "Biology"),
        ("Space Situational Awareness", "SSA"),
        ("Technology", "Technology"),
        ("Mission Extension", "Extension"),
    ];

    #[wasm_test]
    fn only_the_ll2_mission_types_too_wide_for_their_column_are_shortened() {
        for (ll2, reads) in LL2_MISSION_TYPES {
            let kind = MissionType::from_launch_library(ll2);
            assert_eq!(payload(&crate::intl(), &kind), reads, "{ll2}");
        }
    }
}
