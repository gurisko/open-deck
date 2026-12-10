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

//! Which layout a viewport gets, and the launch the layouts draw.

use bmc_wasm_sdk::{SizeVariant, WidgetSize, WidgetViewport, fmt, ufmt};

/// The frames a layout is picked for: the four BMC100 slots and BMM101's 480×320.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SizeBucket {
    Full,
    Large,
    Medium,
    Small,
    Bmm101,
}

impl SizeBucket {
    #[must_use]
    pub const fn design_size(self) -> (u32, u32) {
        match self {
            Self::Full => (1_280, 480),
            Self::Large => (638, 480),
            Self::Medium => (638, 238),
            Self::Small => (317, 238),
            Self::Bmm101 => (480, 320),
        }
    }
}

/// A rectangular viewport classified once for every layout:
/// its pixels with their closest BMC100 variant, and the bucket that picks the layout.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub size: WidgetSize,
    pub bucket: SizeBucket,
}

impl Frame {
    #[must_use]
    pub fn of(viewport: WidgetViewport) -> Self {
        Self {
            size: WidgetSize::from_dimensions(viewport.width, viewport.height),
            bucket: size_bucket(viewport.width, viewport.height),
        }
    }
}

/// The two BMM frames the narrow bucket has to tell apart.
const BMM100_HEIGHT: u32 = 240;
const BMM101_HEIGHT: u32 = SizeBucket::Bmm101.design_size().1;
/// Split at their midpoint, so either frame keeps its bucket a few pixels either way.
const BMM101_MIN_HEIGHT: u32 = u32::midpoint(BMM100_HEIGHT, BMM101_HEIGHT);
const BMM101_MAX_WIDTH: u32 = SizeBucket::Bmm101.design_size().0;

/// A landscape frame no wider than BMM101 and at least as tall as the BMM split
/// is BMM101; everything else takes the closest BMC100 variant, as the SDK does.
#[must_use]
pub fn size_bucket(width: u32, height: u32) -> SizeBucket {
    if width <= BMM101_MAX_WIDTH && height < width && height >= BMM101_MIN_HEIGHT {
        return SizeBucket::Bmm101;
    }
    match SizeVariant::closest(width, height) {
        SizeVariant::Full => SizeBucket::Full,
        SizeVariant::Large => SizeBucket::Large,
        SizeVariant::Medium => SizeBucket::Medium,
        SizeVariant::Small => SizeBucket::Small,
    }
}

/// What the widget holds of the next launch.
#[derive(Clone, Debug)]
pub enum State {
    Loading,
    Loaded(LaunchData),
    NoLaunch,
    Error(Failure),
}

/// Why no launch could be loaded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    Network,
    /// A 2xx that did not read as a launch, not nexus's valid "no upcoming launch".
    Unreadable,
    /// Any other HTTP status.
    Status(u32),
}

/// One upcoming-launch snapshot from nexus,
/// `None` wherever it named no value.
#[derive(Clone, Debug)]
pub struct LaunchData {
    pub mission_name: Option<String>,
    pub launch_unix: i64,
    pub status: Option<String>,
    pub rocket: Option<String>,
    pub place: Option<String>,
    pub landing: Landing,
    /// Which of its flights this one is for the booster, the first being 1.
    pub booster_flight: Option<i64>,
    pub payload: Option<MissionType>,
    pub spacecraft: Option<String>,
}

/// Where the booster comes down.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Landing {
    NotConfirmed,
    NoAttempt,
    /// Planned, with no word on where.
    Unknown,
    /// Launch Library 2's abbreviation, such as `RTLS`.
    At(String),
}

/// Compact "site pad" label, or whichever of the two there is.
#[must_use]
pub fn abbreviate_place(location: Option<&str>, pad: Option<&str>) -> Option<String> {
    let site = location
        .filter(|name| !name.is_empty())
        .map(abbreviate_site);
    let pad = pad.filter(|name| !name.is_empty()).map(abbreviate_pad);
    match (site, pad) {
        (Some(site), Some(pad)) => Some(fmt!("{} {}", site, pad)),
        (site, pad) => site.map(str::to_owned).or(pad),
    }
}

fn abbreviate_site(location: &str) -> &str {
    if location.contains("Cape Canaveral") {
        "CCSFS"
    } else if location.contains("Kennedy") {
        "KSC"
    } else if location.contains("Vandenberg") {
        "VSFB"
    } else if location.contains("Starbase") || location.contains("SpaceX") {
        "Starbase"
    } else {
        location
    }
}

fn abbreviate_pad(pad: &str) -> String {
    pad.replace("Space Launch Complex ", "SLC-")
        .replace("Launch Complex ", "LC-")
        .replace("Orbital Launch Mount ", "OLM-")
        .replace("Orbital Launch Pad ", "OLP-")
}

/// What a launch is for. Launch Library 2's types too wide for BMM101's detail column
/// have a variant each, which the widget words in short.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MissionType {
    Classified,
    Communications,
    Rideshare,
    Crewed,
    Robotic,
    Planetary,
    Lunar,
    Materials,
    SituationalAwareness,
    Extension,
    /// Any other type, which fits as Launch Library 2 words it.
    Other(String),
}

/// The word that sets each wide type apart.
const MISSION_TYPE_KEYS: [(&str, MissionType); 10] = [
    ("secret", MissionType::Classified),
    ("communications", MissionType::Communications),
    ("rideshare", MissionType::Rideshare),
    ("human", MissionType::Crewed),
    ("robotic", MissionType::Robotic),
    ("planetary", MissionType::Planetary),
    ("lunar", MissionType::Lunar),
    ("materials", MissionType::Materials),
    ("situational awareness", MissionType::SituationalAwareness),
    ("extension", MissionType::Extension),
];

impl MissionType {
    /// A key matches anywhere in the type, ignoring case,
    /// so a reworded type still finds its variant.
    #[must_use]
    pub fn from_launch_library(mission_type: &str) -> Self {
        let lower = mission_type.to_lowercase();
        MISSION_TYPE_KEYS
            .into_iter()
            .find_map(|(key, kind)| lower.contains(key).then_some(kind))
            .unwrap_or_else(|| Self::Other(mission_type.into()))
    }
}

/// A Dragon by what tells it apart: a crew capsule's name, else its serial.
/// Launch Library 2 prefixes both with the variant, too wide for BMM101's detail column.
#[must_use]
pub fn abbreviate_spacecraft(name: &str) -> String {
    let Some(capsule) = name
        .strip_prefix("Crew Dragon ")
        .or_else(|| name.strip_prefix("Cargo Dragon "))
    else {
        return name.into();
    };
    let serial = capsule
        .strip_prefix('C')
        .is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()));
    if serial {
        fmt!("Dragon {}", capsule)
    } else {
        capsule.into()
    }
}

#[cfg(test)]
mod tests {
    use bmc_wasm_sdk::wasm_test;

    use super::*;

    #[wasm_test]
    fn every_design_size_lands_in_its_own_bucket() {
        for bucket in [
            SizeBucket::Full,
            SizeBucket::Large,
            SizeBucket::Medium,
            SizeBucket::Small,
            SizeBucket::Bmm101,
        ] {
            let (width, height) = bucket.design_size();
            assert_eq!(size_bucket(width, height), bucket);
        }
    }

    #[wasm_test]
    fn the_bmm101_bucket_ends_at_the_midpoint_of_the_bmm_heights_and_at_its_width() {
        assert_eq!(size_bucket(320, 240), SizeBucket::Small, "BMM100");
        assert_eq!(size_bucket(480, 280), SizeBucket::Bmm101);
        assert_eq!(size_bucket(480, 279), SizeBucket::Medium);
        assert_eq!(size_bucket(481, 320), SizeBucket::Large);
    }

    #[wasm_test]
    fn abbreviates_known_sites_and_pads() {
        for (location, pad, place) in [
            (
                "Cape Canaveral SFS, FL, USA",
                "Space Launch Complex 40",
                "CCSFS SLC-40",
            ),
            (
                "Vandenberg SFB, CA, USA",
                "Space Launch Complex 4E",
                "VSFB SLC-4E",
            ),
            (
                "SpaceX Starbase, TX, USA",
                "Orbital Launch Pad 2",
                "Starbase OLP-2",
            ),
        ] {
            let abbreviated = abbreviate_place(Some(location), Some(pad));
            assert_eq!(abbreviated.as_deref(), Some(place));
        }
    }

    #[wasm_test]
    fn a_place_reads_as_what_is_known_of_it() {
        let site = Some("Wallops Island");
        let pad = Some("Space Launch Complex 40");
        assert_eq!(abbreviate_place(site, None).as_deref(), site);
        assert_eq!(abbreviate_place(site, Some("")).as_deref(), site);
        assert_eq!(abbreviate_place(None, pad).as_deref(), Some("SLC-40"));
        assert_eq!(abbreviate_place(Some(""), pad).as_deref(), Some("SLC-40"));
        assert_eq!(abbreviate_place(None, None), None);
    }

    #[wasm_test]
    fn a_reworded_mission_type_still_finds_its_variant() {
        for (reworded, kind) in [
            ("Government / Top Secret", MissionType::Classified),
            ("dedicated rideshare", MissionType::Rideshare),
            ("Human Spaceflight", MissionType::Crewed),
        ] {
            assert_eq!(MissionType::from_launch_library(reworded), kind);
        }
    }

    #[wasm_test]
    fn a_dragon_reads_as_its_crew_capsule_name_or_its_serial() {
        assert_eq!(abbreviate_spacecraft("Crew Dragon Endeavour"), "Endeavour");
        assert_eq!(abbreviate_spacecraft("Crew Dragon C205"), "Dragon C205");
        assert_eq!(abbreviate_spacecraft("Cargo Dragon C208"), "Dragon C208");
        for fits in ["Crew Dragon", "Cargo Dragon", "Dragon C113", "Ship 29"] {
            assert_eq!(abbreviate_spacecraft(fits), fits);
        }
    }
}
