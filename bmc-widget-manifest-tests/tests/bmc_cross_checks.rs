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

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::str::FromStr;

use bmc::manifest_test_support::{
    WeatherLaunch, default_widgets, migration_manifest_expectations, setup_card_params,
    weather_launch, widget_uids,
};
use bmc_widget_manifest::{Manifest, ParamKey, ParamKind, ParamValue, StringParam};

fn load_wasm_manifest(name: &str) -> Manifest {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("BUG: manifest test crate must be below workspace root")
        .join("widgets-wasm")
        .join(name)
        .join("manifest.json");
    let json = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("BUG: read {}: {error}", path.display()));
    Manifest::from_str(&json)
        .unwrap_or_else(|error| panic!("BUG: parse {}: {error}", path.display()))
}

#[test]
fn every_default_widget_matches_its_manifest() {
    let manifests: HashMap<_, _> = ["clock", "weather"]
        .into_iter()
        .map(|name| {
            let manifest = load_wasm_manifest(name);
            (manifest.uid, manifest)
        })
        .collect();

    for widget in default_widgets() {
        let manifest = manifests
            .get(&widget.widget_type_id)
            .expect("BUG: default scene uses a widget without a shipped manifest");
        for (key, definition) in &manifest.params {
            assert!(
                definition.is_optional || widget.params.contains_key(key),
                "{:?} default for {} is missing required param {key:?}",
                widget.product,
                manifest.name
            );
        }
        for (key, value) in &widget.params {
            let definition = manifest.params.get(key).unwrap_or_else(|| {
                panic!(
                    "{:?} default for {} carries undeclared param {key:?}",
                    widget.product, manifest.name
                )
            });
            let kind_matches = match value {
                ParamValue::Null => definition.is_optional,
                ParamValue::Boolean(_) => matches!(definition.kind, ParamKind::Boolean(_)),
                ParamValue::Integer(_) => matches!(definition.kind, ParamKind::Integer(_)),
                ParamValue::Double(_) => matches!(definition.kind, ParamKind::Double(_)),
                ParamValue::String(_) => {
                    matches!(
                        definition.kind,
                        ParamKind::String(_) | ParamKind::Timezone(_)
                    )
                }
                ParamValue::List(_) => matches!(definition.kind, ParamKind::Array(_)),
                ParamValue::Object(_) => false,
            };
            assert!(
                kind_matches,
                "{:?} default for {} has wrong type for {key:?}",
                widget.product, manifest.name
            );
            if let (ParamValue::String(value), ParamKind::String(StringParam { enum_values, .. })) =
                (value, &definition.kind)
            {
                assert!(
                    enum_values.is_empty()
                        || enum_values.iter().any(|option| option.value == *value),
                    "{:?} default for {} uses undeclared enum value {value:?}",
                    widget.product,
                    manifest.name
                );
            }
        }
    }
}

#[test]
fn manifest_uids_match_the_shipped_manifests() {
    for (name, uid) in widget_uids() {
        assert_eq!(
            load_wasm_manifest(name).uid,
            uid,
            "{name} UID constant does not match its shipped manifest"
        );
    }
}

#[test]
fn the_setup_card_declares_every_param_the_deck_hands_it() {
    let declared: BTreeSet<String> = load_wasm_manifest("setup-card")
        .params
        .keys()
        .map(|key| key.as_str().to_owned())
        .collect();
    let handed: BTreeSet<String> = setup_card_params().into_iter().map(str::to_owned).collect();

    assert_eq!(declared, handed);
}

/// The weather package's own migrator, as the Deck runs it.
fn weather_migrator(input: &[u8]) -> Vec<u8> {
    let mut output = Vec::new();
    weather_migrate_params::run(input, &mut output).expect("the weather migrator runs");
    output
}

fn weather_params(params: &[(&str, &str)]) -> BTreeMap<ParamKey, ParamValue> {
    params
        .iter()
        .map(|(key, value)| {
            (
                ParamKey::try_new((*key).to_owned()).expect("BUG: a valid key"),
                ParamValue::String((*value).to_owned()),
            )
        })
        .collect()
}

#[test]
fn a_fresh_decks_weather_is_migrated_and_waits_for_its_location() {
    let weather_uid = widget_uids()
        .into_iter()
        .find_map(|(name, uid)| (name == "weather").then_some(uid))
        .expect("BUG: weather is a known widget");
    let factory = default_widgets()
        .into_iter()
        .find(|widget| widget.widget_type_id == weather_uid)
        .expect("BUG: the default scene places a weather widget");
    let manifest = load_wasm_manifest("weather");

    let launch = weather_launch(&manifest, None, factory.params, weather_migrator);

    assert_eq!(
        launch,
        WeatherLaunch {
            location: Some(ParamValue::String(String::new())),
            owes_migration: false,
            needs_setup: true,
        }
    );
}

#[test]
fn a_weather_widget_saved_with_its_location_keeps_it() {
    let stored = weather_params(&[("location", "Brno"), ("time_zone", "location")]);

    let launch = weather_launch(
        &load_wasm_manifest("weather"),
        Some(semver::Version::new(0, 1, 0)),
        stored,
        weather_migrator,
    );

    assert_eq!(
        launch,
        WeatherLaunch {
            location: Some(ParamValue::String("Brno".to_owned())),
            owes_migration: false,
            needs_setup: false,
        }
    );
}

#[test]
fn a_weather_widget_saved_without_a_location_keeps_the_old_default() {
    let launch = weather_launch(
        &load_wasm_manifest("weather"),
        Some(semver::Version::new(0, 1, 0)),
        BTreeMap::new(),
        weather_migrator,
    );

    assert_eq!(
        launch,
        WeatherLaunch {
            location: Some(ParamValue::String("Prague".to_owned())),
            owes_migration: false,
            needs_setup: false,
        }
    );
}

#[test]
fn a_weather_widget_added_now_waits_for_its_location() {
    let manifest = load_wasm_manifest("weather");
    let seeded = weather_params(&[("location", ""), ("time_zone", "location")]);

    let launch = weather_launch(&manifest, Some(manifest.version.clone()), seeded, |_| {
        panic!("a widget stamped with the installed version owes no migration")
    });

    assert_eq!(
        launch,
        WeatherLaunch {
            location: Some(ParamValue::String(String::new())),
            owes_migration: false,
            needs_setup: true,
        }
    );
}

fn param_kind<'manifest>(manifest: &'manifest Manifest, key: &str) -> &'manifest ParamKind {
    &manifest
        .params
        .get(key)
        .unwrap_or_else(|| panic!("BUG: manifest has no param {key:?}"))
        .kind
}

fn string_default(manifest: &Manifest, key: &str) -> String {
    let ParamKind::String(StringParam { default_value, .. }) = param_kind(manifest, key) else {
        panic!("BUG: manifest param {key:?} is not a string");
    };
    default_value
        .clone()
        .unwrap_or_else(|| panic!("BUG: manifest param {key:?} has no default"))
}

fn string_enum(manifest: &Manifest, key: &str) -> BTreeSet<String> {
    let ParamKind::String(StringParam { enum_values, .. }) = param_kind(manifest, key) else {
        panic!("BUG: manifest param {key:?} is not a string");
    };
    enum_values
        .iter()
        .map(|option| option.value.clone())
        .collect()
}

#[test]
fn migration_fallbacks_match_the_shipped_manifests() {
    let expected = migration_manifest_expectations();
    let clock = load_wasm_manifest("clock");
    let weather = load_wasm_manifest("weather");

    assert_eq!(
        string_default(&clock, "numbers_font_style"),
        expected.clock_font
    );
    assert_eq!(
        string_default(&weather, "time_zone"),
        expected.weather_time_zone
    );

    let font_enum = string_enum(&clock, "numbers_font_style");
    for mapped in expected.translated_font_styles {
        assert!(
            font_enum.contains(mapped),
            "remapped weight {mapped:?} is not in the manifest font enum"
        );
    }
}
