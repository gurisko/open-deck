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

use std::collections::BTreeMap;

use bmc_platform::Product;
use bmc_widget_manifest::{Manifest, ParamKey, ParamValue};
use bmc_widget_protocol::{DisplayInfo, ViewportShape};
use uuid::Uuid;

use crate::config::widget_uuids::{CLOCK_UID, WEATHER_UID};

#[derive(Debug)]
pub struct DefaultWidget {
    pub product: Product,
    pub widget_type_id: Uuid,
    pub params: BTreeMap<ParamKey, ParamValue>,
}

#[must_use]
pub fn default_widgets() -> Vec<DefaultWidget> {
    [Product::Bmc100]
        .into_iter()
        .flat_map(|product| {
            crate::config::Config::platform_default(product)
                .scenes()
                .values()
                .flat_map(move |scene| {
                    scene.widgets.values().map(move |widget| DefaultWidget {
                        product,
                        widget_type_id: widget.widget_type_id,
                        params: widget.params.clone(),
                    })
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

#[must_use]
pub fn widget_uids() -> [(&'static str, Uuid); 3] {
    [
        ("clock", CLOCK_UID),
        ("weather", WEATHER_UID),
        ("setup-card", crate::widget::setup_card::SETUP_CARD_UID),
    ]
}

/// How a weather widget saved with `stored` params, stamped `params_version`,
/// comes up under the package `manifest` describes:
/// its migrator, run as `migrate` from its stdin to its stdout, first has its say
/// if the stamp predates the package, as at boot.
#[derive(Debug, PartialEq)]
pub struct WeatherLaunch {
    pub location: Option<ParamValue>,
    /// Still owed a run of the migrator, as after one the merge refused.
    pub owes_migration: bool,
    pub needs_setup: bool,
}

/// See [`WeatherLaunch`].
#[must_use]
pub fn weather_launch(
    manifest: &Manifest,
    params_version: Option<semver::Version>,
    stored: BTreeMap<ParamKey, ParamValue>,
    migrate: impl FnOnce(&[u8]) -> Vec<u8>,
) -> WeatherLaunch {
    use crate::widget::params_migration;

    let mut scene = crate::scene::Scene::fullscreen(WEATHER_UID, stored);
    let widget = scene
        .widgets
        .values_mut()
        .next()
        .expect("BUG: a full screen scene holds one widget");
    widget.params_version = params_version;
    if params_migration::migration_owed(widget, manifest) {
        let input = params_migration::migrator_input(
            widget.params_version.as_ref(),
            &manifest.version,
            &widget.params,
            &params_migration::MigratorViewport {
                width: DisplayInfo::BMC100.width,
                height: DisplayInfo::BMC100.height,
                viewport_shape: ViewportShape::Rectangular,
                display: DisplayInfo::BMC100,
            },
        );
        // A refused merge keeps the stored params and stamp, as the commit does.
        if let Ok(migrated) =
            params_migration::migrated_params(manifest, &widget.params, &migrate(&input))
        {
            widget.params = migrated;
            widget.params_version = Some(manifest.version.clone());
        }
    }
    let location = ParamKey::try_new("location".to_owned()).expect("BUG: a valid key");
    WeatherLaunch {
        location: params_migration::launch_params(widget, manifest).remove(&location),
        owes_migration: params_migration::migration_owed(widget, manifest),
        needs_setup: crate::widget::setup_card::needs_setup(widget, manifest),
    }
}

/// Every param the Deck hands the setup card.
#[must_use]
pub fn setup_card_params() -> [&'static str; 6] {
    crate::widget::setup_card::CARD_PARAMS
}

#[derive(Debug)]
pub struct MigrationManifestExpectations {
    pub clock_font: &'static str,
    pub weather_time_zone: &'static str,
    pub translated_font_styles: [&'static str; 3],
}

#[must_use]
pub fn migration_manifest_expectations() -> MigrationManifestExpectations {
    crate::config_migration::upgrade_v0::manifest_test_expectations()
}
