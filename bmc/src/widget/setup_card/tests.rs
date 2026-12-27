use std::collections::BTreeMap;

use bmc_widget_manifest::{Manifest, ParamKind, ParamValue, ProgramEntry};
use serde_json::Value;

use super::{CARD_PARAMS, card_params, needs_setup};
use crate::scene::{Scene, Widget};
use crate::test_support::manifest::{integer_param, param_key, string_param, widget_manifest};

const UID: uuid::Uuid = uuid::Uuid::from_u128(0x1234);

fn manifest_with_location(default: &str) -> Manifest {
    let mut manifest = widget_manifest(UID, "1.0.0".parse().expect("BUG: semver"), 317, 238);
    manifest
        .params
        .insert(param_key("location"), string_param(default));
    manifest.params.insert(param_key("units"), integer_param(1));
    manifest
}

fn widget_with(params: &[(&str, ParamValue)]) -> Widget {
    let params = params
        .iter()
        .map(|(key, value)| (param_key(key), value.clone()))
        .collect::<BTreeMap<_, _>>();
    Scene::fullscreen(UID, params)
        .widgets
        .into_values()
        .next()
        .expect("BUG: a full screen scene holds its widget")
}

#[test]
fn an_empty_required_setting_needs_setup() {
    let widget = widget_with(&[("location", ParamValue::String(String::new()))]);
    assert!(needs_setup(&widget, &manifest_with_location("")));
}

#[test]
fn a_required_setting_left_at_an_empty_default_needs_setup() {
    assert!(needs_setup(&widget_with(&[]), &manifest_with_location("")));
}

#[test]
fn a_filled_setting_needs_no_setup() {
    let widget = widget_with(&[("location", ParamValue::String("Prague".to_owned()))]);
    assert!(!needs_setup(&widget, &manifest_with_location("")));
}

#[test]
fn defaults_that_work_need_no_setup() {
    assert!(!needs_setup(
        &widget_with(&[]),
        &manifest_with_location("Prague")
    ));
}

#[test]
fn a_value_out_of_range_needs_no_setup() {
    let widget = widget_with(&[
        ("location", ParamValue::String("Prague".to_owned())),
        ("units", ParamValue::Integer(-40)),
    ]);
    let mut manifest = manifest_with_location("");
    let mut units = integer_param(1);
    if let ParamKind::Integer(integer) = &mut units.kind {
        integer.min = Some(1);
        integer.max = Some(2);
    }
    manifest.params.insert(param_key("units"), units);
    assert!(!needs_setup(&widget, &manifest));
}

#[test]
fn a_widget_still_owed_a_migration_is_not_judged() {
    let mut manifest = manifest_with_location("");
    manifest.programs.params_migrator = Some(ProgramEntry {
        path: "bin/migrate".into(),
        protocol: 0,
    });
    let mut widget = widget_with(&[("location", ParamValue::String(String::new()))]);
    widget.params_version = Some("0.9.0".parse().expect("BUG: semver"));
    assert!(!needs_setup(&widget, &manifest));
}

#[test]
fn the_card_links_to_the_widget_and_names_it() {
    let widget = widget_with(&[]);
    let mut manifest = manifest_with_location("");
    manifest.name = "Weather".to_owned();
    let params = card_params(
        &widget,
        &manifest,
        &bmc_intl::shared_formatter(bmc_intl::Language::EN),
    );
    assert_eq!(
        (params.get("widget_name"), params.get("link_path")),
        (
            Some(&Value::from("Weather")),
            Some(&Value::from(format!("/w/{}", widget.id))),
        )
    );
}

#[test]
fn the_card_carries_its_copy_in_english_by_default() {
    let params = card_params(
        &widget_with(&[]),
        &manifest_with_location(""),
        &bmc_intl::shared_formatter(bmc_intl::Language::EN),
    );
    let copy: Vec<_> = [
        "scan_hint",
        "scan_hint_compact",
        "network_hint",
        "offline_hint",
    ]
    .into_iter()
    .map(|key| params.get(key).and_then(Value::as_str))
    .collect();
    assert_eq!(
        copy,
        [
            Some("Scan to set up"),
            Some("Scan on the Deck's Wi-Fi"),
            Some("Use a phone on the same Wi-Fi"),
            Some("Connect the Deck to Wi-Fi first"),
        ]
    );
}

#[test]
fn the_card_is_handed_every_param_it_declares() {
    let params = card_params(
        &widget_with(&[]),
        &manifest_with_location(""),
        &bmc_intl::shared_formatter(bmc_intl::Language::EN),
    );
    let mut handed: Vec<&str> = params.keys().map(String::as_str).collect();
    handed.sort_unstable();
    let mut declared = CARD_PARAMS.to_vec();
    declared.sort_unstable();
    assert_eq!(handed, declared);
}
