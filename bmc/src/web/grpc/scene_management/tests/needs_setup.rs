//! A scene names each widget still waiting for a required setting,
//! which the web app opens next.

use super::get_scenes;
use super::params_version::{Fixture, add_small_widget, fixture, fixture_with};
use crate::test_support::manifest::{param_key, string_param};
use bmc_grpc::web;

/// The one widget on the fixture's own scene.
fn the_added_widget<'a>(
    fixture: &Fixture,
    response: &'a web::GetScenesResponse,
) -> &'a web::Widget {
    let scene = response
        .scenes
        .iter()
        .find(|scene| scene.id == fixture.scene_id.to_string())
        .expect("BUG: the fixture's scene is listed");
    let Some(web::scene::Kind::Combined(combined)) = &scene.kind else {
        panic!("BUG: the fixture scene is combined");
    };
    let [widget] = combined.widgets.as_slice() else {
        panic!("BUG: one widget was added");
    };
    widget
}

#[tokio::test]
async fn a_widget_added_with_an_empty_required_setting_needs_setup() {
    let (_temp, fixture) = fixture_with([(param_key("location"), string_param(""))]).await;
    add_small_widget(&fixture, "label").await;

    let response = get_scenes(&fixture.service)
        .await
        .expect("BUG: get scenes must succeed")
        .body;

    assert!(the_added_widget(&fixture, &response).needs_setup);
    fixture.coordinator.shutdown_widget_manager().await;
}

#[tokio::test]
async fn a_widget_whose_defaults_work_needs_no_setup() {
    let (_temp, fixture) = fixture().await;
    add_small_widget(&fixture, "label").await;

    let response = get_scenes(&fixture.service)
        .await
        .expect("BUG: get scenes must succeed")
        .body;

    assert!(!the_added_widget(&fixture, &response).needs_setup);
    fixture.coordinator.shutdown_widget_manager().await;
}
