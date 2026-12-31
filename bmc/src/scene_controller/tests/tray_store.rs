use super::{WIDGET_VERSION, fixture, fixture_seeded};
use crate::compositor::{Size, WidgetConnectionMode, WidgetInstanceKey};
use crate::widget::coordinator::TRAY_STORE_ID;
use crate::widget::install_confirm::Requester;

const STORE_UID: uuid::Uuid = uuid::uuid!("5e1f0c2a-4b7d-4e8a-9c3f-2d6b8a1e7f40");

fn write_store(root: &std::path::Path) {
    let dir = root.join("lib/bmc-widgets/app-store");
    std::fs::create_dir_all(&dir).expect("BUG: create the App Store's dir");
    let mut manifest =
        crate::test_support::manifest::widget_manifest(STORE_UID, WIDGET_VERSION, 1280, 480);
    manifest.name = "App Store".into();
    crate::test_support::manifest::write_manifest(&dir, &manifest);
    crate::test_support::write_executable(
        &dir.join("widget"),
        crate::test_support::SLEEPING_WIDGET,
    );
}

fn tray_key() -> WidgetInstanceKey {
    WidgetInstanceKey::new(TRAY_STORE_ID)
}

#[tokio::test(start_paused = true)]
async fn the_tray_store_asks_as_the_installed_app_store() {
    let (_temp, fixture) = fixture_seeded([], write_store).await;

    let requester = fixture.scenes.requester(&TRAY_STORE_ID.to_string()).await;

    assert_eq!(
        requester,
        Some(Requester {
            uid: STORE_UID,
            name: "App Store".to_owned()
        })
    );
    fixture.coordinator.shutdown_widget_manager().await;
}

#[tokio::test(start_paused = true)]
async fn the_tray_store_has_no_requester_while_the_app_store_is_not_installed() {
    let (_temp, fixture) = fixture().await;

    let requester = fixture.scenes.requester(&TRAY_STORE_ID.to_string()).await;

    assert_eq!(requester, None);
    fixture.coordinator.shutdown_widget_manager().await;
}

#[tokio::test(start_paused = true)]
async fn an_opened_tray_store_may_connect() {
    let (_temp, fixture) = fixture_seeded([], write_store).await;

    fixture.scenes.open_tray_store().await;

    assert_eq!(
        fixture.compositor.retained_mode(tray_key()),
        Some(WidgetConnectionMode::Accepting)
    );
    fixture.coordinator.shutdown_widget_manager().await;
}

#[tokio::test(start_paused = true)]
async fn an_opened_tray_store_fills_the_display() {
    let (_temp, fixture) = fixture_seeded([], write_store).await;

    fixture.scenes.open_tray_store().await;

    assert_eq!(
        fixture.compositor.retained_size(tray_key()),
        Some(Size {
            width: 1280,
            height: 480
        })
    );
    fixture.coordinator.shutdown_widget_manager().await;
}

#[tokio::test(start_paused = true)]
async fn a_closed_tray_store_is_unregistered() {
    let (_temp, fixture) = fixture_seeded([], write_store).await;
    fixture.scenes.open_tray_store().await;

    fixture.scenes.close_tray_store().await;

    assert_eq!(fixture.compositor.retained_mode(tray_key()), None);
    fixture.coordinator.shutdown_widget_manager().await;
}

#[tokio::test(start_paused = true)]
async fn nothing_opens_while_the_app_store_is_not_installed() {
    let (_temp, fixture) = fixture().await;

    fixture.scenes.open_tray_store().await;

    assert_eq!(fixture.compositor.retained_mode(tray_key()), None);
    fixture.coordinator.shutdown_widget_manager().await;
}

#[tokio::test(start_paused = true)]
async fn the_tray_hears_the_app_store_is_installed() {
    let (_temp, fixture) = fixture_seeded([], write_store).await;

    fixture.coordinator.report_tray_store();

    assert_eq!(
        *fixture
            .compositor
            .store_available
            .lock()
            .expect("BUG: store availability lock must not be poisoned"),
        [true]
    );
    fixture.coordinator.shutdown_widget_manager().await;
}
