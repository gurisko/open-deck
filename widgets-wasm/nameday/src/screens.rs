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

//! The widget's one view, drawn from what it knows about today,
//! and the fixtures that stage it off-device.

use bmc_wasm_sdk::*;

use crate::manifest_params::Country;
use crate::render::{country_draw, date_draw, names_draw, status_draw};

/// Today's names, as far as the widget knows them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Names {
    /// Today's response has not arrived.
    Loading,
    /// Today's response holds no names for the country.
    Missing,
    /// Today's names for the country,
    /// as the API words them.
    Known(String),
}

/// The date row's text while the day's response,
/// which dates it, has not arrived.
pub const DATE_UNKNOWN: &str = "--";

#[derive(Clone, Debug)]
pub struct ViewData {
    pub size: WidgetSize,
    pub country: Country,
    pub names: Names,
    /// The date row's text; `None` hides the row.
    pub date: Option<String>,
}

#[must_use]
pub fn nameday_view(intl: &Intl, view: &ViewData) -> Node {
    let middle = match &view.names {
        Names::Known(names) => names_draw(view.size, names),
        Names::Missing => status_draw(
            view.size,
            &format_message!(
                intl,
                default_message: "N/A",
                description: "Nameday widget, a muted line in place of the names when there are none for today; shrinks to fit",
            ),
        ),
        Names::Loading => status_draw(
            view.size,
            &format_message!(
                intl,
                default_message: "Loading…",
                description: "Nameday widget, a muted line in place of the names until today's arrive; shrinks to fit",
            ),
        ),
    };

    let mut children = vec![country_draw(intl, view.size, view.country), middle];
    if let Some(date) = &view.date {
        children.push(date_draw(view.size, date));
    }
    col(props!(background: BLACK), children)
}

pub mod fixtures {
    use bmc_wasm_sdk::prelude::*;
    use bmc_wasm_sdk::{SystemTime, WidgetSize};

    use super::{DATE_UNKNOWN, Names, ViewData};
    use crate::manifest_params::Country;

    /// Noon UTC on Wednesday the 24th of December 2025, when Czechia celebrates Adam and Eve;
    /// noon keeps the date row on the 24th in any zone from UTC-11 to UTC+11.
    pub const CHRISTMAS_EVE: SystemTime = SystemTime {
        unix_secs: 1_766_577_600,
    };

    /// `names` for Czechia on [`CHRISTMAS_EVE`],
    /// the date row in the gallery's language.
    #[must_use]
    pub fn czechia(size: WidgetSize, names: Names) -> ViewData {
        let date = match names {
            Names::Loading => None,
            Names::Missing | Names::Known(_) => {
                CHRISTMAS_EVE.format_date(None, DateShape::Numeric, NameWidth::Abbreviated)
            }
        }
        .unwrap_or_else(|| DATE_UNKNOWN.to_owned());
        ViewData {
            size,
            country: Country::Cz,
            names,
            date: Some(date),
        }
    }
}

#[cfg(test)]
mod tests {
    use bmc_wasm_sdk::wasm_test;

    use super::*;

    /// The style of the autofit text in the names' place, the only one the view draws.
    fn middle_style(names: Names) -> TextStyle {
        let size = WidgetSize::from_dimensions(1_280, 480);
        let view = nameday_view(&crate::intl(), &fixtures::czechia(size, names));
        let Node::Column(_, children) = view else {
            panic!("BUG: the view is a column of bands");
        };
        children
            .iter()
            .find_map(|child| match child {
                Node::Canvas { draws, .. } => draws.iter().find_map(|draw| match draw {
                    Draw::AutofitText { style, .. } => Some(*style),
                    _ => None,
                }),
                _ => None,
            })
            .expect("BUG: the middle band draws autofit text")
    }

    #[wasm_test]
    fn a_placeholder_is_set_apart_from_names() {
        let names = middle_style(Names::Known("Adam a Eva".to_owned()));
        for placeholder in [Names::Missing, Names::Loading] {
            let style = middle_style(placeholder.clone());
            assert!(
                style.weight != names.weight
                    && style.color != names.color
                    && style.size < names.size,
                "{placeholder:?} drawn like names: {style:?} against {names:?}",
            );
        }
    }
}
