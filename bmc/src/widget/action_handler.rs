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

//! Routes widget action requests to hardware controllers.
//!
use std::collections::BTreeSet;
use std::str::FromStr;
use std::sync::Arc;

use bmc_intl::Translations;
use bmc_net::JoinCancelled;
use bmc_upgrade::firmware::FirmwareIndex;
use bmc_widget_protocol::ActionPayload;
use tokio::sync::{broadcast, mpsc, watch};
use tokio::task::JoinHandle;
use tokio::time::sleep_until;
use tracing::{info, warn};

use super::coordinator::TRAY_STORE_ID;
use super::led_state::LedSceneManager;
use super::store::WidgetStore;
use crate::backlight::MIN_BRIGHTNESS_PCT;
use crate::compositor::{
    ActiveScene, Compositor, DeclineReason, SettingUpdate, SettingsCommand, WidgetAction,
    WidgetReply,
};
use crate::config::LanguageSave;
use crate::initial_setup::{InitialSetup, JoinSource, OnScreenSetup, WifiJoins};
use crate::led_coordinator::LedCoordinatorHandle;
use crate::manager::BmcManager;
use crate::manager::BmcState;
use crate::sound::{SoundController, Sounds};
use crate::system_manager::SystemManager;
use crate::system_upgrade::SystemUpgradeState;

/// Compositor-facing channels the action handler owns for its lifetime.
pub(crate) struct CompositorIo {
    pub action_rx: mpsc::UnboundedReceiver<WidgetAction>,
    pub settings_rx: mpsc::UnboundedReceiver<SettingsCommand>,
    pub active_scene_rx: watch::Receiver<Option<ActiveScene>>,
    pub connected_widgets_rx: watch::Receiver<BTreeSet<crate::compositor::InstanceId>>,
    pub status_tx: mpsc::UnboundedSender<WidgetReply>,
    pub night_mode_active_rx: watch::Receiver<bool>,
    pub upgrade_state_rx: watch::Receiver<Option<SystemUpgradeState>>,
}

/// Spawn a task that receives widget actions from the compositor and
/// dispatches them to the appropriate hardware controller.
///
/// Sound playback runs on a dedicated task — `play_sound` blocks until
/// the clip ends, and we don't want that to stall LED processing.
#[expect(
    clippy::too_many_arguments,
    reason = "the handler collects independent subsystem handles; bundling them \
              into a wrapper struct just to satisfy the lint would hurt clarity"
)]
pub(crate) fn spawn_action_handler<T, U, F>(
    io: CompositorIo,
    sound_controller: SoundController,
    led_coordinator: LedCoordinatorHandle,
    initial_widget_scene_map: crate::config::WidgetSceneMap,
    mut scenes_rx: broadcast::Receiver<crate::config::WidgetSceneMap>,
    system_manager: SystemManager<U>,
    manager: std::sync::Arc<T>,
    initial_setup: InitialSetup<T, F>,
    compositor: std::sync::Arc<dyn Compositor>,
    store: Box<dyn WidgetStore>,
) where
    T: BmcManager,
    U: crate::backlight::DisplayBacklightDriver,
    F: FirmwareIndex,
{
    let CompositorIo {
        mut action_rx,
        mut settings_rx,
        mut active_scene_rx,
        mut connected_widgets_rx,
        status_tx,
        night_mode_active_rx,
        upgrade_state_rx,
    } = io;

    // Unbounded so a StopSound is never dropped under backpressure — the
    // sound manager drains fast (it only cancels and spawns), so it can't grow.
    let (sound_tx, sound_rx) = mpsc::unbounded_channel();
    spawn_sound_manager(sound_rx, sound_controller);

    tokio::spawn(async move {
        let mut led = LedSceneManager::new(led_coordinator, status_tx);
        led.on_config_snapshot(initial_widget_scene_map);

        // Seed from the compositor's current state (latest-value watches).
        let initial_scene = active_scene_rx.borrow_and_update().clone();
        if let Some(scene) = initial_scene {
            led.on_scene_changed(scene.scene_id);
        }
        let initial_connected = connected_widgets_rx.borrow_and_update().clone();
        led.reconcile_connected(&initial_connected);

        loop {
            let deadline = led.active_deadline();
            let expiry = async move {
                match deadline {
                    Some(d) => sleep_until(d).await,
                    None => std::future::pending::<()>().await,
                }
            };

            tokio::select! {
                biased;

                () = expiry => {
                    led.on_active_expiry();
                }
                action = action_rx.recv() => {
                    let Some(action) = action else {
                        break;
                    };
                    dispatch_widget_action(action, &sound_tx, &mut led, store.as_ref());
                }
                cmd = settings_rx.recv() => {
                    let Some(cmd) = cmd else {
                        break;
                    };
                    dispatch_settings_command(
                        cmd,
                        &system_manager,
                        &manager,
                        &initial_setup,
                        &night_mode_active_rx,
                        &upgrade_state_rx,
                        &compositor,
                        store.as_ref(),
                    )
                    .await;
                }
                changed = active_scene_rx.changed() => {
                    if changed.is_err() {
                        break;
                    }
                    let active = active_scene_rx.borrow_and_update().clone();
                    match active {
                        Some(scene) => led.on_scene_changed(scene.scene_id),
                        None => led.on_active_scene_cleared(),
                    }
                }
                changed = connected_widgets_rx.changed() => {
                    if changed.is_err() {
                        break;
                    }
                    let connected = connected_widgets_rx.borrow_and_update().clone();
                    led.reconcile_connected(&connected);
                }
                snapshot = scenes_rx.recv() => {
                    match snapshot {
                        Ok(snapshot) => led.on_config_snapshot(snapshot),
                        Err(broadcast::error::RecvError::Lagged(n)) => {
                            warn!(skipped = n, "action handler scenes_change receiver lagged");
                        }
                        Err(broadcast::error::RecvError::Closed) => break,
                    }
                }
            }
        }
        info!("action handler shutting down — channel closed");
    });
}

/// Starts joining the saved network `ssid` with its saved password, for the tray,
/// which shows the join on its Network page and hears from `compositor` of one that fails.
/// `None` when the device has not saved it, or cannot start the join:
/// outside Operational, where the setup owns the radio, or while the on-screen setup is open.
async fn join_saved_wifi<T: BmcManager>(
    manager: &T,
    joins: &WifiJoins<T>,
    on_screen: &OnScreenSetup,
    compositor: &Arc<dyn Compositor>,
    ssid: &str,
) -> Option<JoinHandle<anyhow::Result<()>>> {
    let joining = start_saved_join(manager, joins, on_screen, ssid).await;
    let Some(joining) = joining else {
        report_join_failed(&**compositor, ssid);
        return None;
    };
    let compositor = Arc::clone(compositor);
    let ssid = ssid.to_owned();
    Some(tokio::spawn(async move {
        let joined = joining
            .await
            .unwrap_or_else(|e| Err(anyhow::anyhow!("the Wi-Fi join task failed: {e}")));
        // A join stopped or replaced on purpose did not fail.
        if let Err(err) = &joined
            && JoinCancelled::of(err).is_none()
        {
            report_join_failed(&*compositor, &ssid);
        }
        joined
    }))
}

async fn start_saved_join<T: BmcManager>(
    manager: &T,
    joins: &WifiJoins<T>,
    on_screen: &OnScreenSetup,
    ssid: &str,
) -> Option<JoinHandle<anyhow::Result<()>>> {
    let network = manager.network_manager();
    let state = network.provisioning().device_state().await;
    if state != BmcState::Operational {
        warn!(
            ?state,
            "settings overlay join_wifi refused outside Operational"
        );
        return None;
    }
    if on_screen.is_open() {
        warn!("settings overlay join_wifi refused while the on-screen setup is open");
        return None;
    }
    let Some(wifi) = network.wifi() else {
        warn!("settings overlay join_wifi: no WiFi on this platform");
        return None;
    };
    let config = match wifi.saved_network_config(ssid).await {
        Ok(Some(config)) => config,
        Ok(None) => {
            warn!(%ssid, "settings overlay join_wifi: the network is not saved");
            return None;
        }
        Err(e) => {
            warn!(%ssid, "settings overlay join_wifi cannot read the network: {e:#}");
            return None;
        }
    };
    joins
        .join(config, JoinSource::Tray)
        .inspect_err(|e| warn!(%ssid, "settings overlay join_wifi refused: {e}"))
        .ok()
}

fn report_join_failed(compositor: &dyn Compositor, ssid: &str) {
    if let Err(e) = compositor.broadcast_wifi_join_failed(ssid) {
        warn!("broadcast_wifi_join_failed failed: {e}");
    }
}

/// Reboots the device unless an upgrade blocks it, telling the tray why one did not happen.
async fn restart(
    manager: &impl BmcManager,
    upgrade_state_rx: &watch::Receiver<Option<SystemUpgradeState>>,
    compositor: &dyn Compositor,
) {
    let blocked = upgrade_state_rx
        .borrow()
        .as_ref()
        .is_some_and(SystemUpgradeState::blocks_restart);
    if blocked {
        info!("settings overlay restart declined: upgrade in progress");
        if let Err(e) = compositor.broadcast_restart_declined(DeclineReason::UpgradeInProgress) {
            warn!("broadcast_restart_declined failed: {e}");
        }
    } else if let Err(e) = manager.reboot().await {
        // Never leave the overlay hanging in its pending state: a
        // failed reboot call must surface as a decline.
        warn!("settings overlay restart failed: {e:#}");
        if let Err(e) = compositor.broadcast_restart_declined(DeclineReason::RestartFailed) {
            warn!("broadcast_restart_declined failed: {e}");
        }
    }
}

/// Dispatch a settings command to the appropriate system handle.
///
/// `SystemManager::set_brightness` persists config AND notifies the
/// physical-backlight loop; a bare `set_config_brightness` would update
/// config without changing the actual backlight. Clamp to the product minimum.
///
/// When night mode is active the tray shows the night brightness, so a write
/// must persist to the night config via `set_night_mode_brightness`; otherwise
/// it persists to the day config via `set_brightness`. The same day/night split
/// applies to volume via `set_sound_volume_night_mode` / `set_sound_volume`.
#[expect(
    clippy::too_many_arguments,
    reason = "each tray command needs a different subsystem handle, as the handler's own spawn does"
)]
async fn dispatch_settings_command<T, U, F>(
    cmd: SettingsCommand,
    system_manager: &SystemManager<U>,
    manager: &std::sync::Arc<T>,
    initial_setup: &InitialSetup<T, F>,
    night_mode_active_rx: &watch::Receiver<bool>,
    upgrade_state_rx: &watch::Receiver<Option<SystemUpgradeState>>,
    compositor: &std::sync::Arc<dyn Compositor>,
    store: &dyn WidgetStore,
) where
    T: BmcManager,
    U: crate::backlight::DisplayBacklightDriver,
    F: FirmwareIndex,
{
    match cmd {
        SettingsCommand::OpenStore => store.open_tray(),
        SettingsCommand::CloseStore => store.close_tray(),
        SettingsCommand::SetBrightness(value) => {
            let v = value.clamp(MIN_BRIGHTNESS_PCT, 100);
            let result = if *night_mode_active_rx.borrow() {
                system_manager.set_night_mode_brightness(v).await
            } else {
                system_manager.set_brightness(v).await
            };
            if let Err(e) = result {
                warn!("settings overlay set_brightness failed: {e}");
            }
        }
        SettingsCommand::SetVolume(value) => {
            let v = value.min(100);
            let result = if *night_mode_active_rx.borrow() {
                system_manager.set_sound_volume_night_mode(v).await
            } else {
                system_manager.set_sound_volume(v).await
            };
            if let Err(e) = result {
                warn!("settings overlay set_volume failed: {e}");
            }
        }
        SettingsCommand::ToggleNightMode => {
            if let Err(e) = system_manager.toggle_night_mode().await {
                warn!("settings overlay toggle_night_mode failed: {e}");
            }
        }
        SettingsCommand::Restart => restart(&**manager, upgrade_state_rx, &**compositor).await,
        SettingsCommand::ReconfigureWifi => {
            initial_setup
                .reconfigure_wifi(compositor.wifi_setup_offers_staying_on())
                .await;
        }
        SettingsCommand::ForgetWifi(ssid) => {
            // Not awaited: a forget waits for any join under way, and the tray's other commands should not.
            drop(initial_setup.wifi_joins().forget(ssid));
        }
        SettingsCommand::JoinWifi(ssid) => {
            join_saved_wifi(
                &**manager,
                &initial_setup.wifi_joins(),
                initial_setup.on_screen_setup(),
                compositor,
                &ssid,
            )
            .await;
        }
        SettingsCommand::StopWifiJoin => {
            if initial_setup.wifi_joins().stop().is_none() {
                info!("settings overlay stop_wifi_join: no join under way");
            }
        }
        SettingsCommand::RetryWifiNow => initial_setup.wifi_activity().request_retry_now(),
        SettingsCommand::StopWifiHotspot => {
            drop(initial_setup.stop_hotspot(compositor.wifi_setup_offers_staying_on()));
        }
        SettingsCommand::SetLanguage(tag) => {
            set_language(system_manager, compositor, &Translations::shared(), &tag).await;
        }
    }
}

/// Sets the language an overlay asked for, if its display offers it.
async fn set_language<U: crate::backlight::DisplayBacklightDriver>(
    system_manager: &SystemManager<U>,
    compositor: &std::sync::Arc<dyn Compositor>,
    translations: &Translations,
    tag: &str,
) {
    let offered = crate::i18n::offered_by(&**compositor, translations).unwrap_or_default();
    let changed = if let Some(language) = crate::i18n::offered(&offered, tag) {
        match system_manager.set_language(language).await {
            Ok(LanguageSave::Saved) => true,
            Ok(LanguageSave::AlreadyInEffect) => false,
            Err(e) => {
                warn!("overlay set_language failed: {e:#}");
                false
            }
        }
    } else {
        warn!(
            tag,
            "overlay asked for a language this device does not offer"
        );
        false
    };
    // A request that changes nothing is answered with the language in effect,
    // so the overlay that asked stops showing its choice as current.
    if !changed {
        let language = SettingUpdate::Language(crate::i18n::listed(
            &offered,
            system_manager.language().await,
        ));
        if let Err(e) = compositor.broadcast_setting(language) {
            warn!("answering overlay set_language failed: {e}");
        }
    }
}

/// Take the widget `instance_id` off the screen it was raised over.
/// Only the tray's App Store is ever raised.
fn close_raised(instance_id: &str, store: &dyn WidgetStore) {
    if instance_id == TRAY_STORE_ID.to_string() {
        store.close_tray();
    } else {
        warn!(widget = %instance_id, "only the tray's App Store is raised; ignoring close");
    }
}

/// Route a single widget action to the sound channel or the LED manager.
fn dispatch_widget_action(
    action: WidgetAction,
    sound_tx: &mpsc::UnboundedSender<SoundCommand>,
    led: &mut LedSceneManager,
    store: &dyn WidgetStore,
) {
    info!(widget = %action.instance_id, "handling widget action");
    match action.payload {
        ActionPayload::PlaySound { sound } => send_sound(sound_tx, SoundCommand::Play(sound)),
        ActionPayload::StopSound {} => send_sound(sound_tx, SoundCommand::Stop),
        ActionPayload::LedTemporary {
            request_id,
            effect,
            color,
            period_ms,
            duration_ms,
            scope,
        } => led.on_temporary(
            action.instance_id,
            request_id,
            effect,
            color,
            period_ms,
            duration_ms,
            scope,
        ),
        ActionPayload::LedEndless {
            request_id,
            effect,
            color,
            period_ms,
            scope,
        } => led.on_endless(
            action.instance_id,
            request_id,
            effect,
            color,
            period_ms,
            scope,
        ),
        ActionPayload::StopLed { request_id } => led.on_stop(&action.instance_id, request_id),
        ActionPayload::ListInstallableWidgets {} => store.list(action.instance_id),
        ActionPayload::InstallWidget {
            request_id,
            package,
        } => store.install(action.instance_id, request_id, package),
        ActionPayload::InstallWidgetFile {
            request_id,
            package,
        } => store.install_file(action.instance_id, request_id, package),
        ActionPayload::UninstallWidget {
            request_id,
            package,
        } => store.uninstall(action.instance_id, request_id, package),
        ActionPayload::UpdateWidgets {
            request_id,
            packages,
        } => store.update(action.instance_id, request_id, packages),
        ActionPayload::Close {} => close_raised(&action.instance_id, store),
    }
}

enum SoundCommand {
    Play(String),
    Stop,
}

/// Forward a sound command to the sound manager task, logging if the task is
/// gone. The channel is unbounded, so this never drops under load — only a
/// dead manager (closed channel) can fail.
fn send_sound(tx: &mpsc::UnboundedSender<SoundCommand>, cmd: SoundCommand) {
    if tx.send(cmd).is_err() {
        warn!("sound manager gone; dropping sound command");
    }
}

/// Separate task that owns the cancellation token and serializes sound playback.
/// PlaySound cancels any in-progress sound before starting the new one.
/// StopSound cancels without starting a replacement.
fn spawn_sound_manager(mut rx: mpsc::UnboundedReceiver<SoundCommand>, controller: SoundController) {
    tokio::spawn(async move {
        let mut active_token: Option<tokio_util::sync::CancellationToken> = None;

        while let Some(cmd) = rx.recv().await {
            // Cancel any in-progress sound
            if let Some(token) = active_token.take() {
                token.cancel();
            }

            if let SoundCommand::Play(sound_name) = cmd {
                let Ok(sound) = Sounds::from_str(&sound_name) else {
                    warn!(sound = %sound_name, "unknown sound requested by widget");
                    continue;
                };
                let token = tokio_util::sync::CancellationToken::new();
                active_token = Some(token.clone());
                let controller = controller.clone();
                tokio::spawn(async move {
                    if let Err(e) = controller.play_sound(sound, token).await {
                        warn!(error = %e, "failed to play sound for widget action");
                    }
                });
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;

    use bmc_intl::{Language, packs};
    use bmc_net::mock::MockNetworkManager;
    use bmc_shared_time::time::Timezone;
    use tokio::sync::{Mutex, RwLock};

    use super::*;
    use crate::compositor::InstanceId;
    use crate::compositor::testing::RecordingCompositor;
    use crate::config::{ConfigDefaults, ConfigHandle};
    use crate::i18n::Offer;
    use crate::initial_setup::{InitSetupState, JoinLock, OnScreenSetup, StateService, WifiJoins};
    use crate::system_manager::ScreenRequest;
    use crate::test_support::{StubBacklightDriver, StubManager};

    /// A Deck that saved Office, with the setup screens' feed and the compositor the tray hears from.
    struct Deck {
        manager: Arc<StubManager>,
        joins: WifiJoins<StubManager>,
        progress: StateService,
        recording: Arc<RecordingCompositor>,
        compositor: Arc<dyn Compositor>,
    }

    impl Deck {
        fn office_saved() -> Self {
            Self::office_saved_on(MockNetworkManager::default(), false)
        }

        fn office_saved_on(network: MockNetworkManager, another_joins: bool) -> Self {
            let manager = Arc::new(StubManager::with_network(
                network.with_saved_station("Office"),
            ));
            let progress = StateService::new();
            let joins = WifiJoins::new(
                manager.clone(),
                JoinLock::new(Arc::new(AtomicBool::new(another_joins))),
                progress.clone(),
                OnScreenSetup::default(),
            );
            let recording = Arc::new(RecordingCompositor::default());
            Self {
                manager,
                joins,
                progress,
                compositor: recording.clone(),
                recording,
            }
        }

        /// Joins `ssid` as the tray asks, waiting for the outcome of a join that starts.
        async fn join(&self, ssid: &str, on_screen: &OnScreenSetup) -> Option<anyhow::Result<()>> {
            let joining = join_saved_wifi(
                &*self.manager,
                &self.joins,
                on_screen,
                &self.compositor,
                ssid,
            )
            .await?;
            Some(joining.await.expect("BUG: the join does not panic"))
        }

        fn join_failures(&self) -> Vec<String> {
            self.recording
                .wifi_join_failures
                .lock()
                .expect("BUG: Wi-Fi join failure lock must not be poisoned")
                .clone()
        }
    }

    /// Counts the times the tray's App Store was asked to close.
    #[derive(Default)]
    struct ClosingStore(std::sync::atomic::AtomicUsize);

    impl WidgetStore for ClosingStore {
        fn list(&self, _: InstanceId) {}
        fn install(&self, _: InstanceId, _: u32, _: String) {}
        fn install_file(&self, _: InstanceId, _: u32, _: bmc_widget_protocol::PackageFile) {}
        fn uninstall(&self, _: InstanceId, _: u32, _: String) {}
        fn update(&self, _: InstanceId, _: u32, _: Vec<String>) {}
        fn open_tray(&self) {}
        fn close_tray(&self) {
            self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    }

    #[test]
    fn the_tray_store_asking_to_close_is_closed() {
        let store = ClosingStore::default();

        close_raised(&TRAY_STORE_ID.to_string(), &store);

        assert_eq!(store.0.into_inner(), 1);
    }

    #[test]
    fn a_widget_in_a_scene_cannot_close_the_tray_store() {
        let store = ClosingStore::default();

        close_raised(&uuid::Uuid::new_v4().to_string(), &store);

        assert_eq!(store.0.into_inner(), 0);
    }

    #[tokio::test]
    async fn a_saved_network_is_joined() {
        let deck = Deck::office_saved();

        let joined = deck.join("Office", &OnScreenSetup::default()).await;

        assert!(matches!(joined, Some(Ok(()))), "{joined:?}");
    }

    #[tokio::test]
    async fn a_tray_join_tells_the_setup_screens_nothing() {
        let deck = Deck::office_saved();
        let feed = deck.progress.subscribe();

        deck.join("Office", &OnScreenSetup::default()).await;

        assert_eq!(*feed.borrow(), None::<InitSetupState>);
    }

    #[tokio::test]
    async fn a_tray_join_that_succeeds_reports_no_failure() {
        let deck = Deck::office_saved();

        deck.join("Office", &OnScreenSetup::default()).await;

        assert!(
            deck.join_failures().is_empty(),
            "{:?}",
            deck.join_failures()
        );
    }

    #[tokio::test]
    async fn a_tray_join_that_fails_is_reported_to_the_tray() {
        let deck = Deck::office_saved_on(MockNetworkManager::default().with_failing_join(), false);

        deck.join("Office", &OnScreenSetup::default()).await;

        assert_eq!(deck.join_failures(), ["Office"]);
    }

    #[tokio::test]
    async fn a_tray_join_that_fails_tells_the_setup_screens_nothing() {
        let deck = Deck::office_saved_on(MockNetworkManager::default().with_failing_join(), false);
        let feed = deck.progress.subscribe();

        deck.join("Office", &OnScreenSetup::default()).await;

        assert_eq!(*feed.borrow(), None::<InitSetupState>);
    }

    #[tokio::test]
    async fn a_network_that_is_not_saved_is_not_joined() {
        let deck = Deck::office_saved();

        assert!(deck.join("Cafe", &OnScreenSetup::default()).await.is_none());
    }

    #[tokio::test]
    async fn a_network_that_is_not_saved_is_reported_to_the_tray() {
        let deck = Deck::office_saved();

        deck.join("Cafe", &OnScreenSetup::default()).await;

        assert_eq!(deck.join_failures(), ["Cafe"]);
    }

    #[tokio::test]
    async fn a_device_still_in_its_setup_joins_nothing() {
        let deck = Deck::office_saved_on(MockNetworkManager::with_provisioning(false, true), false);

        assert!(
            deck.join("Office", &OnScreenSetup::default())
                .await
                .is_none()
        );
    }

    #[tokio::test]
    async fn a_join_refused_while_another_runs_is_reported_to_the_tray() {
        let deck = Deck::office_saved_on(MockNetworkManager::default(), true);

        deck.join("Office", &OnScreenSetup::default()).await;

        assert_eq!(deck.join_failures(), ["Office"]);
    }

    #[tokio::test]
    async fn a_join_refused_while_another_runs_tells_the_setup_screens_nothing() {
        let deck = Deck::office_saved_on(MockNetworkManager::default(), true);
        let feed = deck.progress.subscribe();

        deck.join("Office", &OnScreenSetup::default()).await;

        assert_eq!(*feed.borrow(), None::<InitSetupState>);
    }

    #[tokio::test]
    async fn a_tray_join_stopped_reports_no_failure() {
        let gate = Arc::new(tokio::sync::Notify::new());
        let deck = Deck::office_saved_on(MockNetworkManager::default().with_join_gate(gate), false);
        let joining = join_saved_wifi(
            &*deck.manager,
            &deck.joins,
            &OnScreenSetup::default(),
            &deck.compositor,
            "Office",
        )
        .await
        .expect("BUG: the saved network's join starts");

        deck.joins.stop();
        let joined = joining.await.expect("BUG: the join does not panic");

        assert!(joined.is_err(), "a stopped join is no success");
        assert!(
            deck.join_failures().is_empty(),
            "{:?}",
            deck.join_failures()
        );
    }

    #[tokio::test]
    async fn an_open_on_screen_setup_joins_nothing() {
        let deck = Deck::office_saved();

        assert!(
            deck.join("Office", &OnScreenSetup::opened_on("Home"))
                .await
                .is_none()
        );
    }

    /// The device's language and display after an overlay asked for `tag`.
    async fn after_asking(
        setting: Language,
        offer: Offer,
        tag: &str,
    ) -> (Language, Arc<RecordingCompositor>) {
        let dir = tempfile::tempdir().expect("BUG: a temporary directory");
        let (mut config, _) = ConfigHandle::init(
            dir.path().join("config.json"),
            ConfigDefaults::for_tests(bmc_platform::Product::Bmc100),
        )
        .await;
        config.set_language(setting);
        let config = Arc::new(RwLock::new(config));
        let manager = Arc::new(StubManager::default());
        let system_manager = SystemManager::init(
            config.clone(),
            watch::channel(Timezone::default()).1,
            Arc::new(Mutex::new(StubBacklightDriver)),
            SoundController::new(config, dir.path().join("sounds")),
            watch::channel(crate::led::LedState::Enabled).0,
            manager,
            watch::channel(ScreenRequest::Wake).0,
            watch::channel(None).1,
            watch::channel(false).1,
        )
        .await;
        let display = Arc::new(RecordingCompositor::with_offer(offer));
        let compositor: Arc<dyn Compositor> = display.clone();
        let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let (translations, report) = Translations::load(&[packs::profile_root(&repository)]);
        assert!(report.is_clean(), "{report}");

        set_language(&system_manager, &compositor, &translations, tag).await;
        (system_manager.language().await, display)
    }

    fn cs() -> Language {
        Language::parse("cs").expect("BUG: `cs` is a tag")
    }

    #[tokio::test]
    async fn an_overlay_sets_only_a_language_its_display_offers() {
        let listing_czech = Offer::parse("cs");
        for (offer, tag, language, why) in [
            (listing_czech.clone(), "cs", cs(), "cs is on the list"),
            (listing_czech, "zh", Language::EN_GB, "zh is off the list"),
            (Offer::Nothing, "en-US", Language::EN_GB, "no list"),
        ] {
            let (set, _) = after_asking(Language::EN_GB, offer, tag).await;
            assert_eq!(set, language, "{why}");
        }
    }

    #[tokio::test]
    async fn a_refused_overlay_is_not_told_a_language_held_back() {
        let listing_czech = Offer::parse("cs");
        let (_, display) = after_asking(Language::ZH, listing_czech, "kw").await;
        display
            .wait_for_setting(&SettingUpdate::Language(None))
            .await;
    }
}
