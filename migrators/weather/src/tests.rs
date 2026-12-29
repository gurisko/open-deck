use serde_json::{Value, json};

use super::run;

fn migrate(params_version: Option<&str>, params: &Value) -> Value {
    let input = json!({
        "params_version": params_version,
        "widget_version": "0.2.0",
        "width": 638,
        "height": 238,
        "viewport_shape": "rectangular",
        "display": {"width": 1280, "height": 480, "shape": "rectangular", "dpi": 1},
        "params": params,
    });
    let mut output = Vec::new();
    run(input.to_string().as_bytes(), &mut output).expect("BUG: a protocol-0 input migrates");
    serde_json::from_slice(&output).expect("BUG: the overlay is JSON")
}

#[test]
fn a_widget_that_relied_on_the_old_default_keeps_prague() {
    assert_eq!(
        migrate(Some("0.1.0"), &json!({"units": "metric"})),
        json!({"location": "Prague"})
    );
}

#[test]
fn a_widget_never_stamped_keeps_prague() {
    assert_eq!(migrate(None, &json!({})), json!({"location": "Prague"}));
}

#[test]
fn a_location_the_owner_chose_is_left_alone() {
    assert_eq!(
        migrate(Some("0.1.0"), &json!({"location": "Brno"})),
        json!({})
    );
}

#[test]
fn a_location_left_empty_on_purpose_stays_empty() {
    assert_eq!(migrate(None, &json!({"location": ""})), json!({}));
}

#[test]
fn a_widget_added_since_the_default_emptied_is_left_to_be_set_up() {
    assert_eq!(migrate(Some("0.2.0"), &json!({})), json!({}));
}
