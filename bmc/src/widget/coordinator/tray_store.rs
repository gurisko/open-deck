//! The App Store the settings tray opens full screen above the scenes.

use bmc_widget_protocol::{DisplayInfo, ViewportShape, WidgetInitialConfig};
use tracing::{info, warn};
use uuid::{Uuid, uuid};

use super::{Coordinator, RetainedWidgetStop, platform_to_protocol_display};
use crate::compositor::{WidgetConnectionMode, WidgetInstanceKey, WidgetRegistration};
use crate::widget::manager::{ManagerMode, WidgetLaunch};

/// The package the tray's Store tile opens.
pub(crate) const TRAY_STORE_PACKAGE: &str = "widget-app-store";

/// The tray's App Store: one instance outside the scenes,
/// under a fixed id so the storage it keeps outlives a restart.
pub(crate) const TRAY_STORE_ID: Uuid = uuid!("782781c5-d528-43c2-a42c-92ad75e4917e");

fn tray_store_key() -> WidgetInstanceKey {
    WidgetInstanceKey::new(TRAY_STORE_ID)
}

/// The tray's App Store registered raised, filling `display`.
fn tray_store_registration(display: DisplayInfo) -> WidgetRegistration {
    WidgetRegistration {
        key: tray_store_key(),
        connection_mode: WidgetConnectionMode::Inactive,
        initial_config: WidgetInitialConfig {
            width: display.width,
            height: display.height,
            viewport_shape: ViewportShape::Rectangular,
            display,
            params: serde_json::Map::new(),
            credentials: serde_json::Map::new(),
            credential_secrets: bmc_widget_protocol::CredentialSecrets::default(),
            files: std::collections::BTreeMap::new(),
            token: format!("{TRAY_STORE_ID}-tray"),
            raised: true,
        },
    }
}

impl Coordinator {
    /// Tell the settings tray whether the App Store is installed, so its tile can open it.
    pub(crate) fn report_tray_store(&self) {
        let available = self
            .widget_registry
            .installed_by_package(TRAY_STORE_PACKAGE)
            .is_some();
        if let Err(error) = self.compositor.set_store_available(available) {
            warn!(%error, "failed to tell the tray whether the App Store is installed");
        }
    }

    /// Start the tray's App Store, which the compositor raises above the scenes
    /// once its first frame is up. Nothing happens while it runs already.
    pub(crate) async fn open_tray_store(&self) {
        let _turn = self.tray_store.lock().await;
        let Some(installed) = self
            .widget_registry
            .installed_by_package(TRAY_STORE_PACKAGE)
        else {
            warn!("the tray asked for the App Store, but it is not installed");
            return;
        };
        let Some(wayland_display) = self.wayland_display.clone() else {
            warn!("compositor not started, cannot open the App Store");
            return;
        };
        let key = tray_store_key();
        let Ok(permit) = self
            .widget_manager
            .prepare_start(&key.to_string(), ManagerMode::Running)
            .await
        else {
            info!("the App Store is open already, or widgets are paused");
            return;
        };
        let display = platform_to_protocol_display(self.hardware_capabilities.display);
        let registered = match self
            .compositor
            .enqueue_register_widget(tray_store_registration(display))
        {
            Ok(receipt) => receipt.wait().await,
            Err(error) => Err(error),
        };
        let activated = match registered {
            Ok(()) => match self.compositor.enqueue_activate_widget(key) {
                Ok(receipt) => receipt.wait().await,
                Err(error) => Err(error),
            },
            Err(error) => Err(error),
        };
        if let Err(error) = activated {
            warn!(%error, "failed to register the App Store with the compositor");
            return;
        }
        let launch = WidgetLaunch::new(
            TRAY_STORE_ID.into(),
            TRAY_STORE_ID,
            installed.manifest.uid,
            wayland_display,
        );
        let start = self
            .widget_manager
            .enqueue_spawn_widget(launch, installed.identity.clone(), permit)
            .await;
        if let Err(error) = start.join().await {
            warn!(%error, "failed to start the App Store");
            self.stop_tray_store().await;
        }
    }

    /// Stop the tray's App Store, which shows the scene it covered again.
    pub(crate) async fn close_tray_store(&self) {
        let _turn = self.tray_store.lock().await;
        self.stop_tray_store().await;
    }

    /// Close the tray's App Store when its package is gone or changed,
    /// so the tray reopens what is installed now.
    pub(crate) async fn refresh_tray_store(&self) {
        self.report_tray_store();
        let _turn = self.tray_store.lock().await;
        let running = self
            .widget_manager
            .snapshot()
            .await
            .widgets
            .into_iter()
            .find(|managed| managed.launch.config_key.instance_id == TRAY_STORE_ID);
        let Some(running) = running else {
            return;
        };
        let current = self
            .widget_registry
            .installed_by_package(TRAY_STORE_PACKAGE);
        if current.is_none_or(|installed| installed.identity != running.identity) {
            self.stop_tray_store().await;
        }
    }

    async fn stop_tray_store(&self) {
        self.enqueue_widget_stop(tray_store_key(), RetainedWidgetStop::Unregister)
            .await
            .wait()
            .await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn registration() -> WidgetRegistration {
        tray_store_registration(DisplayInfo::BMC100)
    }

    #[test]
    fn the_tray_store_is_registered_raised() {
        assert!(registration().initial_config.raised);
    }

    #[test]
    fn the_tray_store_fills_the_display() {
        let config = registration().initial_config;
        assert_eq!(
            (config.width, config.height),
            (DisplayInfo::BMC100.width, DisplayInfo::BMC100.height)
        );
    }

    #[test]
    fn the_tray_store_keeps_its_storage_under_one_id() {
        assert_eq!(registration().key, WidgetInstanceKey::new(TRAY_STORE_ID));
    }
}
