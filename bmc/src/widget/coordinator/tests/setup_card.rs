//! A widget waiting for a setting gives its tile to the setup card,
//! once the device's own setup is done.

use super::*;
use crate::test_support::SLEEPING_WIDGET;
use crate::test_support::manifest::{param_key, string_param, write_manifest};
use crate::widget::setup_card::SETUP_CARD_UID;

/// A coordinator over a package declaring `location` with `default`,
/// beside a system setup card, and a full screen scene of the package's widget.
async fn coordinator_with_card(
    default: &str,
) -> (
    tempfile::TempDir,
    Coordinator,
    Arc<crate::compositor::testing::RecordingCompositor>,
    Scene,
) {
    let temp = tempfile::tempdir().expect("BUG: test tempdir");
    let packages = temp.path().join("packages");
    let widget_dir = packages.join("widget-package");
    std::fs::create_dir_all(&widget_dir).expect("BUG: create widget directory");
    let mut manifest = package_manifest("1.0.0");
    manifest
        .params
        .insert(param_key("location"), string_param(default));
    write_manifest(&widget_dir, &manifest);
    crate::test_support::write_executable(&widget_dir.join("widget"), SLEEPING_WIDGET);

    let system = temp.path().join("system");
    let card_dir = system.join("setup-card");
    std::fs::create_dir_all(&card_dir).expect("BUG: create card directory");
    write_manifest(
        &card_dir,
        &crate::test_support::manifest::widget_manifest(
            SETUP_CARD_UID,
            "1.0.0".parse().expect("BUG: semver"),
            1280,
            480,
        ),
    );
    crate::test_support::write_executable(&card_dir.join("widget"), SLEEPING_WIDGET);

    let manager = WidgetManager::init_with_system(vec![packages], vec![system], false).await;
    let registry = manager.registry();
    let compositor = Arc::new(crate::compositor::testing::RecordingCompositor::default());
    let secret_store = Arc::new(RwLock::new(
        SecretStoreHandle::init(&temp.path().join("config.json")).await,
    ));
    let coordinator = Coordinator::new(
        manager,
        Arc::clone(&compositor) as Arc<dyn Compositor>,
        Some("test-display".to_owned()),
        registry,
        bmc100_capabilities(),
        secret_store,
        Arc::new(crate::uploads::UploadStore::new(
            PathBuf::from("/nonexistent/uploads"),
            crate::uploads::UPLOADS_BUDGET_BYTES,
        )),
    );
    let scene = Scene::fullscreen(WIDGET_UID, BTreeMap::new());
    (temp, coordinator, compositor, scene)
}

fn only_widget(scene: &Scene) -> &Widget {
    scene.widgets.values().next().expect("BUG: one widget")
}

async fn running_uid(coordinator: &Coordinator, widget: &Widget) -> Option<uuid::Uuid> {
    coordinator.running_program(widget.id).await
}

#[tokio::test]
async fn a_widget_waiting_for_a_setting_runs_the_setup_card_in_its_tile() {
    let (temp, coordinator, _compositor, scene) = coordinator_with_card("").await;
    let config = config_with_scene(&temp, scene.clone()).await;
    coordinator.allow_setup_cards();

    coordinator
        .spawn_configured_scene_widgets(&config, scene.id)
        .await;

    assert_eq!(
        running_uid(&coordinator, only_widget(&scene)).await,
        Some(SETUP_CARD_UID)
    );
    coordinator.widget_manager.shutdown().await;
}

#[tokio::test]
async fn the_setup_card_links_to_the_widget_it_stands_in_for() {
    let (temp, coordinator, compositor, scene) = coordinator_with_card("").await;
    let config = config_with_scene(&temp, scene.clone()).await;
    coordinator.allow_setup_cards();

    coordinator
        .spawn_configured_scene_widgets(&config, scene.id)
        .await;

    let widget = only_widget(&scene);
    let params = compositor
        .retained_params(WidgetInstanceKey::new(widget.id.as_uuid()))
        .expect("BUG: the tile is registered");
    assert_eq!(
        params.get("link_path"),
        Some(&serde_json::Value::from(format!("/w/{}", widget.id)))
    );
    coordinator.widget_manager.shutdown().await;
}

#[tokio::test]
async fn before_the_devices_own_setup_is_done_the_widget_runs_itself() {
    let (temp, coordinator, _compositor, scene) = coordinator_with_card("").await;
    let config = config_with_scene(&temp, scene.clone()).await;

    coordinator
        .spawn_configured_scene_widgets(&config, scene.id)
        .await;

    assert_eq!(
        running_uid(&coordinator, only_widget(&scene)).await,
        Some(WIDGET_UID)
    );
    coordinator.widget_manager.shutdown().await;
}

#[tokio::test]
async fn a_widget_whose_defaults_work_never_gives_up_its_tile() {
    let (temp, coordinator, _compositor, scene) = coordinator_with_card("Prague").await;
    let config = config_with_scene(&temp, scene.clone()).await;
    coordinator.allow_setup_cards();

    coordinator
        .spawn_configured_scene_widgets(&config, scene.id)
        .await;

    assert_eq!(
        running_uid(&coordinator, only_widget(&scene)).await,
        Some(WIDGET_UID)
    );
    coordinator.widget_manager.shutdown().await;
}

#[tokio::test]
async fn finishing_the_devices_setup_swaps_the_card_in_for_a_running_widget() {
    let (temp, coordinator, _compositor, scene) = coordinator_with_card("").await;
    let config = config_with_scene(&temp, scene.clone()).await;
    coordinator
        .spawn_configured_scene_widgets(&config, scene.id)
        .await;

    coordinator.show_setup_cards(&config).await;

    assert_eq!(
        running_uid(&coordinator, only_widget(&scene)).await,
        Some(SETUP_CARD_UID)
    );
    coordinator.widget_manager.shutdown().await;
}

#[tokio::test]
async fn the_setup_card_is_sent_no_credentials() {
    let (temp, coordinator, compositor, scene) = coordinator_with_card("").await;
    let config = config_with_scene(&temp, scene.clone()).await;
    coordinator.allow_setup_cards();
    coordinator
        .spawn_configured_scene_widgets(&config, scene.id)
        .await;
    compositor.clear_credential_pushes();

    coordinator
        .refresh_configured_widget_credentials(&config)
        .await;

    assert!(compositor.credential_pushes().is_empty());
    coordinator.widget_manager.shutdown().await;
}

fn card_copy(
    compositor: &crate::compositor::testing::RecordingCompositor,
    widget: &Widget,
) -> Option<serde_json::Value> {
    compositor
        .retained_params(WidgetInstanceKey::new(widget.id.as_uuid()))
        .and_then(|params| params.get("scan_hint").cloned())
}

#[tokio::test]
async fn a_language_change_rewords_the_card_on_screen() {
    let (temp, coordinator, compositor, scene) = coordinator_with_card("").await;
    let config = config_with_scene(&temp, scene.clone()).await;
    coordinator.allow_setup_cards();
    coordinator
        .spawn_configured_scene_widgets(&config, scene.id)
        .await;
    let widget = only_widget(&scene);
    compositor
        .update_widget_params(
            WidgetInstanceKey::new(widget.id.as_uuid()),
            serde_json::Map::new(),
            BTreeMap::new(),
        )
        .expect("BUG: the recording compositor takes params");

    coordinator.refresh_setup_card_copy(&config).await;

    assert_eq!(
        card_copy(&compositor, widget),
        Some(serde_json::Value::from("Scan to set up"))
    );
    coordinator.widget_manager.shutdown().await;
}

#[tokio::test]
async fn a_widget_running_itself_is_not_reworded_as_a_card() {
    let (temp, coordinator, compositor, scene) = coordinator_with_card("Prague").await;
    let config = config_with_scene(&temp, scene.clone()).await;
    coordinator.allow_setup_cards();
    coordinator
        .spawn_configured_scene_widgets(&config, scene.id)
        .await;

    coordinator.refresh_setup_card_copy(&config).await;

    assert_eq!(card_copy(&compositor, only_widget(&scene)), None);
    coordinator.widget_manager.shutdown().await;
}

#[tokio::test]
async fn rewording_waits_for_a_save_to_land() {
    let (temp, coordinator, _compositor, scene) = coordinator_with_card("").await;
    let config = config_with_scene(&temp, scene.clone()).await;
    coordinator.allow_setup_cards();
    let saving = coordinator
        .begin_scene_edit()
        .await
        .expect("BUG: nothing holds the scenes");

    let during_the_save = tokio::time::timeout(
        Duration::from_millis(50),
        coordinator.refresh_setup_card_copy(&config),
    )
    .await;
    drop(saving);
    let after_it = tokio::time::timeout(
        Duration::from_secs(5),
        coordinator.refresh_setup_card_copy(&config),
    )
    .await;

    assert_eq!(
        (during_the_save.is_ok(), after_it.is_ok()),
        (false, true),
        "rewording ran through a save, or never ran after it"
    );
}
