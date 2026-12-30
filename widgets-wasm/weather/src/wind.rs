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

use bmc_wasm_sdk::types::Angle;
use bmc_wasm_sdk::{Intl, format_message};

/// The eight points as [`line`]'s message selects by them.
const COMPASS: [&str; 8] = [
    "north",
    "northeast",
    "east",
    "southeast",
    "south",
    "southwest",
    "west",
    "northwest",
];

fn cardinal(bearing: Angle) -> &'static str {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "bearing divided by 45 and rounded is always a small integer; truncation is intentional"
    )]
    let index = (bearing.as_degrees() / 45.0).round() as i64;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "rem_euclid(8) on i64 is always in [0, 7]; fits usize on all targets"
    )]
    COMPASS[index.rem_euclid(8) as usize]
}

/// Where the wind blows from, and its `speed` as written.
#[must_use]
pub fn line(intl: &Intl, bearing: Angle, speed: &str) -> String {
    format_message!(
        intl,
        default_message: "Wind From The {direction, select, north {North} northeast {Northeast} east {East} southeast {Southeast} south {South} southwest {Southwest} west {West} other {Northwest}} {speed}",
        description: "Weather widget, one line under the hourly forecast on the largest layout: the direction the wind blows from, other being northwest, and its speed with the unit, such as 3.5 m/s; about 440 px at 24 px type",
        values: { direction: cardinal(bearing), speed: speed },
    )
}

#[cfg(test)]
mod tests {
    use bmc_wasm_sdk::wasm_test;

    use super::*;

    #[wasm_test]
    fn maps_degrees_to_eight_point_compass() {
        let at = |degrees| cardinal(Angle::from_degrees(degrees));
        assert_eq!(at(0.0), "north");
        assert_eq!(at(45.0), "northeast");
        assert_eq!(at(177.0), "south");
        assert_eq!(at(315.0), "northwest");
        assert_eq!(at(360.0), "north");
    }

    #[wasm_test]
    fn the_line_names_every_point_then_the_speed() {
        let intl = crate::intl();
        let points = [
            "North",
            "Northeast",
            "East",
            "Southeast",
            "South",
            "Southwest",
            "West",
            "Northwest",
        ];
        for (point, degrees) in points
            .into_iter()
            .zip((0..8).map(|at| f64::from(at) * 45.0))
        {
            assert_eq!(
                line(&intl, Angle::from_degrees(degrees), "3 m/s"),
                format!("Wind From The {point} 3 m/s")
            );
        }
    }
}
