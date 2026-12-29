// Copyright (C) 2025  Braiins Systems s.r.o.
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

use crate::system_upgrade::SystemUpgradeService;
use crate::wifi_setup::SetupJoin;
use crate::wifi_status::WifiActivity;
use crate::{
    BmcManager,
    compositor::{Compositor, DeviceInfoCommand},
    config::ConfigHandle,
    manager::{BmcState, InitialSetupError, WifiNetworkConfig},
};
use bmc_net::{JoinCancel, JoinCancelled, JoinCanceller, JoinStop};
use bmc_shared_time::time::{DateLayout, TimeSystem, Timezone};
use bmc_shared_utils::{
    number_format::NumberStyle, temperature::TemperatureUnit, unit_system::UnitSystem,
};
use bmc_upgrade::firmware::FirmwareIndex;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use thiserror::Error;
use tokio::{
    sync::{
        Notify, RwLock,
        mpsc::UnboundedReceiver,
        oneshot,
        watch::{self, Receiver},
    },
    task::JoinHandle,
};
use tracing::{error, info, warn};

const REBOOT_SLEEP_DURATION: Duration = Duration::from_secs(10);

/// How often a join waiting for the guard checks it again.
const READINESS_POLL: Duration = Duration::from_millis(250);

#[derive(Clone, Debug)]
pub(crate) struct StateService {
    sender: Arc<watch::Sender<Option<InitSetupState>>>,
}
impl StateService {
    pub(crate) fn new() -> Self {
        let (sender, _) = watch::channel(None);

        Self {
            sender: Arc::new(sender),
        }
    }

    fn notify(&self, value: InitSetupState) {
        let value = Some(value);

        self.sender.send_if_modified(|current| {
            if *current != value {
                *current = value;
                return true;
            }
            false
        });
    }

    pub(crate) fn subscribe(&self) -> Receiver<Option<InitSetupState>> {
        self.sender.subscribe()
    }
}

#[derive(Debug)]
pub(crate) struct InitialSetup<T: BmcManager, F: FirmwareIndex> {
    manager: Arc<T>,
    in_progress: Arc<AtomicBool>,
    joins: JoinLock,
    state_service: StateService,
    on_screen: OnScreenSetup,
    config_handle: Arc<RwLock<ConfigHandle>>,
    system_upgrade_service: SystemUpgradeService<F, T>,
    wifi_activity: Arc<WifiActivity>,
}

// By hand: a derive would require the manager and the firmware index
// to be `Clone`, where only the handles to them are cloned.
impl<T: BmcManager, F: FirmwareIndex> Clone for InitialSetup<T, F> {
    fn clone(&self) -> Self {
        Self {
            manager: Arc::clone(&self.manager),
            in_progress: Arc::clone(&self.in_progress),
            joins: self.joins.clone(),
            state_service: self.state_service.clone(),
            on_screen: self.on_screen.clone(),
            config_handle: Arc::clone(&self.config_handle),
            system_upgrade_service: self.system_upgrade_service.clone(),
            wifi_activity: Arc::clone(&self.wifi_activity),
        }
    }
}

impl<T: BmcManager, F: FirmwareIndex> InitialSetup<T, F> {
    pub(crate) fn new(
        manager: Arc<T>,
        in_progress: Arc<AtomicBool>,
        config_handle: Arc<RwLock<ConfigHandle>>,
        system_upgrade_service: SystemUpgradeService<F, T>,
    ) -> Self {
        Self {
            manager,
            joins: JoinLock::new(Arc::clone(&in_progress)),
            in_progress,
            state_service: StateService::new(),
            on_screen: OnScreenSetup::default(),
            config_handle,
            system_upgrade_service,
            wifi_activity: Arc::default(),
        }
    }

    pub(crate) fn wifi_activity(&self) -> Arc<WifiActivity> {
        Arc::clone(&self.wifi_activity)
    }

    pub(crate) fn config_handle(&self) -> Arc<RwLock<ConfigHandle>> {
        self.config_handle.clone()
    }

    pub(crate) fn in_progress(&self) -> bool {
        self.in_progress.load(Ordering::Acquire)
    }

    /// Starts a setup's join on its own task.
    /// One asked for on the screen replaces a join under way, which hands over once undone.
    pub(crate) fn connect_to_wifi(
        &self,
        config: WifiNetworkConfig,
        setup: SetupJoin,
        source: JoinSource,
    ) -> Result<(), WifiSetupError> {
        let joining = self
            .joins
            .join_for(&config.ssid, source)
            .ok_or(WifiSetupError::InProgress)?;

        let state_service = self.state_service.clone();
        let on_screen = self.on_screen.clone();
        let manager = self.manager.clone();

        tokio::task::spawn(async move {
            let Some(guard) = joining.guard().await else {
                info!(ssid = %config.ssid, "Wi-Fi join replaced before it began");
                return;
            };
            state_service.notify(InitSetupState::SwitchingUplink {
                uplink: Uplink::Wifi {
                    ssid: config.ssid.clone(),
                },
            });

            let cancel = guard.cancel();
            match setup {
                SetupJoin::Reconfiguration => {
                    Self::handle_wifi_reconfig(manager, config, cancel, &state_service).await;
                }
                SetupJoin::First => {
                    Self::handle_wifi_initial_setup(
                        manager,
                        config,
                        cancel,
                        &state_service,
                        &on_screen,
                    )
                    .await;
                }
                SetupJoin::WhileConnected => {
                    Self::handle_join_while_connected(
                        manager,
                        config,
                        cancel,
                        &state_service,
                        &on_screen,
                    )
                    .await;
                }
            }

            drop(guard);
        });

        Ok(())
    }

    /// A join that fails from the on-screen list leaves the list up, with no setup access point.
    async fn handle_wifi_initial_setup(
        manager: Arc<T>,
        config: WifiNetworkConfig,
        cancel: JoinCancel,
        state_service: &StateService,
        on_screen: &OnScreenSetup,
    ) {
        let network = manager.network_manager();
        let Some(wifi) = network.wifi() else {
            warn!("WiFi initial setup not supported");
            state_service.notify(InitSetupState::UnexpectedError { restarting: false });
            return;
        };
        match wifi.wifi_initial_setup(config, cancel).await {
            Ok(()) => {
                state_service.notify(InitSetupState::WifiConnectionSuccess);
                info!("WiFi initial setup completed successfully");
            }
            Err(InitialSetupError::NotSupported) => {
                warn!("WiFi initial setup not supported");
                state_service.notify(InitSetupState::UnexpectedError { restarting: false });
            }
            Err(InitialSetupError::UnexpectedFailure(err)) => {
                warn!(
                    error = %err,
                    "Unexpected failure during WiFi initial setup, rebooting device"
                );
                Self::notify_failure_and_reboot(manager, state_service).await;
            }
            // The join replacing this one takes the setup on from here.
            Err(InitialSetupError::Cancelled(JoinStop::Switch)) => {
                info!("WiFi initial setup join replaced by another");
            }
            Err(InitialSetupError::Cancelled(JoinStop::Stop)) => {
                info!("WiFi initial setup join stopped");
                state_service.notify(InitSetupState::JoinStopped);
                if on_screen.is_open() {
                    return;
                }
                if let Err(err) = wifi.revert_to_initial_setup().await {
                    warn!(error = %err, "Failed to revert to initial setup");
                    Self::notify_failure_and_reboot(manager, state_service).await;
                }
            }
            Err(InitialSetupError::WifiConnectionFailure(err)) => {
                warn!(error = %err, "Failed to connect to WiFi");
                state_service.notify(InitSetupState::WifiConnectionFailed);
                if on_screen.is_open() {
                    return;
                }

                // Revert wifi settings
                if let Err(err) = wifi.revert_to_initial_setup().await {
                    warn!(error = %err, "Failed to revert to initial setup");
                    Self::notify_failure_and_reboot(manager, state_service).await;
                }
            }
        }
    }

    async fn handle_wifi_reconfig(
        manager: Arc<T>,
        config: WifiNetworkConfig,
        cancel: JoinCancel,
        state_service: &StateService,
    ) {
        // For reconfiguration, we connect and then exit reconfig mode (return to Operational)
        let ssid = config.ssid.clone();
        let network = manager.network_manager();
        let Some(wifi) = network.wifi() else {
            warn!("WiFi reconfiguration not supported");
            state_service.notify(InitSetupState::UnexpectedError { restarting: false });
            return;
        };
        match wifi
            .wifi_save_and_connect(config.ssid, config.password, config.encryption, cancel)
            .await
        {
            Ok(()) => {
                info!(ssid = %ssid, "WiFi reconfiguration connection successful");
                // Exit reconfiguration mode (disables captive portal, removes flag)
                if let Err(err) = wifi.exit_wifi_reconfiguration().await {
                    warn!(error = %err, "Failed to exit wifi reconfiguration mode");
                    state_service.notify(InitSetupState::UnexpectedError { restarting: false });
                    return;
                }
                state_service.notify(InitSetupState::WifiReconfigSuccess);
                info!("WiFi reconfiguration completed successfully");
            }
            Err(err) if JoinCancelled::of(&err) == Some(JoinStop::Switch) => {
                info!(ssid = %ssid, "WiFi reconfiguration join replaced by another");
            }
            Err(err) => {
                if JoinCancelled::of(&err).is_some() {
                    info!(ssid = %ssid, "WiFi reconfiguration join stopped");
                    state_service.notify(InitSetupState::JoinStopped);
                } else {
                    warn!(error = %err, ssid = %ssid, "Failed to connect to WiFi during reconfiguration");
                    state_service.notify(InitSetupState::WifiConnectionFailed);
                }

                // Re-enable AP so user can try again
                if let Err(err) = wifi.enter_wifi_reconfiguration().await {
                    warn!(error = %err, "Failed to re-enable WiFi AP after failed connection");
                }
            }
        }
    }

    /// A failed join leaves the on-screen setup open on the network the driver put back.
    async fn handle_join_while_connected(
        manager: Arc<T>,
        config: WifiNetworkConfig,
        cancel: JoinCancel,
        state_service: &StateService,
        on_screen: &OnScreenSetup,
    ) {
        let ssid = config.ssid.clone();
        let network = manager.network_manager();
        let Some(wifi) = network.wifi() else {
            warn!("Wi-Fi join while connected not supported");
            state_service.notify(InitSetupState::UnexpectedError { restarting: false });
            return;
        };
        match wifi
            .wifi_save_and_connect(config.ssid, config.password, config.encryption, cancel)
            .await
        {
            Ok(()) => {
                info!(ssid = %ssid, "Joined another Wi-Fi network from the on-screen setup");
                on_screen.close();
                state_service.notify(InitSetupState::WifiReconfigSuccess);
            }
            Err(err) if JoinCancelled::of(&err) == Some(JoinStop::Switch) => {
                info!(ssid = %ssid, "Wi-Fi join from the on-screen setup replaced by another");
            }
            Err(err) if JoinCancelled::of(&err) == Some(JoinStop::Stop) => {
                info!(ssid = %ssid, "Wi-Fi join from the on-screen setup stopped");
                state_service.notify(InitSetupState::JoinStopped);
            }
            Err(err) => {
                warn!(
                    error = %format_args!("{err:#}"),
                    ssid = %ssid,
                    "Failed to join Wi-Fi from the on-screen setup"
                );
                state_service.notify(InitSetupState::WifiConnectionFailed);
            }
        }
    }

    async fn notify_failure_and_reboot(manager: Arc<T>, state_service: &StateService) {
        state_service.notify(InitSetupState::UnexpectedError { restarting: true });
        tokio::time::sleep(REBOOT_SLEEP_DURATION).await;
        _ = manager.reboot().await;
    }

    pub(crate) fn subscribe(&self) -> Receiver<Option<InitSetupState>> {
        self.state_service.subscribe()
    }

    pub(crate) fn on_screen_setup(&self) -> &OnScreenSetup {
        &self.on_screen
    }

    /// Opens the Wi-Fi setup on the screen, with no setup access point, where it can:
    /// a board with only Wi-Fi, set up or at its first setup, whose screen lists networks
    /// (`list_offered`). A connected device stays on its network meanwhile.
    /// One already open stays open while that still holds, and closes otherwise.
    /// Returns false where the caller should start the setup access point instead.
    pub(crate) async fn start_on_screen_setup(&self, list_offered: bool) -> bool {
        let Some(on_screen) = self.on_screen_for_setup(list_offered).await else {
            self.on_screen.close();
            return false;
        };
        if self.on_screen.open(on_screen.clone()) {
            info!(?on_screen, "Setting up Wi-Fi on the screen");
        }
        true
    }

    /// What an on-screen setup would stay on, `None` where the device cannot have one.
    async fn on_screen_for_setup(&self, list_offered: bool) -> Option<OnScreen> {
        if !list_offered || !crate::wifi_autojoin::wifi_only(&*self.manager) {
            return None;
        }
        let network = self.manager.network_manager();
        match network.provisioning().device_state().await {
            BmcState::Operational => Some(
                crate::wifi_status::connected_station(network.wifi()?)
                    .await
                    .map_or(OnScreen::Offline, OnScreen::StayingOn),
            ),
            BmcState::FactoryDefault => Some(OnScreen::Offline),
            BmcState::SetupPending | BmcState::WifiReconfiguration | BmcState::Unsupported => None,
        }
    }

    /// Opens the Wi-Fi setup on the screen where it can,
    /// and otherwise through the setup access point.
    pub(crate) async fn open_wifi_setup(
        &self,
        list_offered: bool,
    ) -> Result<(), InitialSetupError> {
        if self.start_on_screen_setup(list_offered).await {
            return Ok(());
        }
        match self.manager.network_manager().wifi() {
            Some(wifi) => wifi.enter_wifi_reconfiguration().await,
            None => Err(InitialSetupError::NotSupported),
        }
    }

    /// Opens a first boot's setup on the screen, before any screen can say it lists networks:
    /// [`keep_setup_reachable`] raises the setup access point if none comes to show it.
    /// Returns whether it opened.
    pub(crate) async fn open_first_setup(&self) -> bool {
        if !self.start_on_screen_setup(true).await {
            return false;
        }
        // Seeded from the flags, as if the access point every first boot used to raise were up.
        self.manager
            .network_manager()
            .provisioning()
            .publish_setup_ap_active(false);
        true
    }

    /// Readies the radio to scan and join as a station, with no setup access point on it.
    pub(crate) async fn ready_station(&self) {
        let Some(wifi) = self.manager.network_manager().wifi() else {
            return;
        };
        if let Err(err) = wifi.stop_wifi_ap().await {
            warn!(error = %format_args!("{err:#}"), "Cannot take the setup access point down");
        }
        if let Err(err) = wifi.set_wifi_enabled(true).await {
            warn!(error = %format_args!("{err:#}"), "Cannot turn the Wi-Fi radio on");
        }
    }

    /// Leaves the on-screen setup for the setup access point,
    /// which takes a connected device off its network.
    /// Waits for a join under way to end first: one that succeeded after the access point came up
    /// would leave the device in its setup. Refused outside the on-screen setup,
    /// also where that join ended it.
    /// Returns whether the access point came up.
    pub(crate) async fn start_access_point(&self) -> bool {
        if !self.on_screen.is_open() {
            info!("Setup access point refused: the on-screen setup is not open");
            return false;
        }
        if self.joins.busy() {
            info!("Starting the setup access point once the Wi-Fi join under way ends");
        }
        let _joins_wait = self.joins.wait().await;
        if !self.on_screen.is_open() {
            info!("Setup access point refused: the on-screen setup ended during a join");
            return false;
        }
        let Some(wifi) = self.manager.network_manager().wifi() else {
            warn!("Setup access point asked for on a device without Wi-Fi");
            return false;
        };
        if let Err(err) = wifi.enter_wifi_reconfiguration().await {
            warn!(error = %err, "Failed to start the setup access point");
            return false;
        }
        // Only once the access point is up, so the screen is not told to close in between,
        // and a failed one leaves the setup on the screen to try again.
        self.on_screen.close();
        true
    }

    /// Gives an offline on-screen setup no screen shows a way out. A first boot gets
    /// the setup access point; a set-up device closes the setup and auto-join keeps on
    /// with the saved networks, for the reason on [`crate::wifi_autojoin::Step::OpenList`].
    async fn settle_unlisted_setup(&self) {
        if let Some(ssid) = self.operational_station().await {
            info!(%ssid, "Back on a network; closing the on-screen Wi-Fi setup no screen lists");
            self.on_screen.close();
            return;
        }
        let state = self
            .manager
            .network_manager()
            .provisioning()
            .device_state()
            .await;
        if state == BmcState::Operational {
            info!(
                "Closing the on-screen Wi-Fi setup no screen lists; the saved networks are still tried"
            );
            self.on_screen.close();
            return;
        }
        info!("No screen lists the Wi-Fi networks; starting the setup access point");
        self.start_access_point().await;
    }

    /// Joins `config` on this task under the guard every join holds, telling the screen nothing.
    /// `None` while another join holds the guard, or once the station is back online.
    /// One that succeeds ends an on-screen setup that stays on another network.
    pub(crate) async fn join_quietly(
        &self,
        config: WifiNetworkConfig,
    ) -> Option<anyhow::Result<()>> {
        let guard = self.joins.join(&config.ssid, JoinSource::Autojoin)?;
        // Read under the guard: a join that ended while auto-join scanned
        // may have brought the station back, and switching now would take it off a working network.
        let network = self.manager.network_manager();
        if matches!(bmc_net::station_ip_address(network).await, Ok(Some(_))) {
            info!(ssid = %config.ssid, "The station is back online; auto-join leaves it be");
            return None;
        }
        let ssid = config.ssid.clone();
        let joined = match self.manager.network_manager().wifi() {
            Some(wifi) => {
                wifi.wifi_save_and_connect(
                    config.ssid,
                    config.password,
                    config.encryption,
                    guard.cancel(),
                )
                .await
            }
            None => Err(anyhow::anyhow!("Wi-Fi is not supported on this device")),
        };
        drop(guard);
        if joined.is_ok() {
            self.on_screen.joined(&ssid);
        }
        Some(joined)
    }

    /// Keeps the on-screen setup open on no network once its station has no address,
    /// so the list marks no network Connected.
    /// Not during a join, which takes the station off its network on purpose.
    pub(crate) fn station_lost_its_address(&self) {
        if self.in_progress() {
            return;
        }
        if self.on_screen.lost_station() {
            info!("The station lost its address; the on-screen Wi-Fi setup stays on no network");
        }
    }

    /// The network an operational device's station is on with an address.
    async fn operational_station(&self) -> Option<String> {
        let network = self.manager.network_manager();
        if network.provisioning().device_state().await != BmcState::Operational {
            return None;
        }
        crate::wifi_status::connected_station(network.wifi()?).await
    }

    /// Ends an on-screen setup opened offline once the station is back online,
    /// and puts one whose station lost its address back on the network it is on.
    /// Not during a join, whose own outcome settles the setup:
    /// it holds the join guard while it looks, so none starts in between.
    pub(crate) async fn station_online(&self) {
        if !self.on_screen.is_offline() {
            return;
        }
        let Some(_no_join) = SetupInProgress::new(&self.in_progress) else {
            return;
        };
        let Some(ssid) = self.operational_station().await else {
            return;
        };
        if self.on_screen.back_online(&ssid) {
            info!(%ssid, "Back online; the on-screen Wi-Fi setup follows");
        }
    }

    pub(crate) fn wifi_joins(&self) -> WifiJoins<T> {
        WifiJoins::new(
            self.manager.clone(),
            self.joins.clone(),
            self.state_service.clone(),
            self.on_screen.clone(),
        )
    }

    pub(crate) fn join_lock(&self) -> JoinLock {
        self.joins.clone()
    }

    /// Leaves the setup hotspot for the saved networks on its own task, under the join guard,
    /// then has auto-join try them at once.
    /// A device still on no network goes back to the on-screen setup where the screen
    /// lists networks (`list_offered`), which closes again once auto-join joins a network.
    /// Refused while a join runs: a join from the hotspot takes it down itself,
    /// and brings it back when it fails.
    pub(crate) fn stop_hotspot(&self, list_offered: bool) -> Option<JoinHandle<()>> {
        self.leave_hotspot(AfterHotspot::List { list_offered })
    }

    /// Ends the Wi-Fi setup with its hotspot up: leaves the hotspot as [`Self::stop_hotspot`] does,
    /// but opens no on-screen setup on a device still offline,
    /// leaving auto-join to open it again after another offline stretch.
    pub(crate) fn close_hotspot_setup(&self) -> Option<JoinHandle<()>> {
        self.leave_hotspot(AfterHotspot::Nothing)
    }

    fn leave_hotspot(&self, after: AfterHotspot) -> Option<JoinHandle<()>> {
        let Some(held) = SetupInProgress::new(&self.in_progress) else {
            warn!("Stopping the setup hotspot refused: a Wi-Fi join is under way");
            return None;
        };
        let setup = self.clone();
        Some(tokio::spawn(async move {
            let left = if let Some(wifi) = setup.manager.network_manager().wifi() {
                crate::wifi_status::leave_hotspot(wifi).await
            } else {
                warn!("Stopping the setup hotspot asked for on a device without Wi-Fi");
                false
            };
            match after {
                AfterHotspot::List { list_offered } => {
                    if left && setup.operational_station().await.is_none() {
                        setup.start_on_screen_setup(list_offered).await;
                    }
                }
                AfterHotspot::Nothing => setup.on_screen.close(),
            }
            // First, so the join auto-join starts finds the guard free.
            drop(held);
            if left {
                setup.wifi_activity.request_retry_now();
            }
        }))
    }

    /// As [`Self::open_wifi_setup`], skipped while a join is under way,
    /// whose outcome would leave either setup stale,
    /// and holding the join guard until the setup access point is up.
    pub(crate) async fn reconfigure_wifi(&self, list_offered: bool) {
        let Some(_joins_wait) = SetupInProgress::new(&self.in_progress) else {
            warn!("Wi-Fi reconfiguration skipped: a Wi-Fi join is under way");
            return;
        };
        if let Err(err) = self.open_wifi_setup(list_offered).await {
            warn!(error = %err, "Failed to start the Wi-Fi reconfiguration");
        }
    }

    async fn apply_device_settings(
        &self,
        config: DeviceSetupConfig,
    ) -> Result<(), DeviceSetupError> {
        let timezone = config.timezone;

        // NOTE: wait for the lock, never try_write: some task may be holding
        // the read lock at this moment and try_write would fail against it.
        let mut config_guard = self.config_handle.write().await;

        self.manager
            .set_timezone(timezone.clone())
            .await
            .map_err(DeviceSetupError::SetTimezone)?;

        info!(timezone = %timezone, "Device timezone configured");

        if config.system_password.is_some() {
            self.manager
                .set_password(config.system_password)
                .await
                .map_err(|error| DeviceSetupError::SetPassword(anyhow::Error::new(error)))?;

            info!("Device system password configured");
        }

        config_guard.set_date_format(config.date_format);
        config_guard.set_number_format(config.number_format);
        config_guard.set_time_system(config.time_system);
        config_guard.set_temperature_unit(config.temperature_unit);
        config_guard.set_unit_system(config.unit_system);
        config_guard
            .save()
            .await
            .map_err(DeviceSetupError::SyncConfigData)?;

        info!(
            date_format = ?config.date_format,
            number_format = ?config.number_format,
            time_system = ?config.time_system,
            temperature_unit = ?config.temperature_unit,
            unit_system = ?config.unit_system,
            "Device configuration saved"
        );

        Ok(())
    }

    async fn enable_autoupgrade(&self) -> Result<(), DeviceSetupError> {
        // NOTE: wait for the lock, never try_write: some task may be holding
        // the read lock at this moment and try_write would fail against it.
        let mut config_guard = self.config_handle.write().await;
        let previous = config_guard.autoupgrade();
        let autoupgrade_config = self
            .system_upgrade_service
            .create_autoupgrade_config(true)
            .map_err(DeviceSetupError::EnableAutoUpgrade)?;
        config_guard.set_autoupgrade(autoupgrade_config);
        if let Err(err) = config_guard.save().await {
            config_guard.set_autoupgrade(previous);
            return Err(DeviceSetupError::SyncConfigData(err));
        }
        Ok(())
    }

    /// Finish setup once the device has advanced to Operational: schedule
    /// auto-upgrade, notify listeners, and kick off the first upgrade check.
    async fn finalize_setup(&self) {
        // The device already left SetupPending, so erroring out here would fail
        // a setup no client can retry; the saved config lets the next boot's
        // autoupgrade_init recover the schedule.
        if let Err(err) = self.system_upgrade_service.apply_autoupgrade(true).await {
            warn!(
                ?err,
                "Failed to schedule automatic upgrade checks; deferring to the next boot"
            );
        }

        self.state_service
            .notify(InitSetupState::DeviceSetupSuccess);

        // A fresh device should not wait up to two hours for its first check;
        // the setup flow ending implies the device is up and attended.
        self.system_upgrade_service.autoupgrade_check_now();
    }

    pub(crate) async fn setup_device(
        &self,
        config: DeviceSetupConfig,
    ) -> Result<(), DeviceSetupError> {
        self.apply_device_settings(config).await?;
        self.complete_setup().await?;
        info!("Device setup completed successfully");

        Ok(())
    }

    /// Leave the settings step with the settings the device already has.
    pub(crate) async fn finish_on_device(&self) -> Result<(), FinishOnDeviceError> {
        let state = self
            .manager
            .network_manager()
            .provisioning()
            .device_state()
            .await;
        if !at_settings_step(state) {
            return Err(FinishOnDeviceError::NotAtSettingsStep(state));
        }
        self.complete_setup().await?;
        info!("Device setup completed on the device with its saved settings");

        Ok(())
    }

    async fn complete_setup(&self) -> Result<(), DeviceSetupError> {
        self.enable_autoupgrade().await?;

        self.manager
            .network_manager()
            .provisioning()
            .advance()
            .await
            .map_err(DeviceSetupError::UpdateDeviceState)?;

        self.finalize_setup().await;
        Ok(())
    }

    /// Advance past WiFi setup without connecting, for a device reachable over
    /// ethernet. Errors when ethernet is not connected.
    pub(crate) async fn skip_wifi(&self) -> Result<(), SkipWifiError> {
        if self
            .manager
            .network_manager()
            .ethernet_ipv4()
            .await
            .is_none()
        {
            return Err(SkipWifiError::NoEthernet);
        }
        self.in_progress
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Relaxed)
            .map_err(|_| SkipWifiError::InProgress)?;

        self.state_service.notify(InitSetupState::SwitchingUplink {
            uplink: Uplink::Ethernet,
        });

        let in_progress = self.in_progress.clone();
        let state_service = self.state_service.clone();
        let manager = self.manager.clone();
        tokio::spawn(async move {
            let network = manager.network_manager();
            let stopped = match network.wifi() {
                Some(wifi) => wifi.stop_wifi_ap().await,
                None => Ok(()),
            };
            let advanced = match stopped {
                Ok(()) => network.provisioning().advance().await,
                Err(err) => Err(err),
            };
            match advanced {
                Ok(()) => info!("Skipped WiFi setup; device reachable over ethernet"),
                Err(err) => {
                    error!(?err, "Failed to skip WiFi setup, rebooting device");
                    Self::notify_failure_and_reboot(manager, &state_service).await;
                }
            }
            in_progress.store(false, Ordering::Release);
        });
        Ok(())
    }
}

/// What an open on-screen setup leaves the device on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum OnScreen {
    /// The device stays on this network while the screen sets up another.
    StayingOn(String),
    /// The device is on no network, and no setup access point is up.
    Offline,
    /// The device stayed on a network whose station has since lost its address.
    StationLost,
}

impl OnScreen {
    pub(crate) fn staying_on(&self) -> Option<&str> {
        match self {
            Self::StayingOn(ssid) => Some(ssid),
            Self::Offline | Self::StationLost => None,
        }
    }
}

/// The Wi-Fi setup on the screen without the setup access point, `None` while it is not open.
/// Never persisted: a restart in the middle boots as the device was.
#[derive(Clone, Debug)]
pub(crate) struct OnScreenSetup(Arc<watch::Sender<Option<OnScreen>>>);

impl Default for OnScreenSetup {
    fn default() -> Self {
        Self(Arc::new(watch::channel(None).0))
    }
}

impl OnScreenSetup {
    /// Returns whether it changed.
    fn open(&self, on_screen: OnScreen) -> bool {
        self.0.send_if_modified(|open| {
            let changed = open.as_ref() != Some(&on_screen);
            *open = Some(on_screen);
            changed
        })
    }

    pub(crate) fn close(&self) {
        self.0.send_if_modified(|open| open.take().is_some());
    }

    pub(crate) fn is_open(&self) -> bool {
        self.0.borrow().is_some()
    }

    #[cfg(test)]
    pub(crate) fn staying_on(&self) -> Option<String> {
        self.0
            .borrow()
            .as_ref()
            .and_then(OnScreen::staying_on)
            .map(str::to_owned)
    }

    /// Ends the setup where it stays on another network than `ssid`, the one the station just joined,
    /// and one opened offline, which that join brought online.
    /// One whose station lost its network stays on `ssid` from now on.
    fn joined(&self, ssid: &str) {
        self.0.send_if_modified(|open| match open {
            None => false,
            Some(OnScreen::StayingOn(stays_on)) if stays_on == ssid => false,
            Some(OnScreen::StayingOn(_) | OnScreen::Offline) => {
                *open = None;
                true
            }
            Some(OnScreen::StationLost) => {
                *open = Some(OnScreen::StayingOn(ssid.to_owned()));
                true
            }
        });
    }

    fn is_offline(&self) -> bool {
        matches!(
            *self.0.borrow(),
            Some(OnScreen::Offline | OnScreen::StationLost)
        )
    }

    /// Ends the setup once the device is in `state`, where no on-screen setup runs:
    /// whoever moved it there raised the setup access point or finished the setup.
    pub(crate) fn close_outside(&self, state: BmcState) {
        match state {
            BmcState::Operational | BmcState::FactoryDefault => {}
            BmcState::SetupPending | BmcState::WifiReconfiguration | BmcState::Unsupported => {
                self.close();
            }
        }
    }

    /// Ends the setup where it stays on `ssid`, a network just forgotten.
    fn forgot(&self, ssid: &str) {
        self.0.send_if_modified(|open| {
            let on_it = open.as_ref().and_then(OnScreen::staying_on) == Some(ssid);
            if on_it {
                *open = None;
            }
            on_it
        });
    }

    /// Ends a setup opened offline, and puts one whose station lost its address on `ssid`.
    /// Returns whether it changed.
    fn back_online(&self, ssid: &str) -> bool {
        self.0.send_if_modified(|open| match open {
            Some(OnScreen::Offline) => {
                *open = None;
                true
            }
            Some(OnScreen::StationLost) => {
                *open = Some(OnScreen::StayingOn(ssid.to_owned()));
                true
            }
            Some(OnScreen::StayingOn(_)) | None => false,
        })
    }

    /// Leaves an open setup on no network. Returns whether it stayed on one.
    fn lost_station(&self) -> bool {
        self.0.send_if_modified(|open| {
            let stayed_on = matches!(open, Some(OnScreen::StayingOn(_)));
            if stayed_on {
                *open = Some(OnScreen::StationLost);
            }
            stayed_on
        })
    }

    pub(crate) fn subscribe(&self) -> Receiver<Option<OnScreen>> {
        self.0.subscribe()
    }

    #[cfg(test)]
    pub(crate) fn opened_offline() -> Self {
        let setup = Self::default();
        setup.open(OnScreen::Offline);
        setup
    }

    #[cfg(test)]
    pub(crate) fn opened_on(ssid: &str) -> Self {
        let setup = Self::default();
        setup.open(OnScreen::StayingOn(ssid.to_owned()));
        setup
    }
}

/// Whether a first boot sets the Wi-Fi up on the screen,
/// raising the setup access point only once asked: a board with only Wi-Fi, at its first setup.
pub async fn first_setup_on_screen(manager: &impl BmcManager) -> bool {
    crate::wifi_autojoin::wifi_only(manager)
        && manager
            .network_manager()
            .provisioning()
            .device_state()
            .await
            == BmcState::FactoryDefault
}

/// How long an offline on-screen setup waits for a screen that lists networks:
/// long enough for the overlay to start at boot.
pub(crate) const SCREEN_GRACE: Duration = Duration::from_secs(20);
pub(crate) const SCREEN_POLL: Duration = Duration::from_secs(1);

/// Keeps an offline first boot reachable for its setup: an on-screen setup
/// that no screen has listed for `grace` gives way to the setup access point,
/// as one would that an outdated overlay, or none at all, never shows.
/// An access point that does not come up is tried again a `grace` later.
/// A set-up device's unlisted setup closes instead, see [`InitialSetup::settle_unlisted_setup`].
pub(crate) async fn keep_setup_reachable<T: BmcManager, F: FirmwareIndex>(
    setup: InitialSetup<T, F>,
    list_offered: impl Fn() -> bool,
    grace: Duration,
    poll: Duration,
) {
    let mut unlisted_since = None;
    loop {
        if setup.on_screen.is_offline() && !list_offered() {
            let since = *unlisted_since.get_or_insert_with(tokio::time::Instant::now);
            if since.elapsed() >= grace {
                setup.settle_unlisted_setup().await;
                unlisted_since = Some(tokio::time::Instant::now());
            }
        } else {
            unlisted_since = None;
        }
        tokio::time::sleep(poll).await;
    }
}

/// Serve the device-info overlay's commands.
pub(crate) fn spawn_device_info_handler<T: BmcManager, F: FirmwareIndex>(
    compositor: Arc<dyn Compositor>,
    initial_setup: InitialSetup<T, F>,
) {
    let commands = compositor.device_info_receiver();
    tokio::spawn(async move {
        serve_device_info(commands, &initial_setup, &*compositor).await;
    });
}

async fn serve_device_info<T: BmcManager, F: FirmwareIndex>(
    mut commands: UnboundedReceiver<DeviceInfoCommand>,
    initial_setup: &InitialSetup<T, F>,
    compositor: &dyn Compositor,
) {
    while let Some(command) = commands.recv().await {
        match command {
            DeviceInfoCommand::FinishSetup => {
                if let Err(err) = initial_setup.finish_on_device().await {
                    warn!(
                        ?err,
                        "Finishing the setup on the device was not carried out"
                    );
                    if let Err(e) = compositor.broadcast_finish_setup_failed() {
                        warn!("broadcast_finish_setup_failed failed: {e}");
                    }
                }
            }
        }
    }
}

/// What leaving the setup hotspot opens on a device still on no network.
#[derive(Debug, Clone, Copy)]
enum AfterHotspot {
    /// The on-screen setup, where the screen lists networks (`list_offered`).
    List { list_offered: bool },
    /// Nothing: the setup is closed.
    Nothing,
}

/// Holds the setup's `in_progress` flag and clears it when dropped,
/// so a setup that outlives its request still refuses a second one.
#[derive(Debug)]
struct SetupInProgress(Arc<AtomicBool>);

impl SetupInProgress {
    /// Creates a guard on `flag`, or `None` while another setup holds it.
    fn new(flag: &Arc<AtomicBool>) -> Option<Self> {
        flag.compare_exchange(false, true, Ordering::AcqRel, Ordering::Relaxed)
            .ok()
            .map(|_| Self(Arc::clone(flag)))
    }
}

impl Drop for SetupInProgress {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// Where a Wi-Fi join was asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum JoinSource {
    Tray,
    Web,
    OnScreen,
    Autojoin,
}

impl JoinSource {
    /// Whether a join asked for here replaces one under way, as a tap on another network does on a phone.
    /// A browser usually loses the device mid-join, and auto-join never overrides anyone.
    fn replaces_a_join(self) -> bool {
        match self {
            Self::Tray | Self::OnScreen => true,
            Self::Web | Self::Autojoin => false,
        }
    }
}

/// The guard every Wi-Fi join holds, with the network the join holding it goes to.
/// Two joins at once would each restore the station the other left behind,
/// so a join replacing another takes the guard from it only once the driver has undone it.
#[derive(Clone, Debug)]
pub(crate) struct JoinLock {
    held: Arc<AtomicBool>,
    running: Arc<std::sync::Mutex<Option<Running>>>,
    changed: Arc<Notify>,
    /// The network the user last stopped joining, until taken.
    stopped: Arc<std::sync::Mutex<Option<String>>>,
}

/// The join holding the guard.
#[derive(Debug)]
struct Running {
    ssid: String,
    canceller: JoinCanceller,
    /// Stopped by the user: it still holds the guard while the driver brings the station from before back,
    /// but no longer goes anywhere.
    stopped: bool,
    /// The join that takes the guard once this one, cancelled for it, lets go.
    next: Option<Successor>,
}

#[derive(Debug)]
struct Successor {
    ssid: String,
    source: JoinSource,
    handoff: oneshot::Sender<JoinGuard>,
}

impl Running {
    fn new(ssid: String, canceller: JoinCanceller) -> Self {
        Self {
            ssid,
            canceller,
            stopped: false,
            next: None,
        }
    }

    /// The network the device is on its way to.
    fn target(&self) -> Option<&str> {
        match &self.next {
            Some(next) => Some(&next.ssid),
            None => (!self.stopped).then_some(self.ssid.as_str()),
        }
    }
}

/// A join that has the guard, or waits for the join it replaces to hand it over.
#[derive(Debug)]
pub(crate) enum Joining {
    Now(JoinGuard),
    AfterCancel(oneshot::Receiver<JoinGuard>),
}

impl Joining {
    /// The guard, `None` for a join another one replaced before it began.
    pub(crate) async fn guard(self) -> Option<JoinGuard> {
        match self {
            Self::Now(guard) => Some(guard),
            Self::AfterCancel(handed) => handed.await.ok(),
        }
    }
}

impl JoinLock {
    pub(crate) fn new(held: Arc<AtomicBool>) -> Self {
        Self {
            held,
            running: Arc::default(),
            changed: Arc::default(),
            stopped: Arc::default(),
        }
    }

    /// Takes the guard for a join to `ssid`, `None` while anything holds it.
    fn join(&self, ssid: &str, source: JoinSource) -> Option<JoinGuard> {
        let held = SetupInProgress::new(&self.held)?;
        info!(%ssid, ?source, "Joining a Wi-Fi network");
        let (canceller, cancel) = JoinCancel::new();
        *self.running() = Some(Running::new(ssid.to_owned(), canceller));
        self.changed.notify_one();
        Some(JoinGuard {
            held: Some(held),
            lock: self.clone(),
            cancel,
        })
    }

    /// As [`Self::join`], but where `source` replaces a join, one under way is cancelled
    /// and hands the guard over once it is undone.
    /// `None` while something other than a join holds the guard.
    pub(crate) fn join_for(&self, ssid: &str, source: JoinSource) -> Option<Joining> {
        if let Some(guard) = self.join(ssid, source) {
            return Some(Joining::Now(guard));
        }
        if !source.replaces_a_join() {
            return None;
        }
        let mut running = self.running();
        let Some(current) = running.as_mut() else {
            drop(running);
            // The join under way may have let go since the guard was tried.
            return self.join(ssid, source).map(Joining::Now);
        };
        let (handoff, handed) = oneshot::channel();
        let successor = Successor {
            ssid: ssid.to_owned(),
            source,
            handoff,
        };
        if let Some(replaced) = current.next.replace(successor) {
            info!(ssid = %replaced.ssid, "A Wi-Fi join waiting for its turn is replaced before it began");
        }
        current.stopped = false;
        current.canceller.cancel(JoinStop::Switch);
        let leaving = current.ssid.clone();
        drop(running);
        info!(%ssid, ?source, %leaving, "Joining a Wi-Fi network in place of the join under way");
        self.changed.notify_one();
        Some(Joining::AfterCancel(handed))
    }

    /// Stops the join under way, and one waiting to replace it, if any:
    /// the driver brings back the station from before. Returns the network it was going to.
    pub(crate) fn stop(&self) -> Option<String> {
        let mut running = self.running();
        let current = running.as_mut()?;
        let target = current.target()?.to_owned();
        current.next = None;
        current.stopped = true;
        current.canceller.cancel(JoinStop::Stop);
        drop(running);
        info!(ssid = %target, "Stopping the Wi-Fi join");
        *self.stopped_target() = Some(target.clone());
        self.changed.notify_one();
        Some(target)
    }

    /// The network the user last stopped joining, once.
    pub(crate) fn take_stopped(&self) -> Option<String> {
        self.stopped_target().take()
    }

    /// The network the join under way goes to.
    pub(crate) fn joining(&self) -> Option<String> {
        self.running()
            .as_ref()
            .and_then(Running::target)
            .map(str::to_owned)
    }

    /// Whether a join holds the guard, a stopped one bringing the station from before back included.
    pub(crate) fn holds_a_join(&self) -> bool {
        self.running().is_some()
    }

    /// Waits until a join starts or ends.
    pub(crate) async fn changed(&self) {
        self.changed.notified().await;
    }

    /// Takes the guard once whatever holds it lets go.
    async fn wait(&self) -> SetupInProgress {
        loop {
            if let Some(held) = SetupInProgress::new(&self.held) {
                return held;
            }
            tokio::time::sleep(READINESS_POLL).await;
        }
    }

    fn busy(&self) -> bool {
        self.held.load(Ordering::Acquire)
    }

    fn running(&self) -> std::sync::MutexGuard<'_, Option<Running>> {
        self.running
            .lock()
            .expect("BUG: no join panics while holding the running join")
    }

    fn stopped_target(&self) -> std::sync::MutexGuard<'_, Option<String>> {
        self.stopped
            .lock()
            .expect("BUG: no join panics while holding the stopped network")
    }
}

/// Held for one join; lets go of the guard when dropped,
/// or hands it to the join that replaces this one.
#[derive(Debug)]
pub(crate) struct JoinGuard {
    held: Option<SetupInProgress>,
    lock: JoinLock,
    cancel: JoinCancel,
}

impl JoinGuard {
    /// What cancels this join.
    pub(crate) fn cancel(&self) -> JoinCancel {
        self.cancel.clone()
    }
}

impl Drop for JoinGuard {
    fn drop(&mut self) {
        let Some(held) = self.held.take() else {
            return;
        };
        let next = {
            let mut running = self.lock.running();
            match running.take() {
                Some(Running {
                    next: Some(next), ..
                }) => {
                    let (canceller, cancel) = JoinCancel::new();
                    *running = Some(Running::new(next.ssid.clone(), canceller));
                    Some((next, cancel))
                }
                Some(_) | None => None,
            }
        };
        self.lock.changed.notify_one();
        let Some((next, cancel)) = next else {
            drop(held);
            return;
        };
        info!(ssid = %next.ssid, source = ?next.source, "Joining a Wi-Fi network");
        let guard = Self {
            held: Some(held),
            lock: self.lock.clone(),
            cancel,
        };
        // A successor that went away lets go of the guard as it drops here.
        drop(next.handoff.send(guard));
    }
}

/// Wi-Fi joins on an operational device.
/// A web join is reported on the device-info overlay's feed:
/// the browser that asked usually loses the device mid-join,
/// so the display is the only place left to read the outcome and new address.
/// A tray join is not, as the tray's Network page shows it.
#[derive(Clone, Debug)]
pub(crate) struct WifiJoins<T: BmcManager> {
    manager: Arc<T>,
    lock: JoinLock,
    state_service: StateService,
    on_screen: OnScreenSetup,
}

impl<T: BmcManager> WifiJoins<T> {
    pub(crate) fn new(
        manager: Arc<T>,
        lock: JoinLock,
        state_service: StateService,
        on_screen: OnScreenSetup,
    ) -> Self {
        Self {
            manager,
            lock,
            state_service,
            on_screen,
        }
    }

    /// Forgets the saved network `ssid` on its own task, once no join runs:
    /// a forget reloads the Wi-Fi, which would fail a join under way.
    /// Forgetting the one the on-screen setup stays on takes the station off it, ending that setup.
    pub(crate) fn forget(&self, ssid: String) -> JoinHandle<anyhow::Result<()>> {
        let manager = Arc::clone(&self.manager);
        let lock = self.lock.clone();
        let on_screen = self.on_screen.clone();
        tokio::spawn(async move {
            if lock.busy() {
                info!(%ssid, "Forgetting a saved Wi-Fi network once the join under way ends");
            }
            let _held = lock.wait().await;
            let forgotten = match manager.network_manager().wifi() {
                Some(wifi) => wifi.forget_network(&ssid).await,
                None => Err(anyhow::anyhow!("Wi-Fi is not supported on this device")),
            };
            match &forgotten {
                Ok(()) => on_screen.forgot(&ssid),
                Err(err) => {
                    warn!(error = %format_args!("{err:#}"), %ssid, "Failed to forget a saved Wi-Fi network");
                }
            }
            forgotten
        })
    }

    /// Starts joining `config` on its own task,
    /// so a caller that goes away mid-join does not take the join with it:
    /// the driver would skip restoring the previous station,
    /// and the overlay would wait on the connecting screen for an outcome.
    /// One asked for from the tray replaces a join under way, which hands over once undone.
    /// One that succeeds ends an on-screen setup that stays on another network.
    /// A join cancelled before it ended, this one replaced before it began included,
    /// ends in [`JoinCancelled`].
    pub(crate) fn join(
        &self,
        config: WifiNetworkConfig,
        source: JoinSource,
    ) -> Result<JoinHandle<anyhow::Result<()>>, WifiSetupError> {
        let joining = self
            .lock
            .join_for(&config.ssid, source)
            .ok_or(WifiSetupError::InProgress)?;

        let progress = (source != JoinSource::Tray).then(|| self.state_service.clone());
        let on_screen = self.on_screen.clone();
        let manager = self.manager.clone();
        Ok(tokio::spawn(async move {
            let ssid = config.ssid.clone();
            let Some(guard) = joining.guard().await else {
                info!(%ssid, "Wi-Fi join replaced before it began");
                return Err(JoinCancelled(JoinStop::Switch).into());
            };
            if let Some(progress) = &progress {
                progress.notify(InitSetupState::SwitchingUplink {
                    uplink: Uplink::Wifi { ssid: ssid.clone() },
                });
            }
            let joined = match manager.network_manager().wifi() {
                Some(wifi) => {
                    wifi.wifi_save_and_connect(
                        config.ssid,
                        config.password,
                        config.encryption,
                        guard.cancel(),
                    )
                    .await
                }
                None => Err(anyhow::anyhow!("Wi-Fi is not supported on this device")),
            };
            let outcome = match &joined {
                Ok(()) => {
                    info!(ssid = %ssid, "Wi-Fi join completed successfully");
                    on_screen.joined(&ssid);
                    Some(InitSetupState::WifiConnectionSuccess)
                }
                Err(err) => match JoinCancelled::of(err) {
                    Some(JoinStop::Switch) => {
                        info!(ssid = %ssid, "Wi-Fi join replaced by another");
                        None
                    }
                    Some(JoinStop::Stop) => {
                        info!(ssid = %ssid, "Wi-Fi join stopped");
                        Some(InitSetupState::JoinStopped)
                    }
                    None => {
                        warn!(error = %format_args!("{err:#}"), ssid = %ssid, "Failed to join Wi-Fi");
                        Some(InitSetupState::WifiConnectionFailed)
                    }
                },
            };
            if let Some((progress, outcome)) = progress.as_ref().zip(outcome) {
                progress.notify(outcome);
            }
            drop(guard);
            joined
        }))
    }

    /// Stops the join under way, which brings back the station from before.
    /// Returns the network it was going to.
    pub(crate) fn stop(&self) -> Option<String> {
        self.lock.stop()
    }
}

#[derive(Error, Debug)]
pub(crate) enum WifiSetupError {
    #[error("WiFi setup is in progress")]
    InProgress,
}

#[derive(Error, Debug)]
pub(crate) enum SkipWifiError {
    #[error("Ethernet is not connected; WiFi setup is required")]
    NoEthernet,
    #[error("WiFi setup is in progress")]
    InProgress,
}

#[derive(Error, Debug)]
pub(crate) enum DeviceSetupError {
    #[error("Failed to set timezone, error: {0}")]
    SetTimezone(#[source] anyhow::Error),
    #[error("Failed to set password, error: {0}")]
    SetPassword(#[source] anyhow::Error),
    #[error("Failed to save data to config, error: {0}")]
    SyncConfigData(#[source] anyhow::Error),
    #[error("Failed to update device state, error: {0}")]
    UpdateDeviceState(#[source] anyhow::Error),
    #[error("Failed to enable AutoUpgrade, error: {0}")]
    EnableAutoUpgrade(#[source] anyhow::Error),
}

/// Whether the setup waits for the device's settings.
pub(crate) fn at_settings_step(state: BmcState) -> bool {
    match state {
        BmcState::SetupPending => true,
        BmcState::FactoryDefault
        | BmcState::WifiReconfiguration
        | BmcState::Operational
        | BmcState::Unsupported => false,
    }
}

#[derive(Error, Debug)]
pub(crate) enum FinishOnDeviceError {
    #[error("The device is at the {0} step, not at the device settings")]
    NotAtSettingsStep(BmcState),
    #[error(transparent)]
    Setup(#[from] DeviceSetupError),
}

#[derive(PartialEq, Debug, Clone)]
pub enum InitSetupState {
    SwitchingUplink {
        uplink: Uplink,
    },
    WifiConnectionSuccess,
    WifiConnectionFailed,
    /// The user stopped the join, and the device went back to the network it was on, if any.
    JoinStopped,
    WifiReconfigSuccess,
    /// Setup cannot continue. `restarting` says whether bmc resolves it
    /// by restarting or resetting the device, which is what decides
    /// whether the screen waits it out or asks the user to act.
    UnexpectedError {
        restarting: bool,
    },
    DeviceSetupSuccess,
}

/// The uplink the device keeps once the setup AP is gone.
#[derive(PartialEq, Debug, Clone)]
pub enum Uplink {
    Ethernet,
    Wifi { ssid: String },
}

#[derive(Debug)]
pub(crate) struct DeviceSetupConfig {
    pub(crate) timezone: Timezone,
    pub(crate) system_password: Option<String>,
    pub(crate) time_system: TimeSystem,
    pub(crate) date_format: DateLayout,
    pub(crate) number_format: NumberStyle,
    pub(crate) temperature_unit: TemperatureUnit,
    pub(crate) unit_system: UnitSystem,
}

#[cfg(test)]
mod tests;
