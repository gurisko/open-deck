//! Saving the setting a widget waits for hands its tile back from the setup card.

use std::collections::BTreeMap;

use bmc_widget_manifest::ParamValue;

use super::{Fixture, fixture_with_setup_card};
use crate::compositor::WidgetInstanceKey;
use crate::scene::{WidgetId, WidgetPlacement, WidgetPosition, WidgetSize};
use crate::scene_controller::{WidgetEdit, WidgetSettings};
use crate::test_support::manifest::{param_key, string_param};
use crate::widget::setup_card::SETUP_CARD_UID;

const ORIGIN: WidgetPosition = WidgetPosition { row: 0, col: 0 };

fn small(location: Option<&str>) -> WidgetEdit {
    WidgetEdit {
        position: ORIGIN,
        placement: WidgetPlacement::from(WidgetSize::Small),
        settings: WidgetSettings {
            params: location.map(|location| {
                BTreeMap::from([
                    (
                        "label".to_owned(),
                        Ok(ParamValue::String("label".to_owned())),
                    ),
                    (
                        "location".to_owned(),
                        Ok(ParamValue::String(location.to_owned())),
                    ),
                ])
            }),
            credential_bindings: None,
        },
    }
}

async fn placed_waiting_for_a_location() -> (tempfile::TempDir, Fixture, WidgetId) {
    let (temp, fixture) =
        fixture_with_setup_card([(param_key("location"), string_param(""))]).await;
    fixture.coordinator.allow_setup_cards();
    let widget_id = fixture
        .scenes
        .add_widget(fixture.scene_id, fixture.widget_uid, small(None))
        .await
        .expect("BUG: a small widget fits an empty scene");
    (temp, fixture, widget_id)
}

#[tokio::test]
async fn a_widget_placed_without_its_setting_shows_the_setup_card() {
    let (_temp, fixture, widget_id) = placed_waiting_for_a_location().await;

    assert_eq!(
        fixture.coordinator.running_program(widget_id).await,
        Some(SETUP_CARD_UID)
    );
    fixture.coordinator.shutdown_widget_manager().await;
}

#[tokio::test]
async fn saving_the_setting_brings_the_widget_back() {
    let (_temp, fixture, widget_id) = placed_waiting_for_a_location().await;

    fixture
        .scenes
        .update_widget(fixture.scene_id, widget_id, small(Some("Prague")))
        .await
        .expect("BUG: a filled location saves");

    assert_eq!(
        fixture.coordinator.running_program(widget_id).await,
        Some(fixture.widget_uid)
    );
    fixture.coordinator.shutdown_widget_manager().await;
}

#[tokio::test]
async fn the_widget_brought_back_starts_on_the_saved_setting() {
    let (_temp, fixture, widget_id) = placed_waiting_for_a_location().await;

    fixture
        .scenes
        .update_widget(fixture.scene_id, widget_id, small(Some("Prague")))
        .await
        .expect("BUG: a filled location saves");

    let params = fixture
        .compositor
        .retained_params(WidgetInstanceKey::new(widget_id.as_uuid()))
        .expect("BUG: the tile is registered");
    assert_eq!(
        params.get("location"),
        Some(&serde_json::Value::from("Prague"))
    );
    fixture.coordinator.shutdown_widget_manager().await;
}
