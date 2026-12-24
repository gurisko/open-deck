// Copyright (C) 2026  Braiins Systems s.r.o.
//
// This file is part of Braiins Open-Source Initiative (BOSI).
//
// BOSI is free software: you can redistribute it and/or modify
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
// Please, keep in mind that we may also license BOSI or any part thereof
// under a proprietary license. For more information on the terms and conditions
// of such proprietary license or if you have any other questions, please
// contact us at opensource@braiins.com.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use bmc_net_types::network::{
    IfaceData, InitialSetupError, NetworkInfo, NetworkProtocolConfig, WifiData, WifiEvent,
    WifiNetworkConfig,
};
use bmc_net_types::wifi::{EncryptionType, WifiConfiguration, WifiMode, WifiScanItem, WifiStatus};
use tokio::sync::{Notify, broadcast};

use crate::openwrt::SetupApOwner;
use crate::provisioning::{MockProvisioningState, ProvisioningState};
use crate::{JoinCancel, JoinCancelled, NetworkConfig, NetworkManager, SetupApClient, WifiControl};

/// What reading the mock's setup AP client gives while the AP is up.
#[derive(Debug, Clone, Copy)]
enum ClientReading {
    Joined,
    Absent,
    /// No answer ever comes, as from a stuck `ubus` call.
    Hangs,
}

/// Stateful in-memory [`NetworkManager`] for mock platforms and tests: setters
/// update observable state, so callers can exercise the config and
/// provisioning state-machine contracts rather than reading back constants.
#[derive(Debug)]
pub struct MockNetworkManager {
    hostname: Mutex<Option<String>>,
    network_config: Mutex<NetworkProtocolConfig>,
    connected_wifi: Mutex<Option<WifiNetworkConfig>>,
    /// Whether a join fails, as one with a wrong password does:
    /// [`WifiControl::wifi_save_and_connect`] and [`WifiControl::wifi_initial_setup`] alike.
    join_fails: bool,
    /// Holds every [`WifiControl::wifi_save_and_connect`] and [`WifiControl::wifi_initial_setup`]
    /// until notified, so a test can act while a join is in flight.
    join_gate: Option<Arc<Notify>>,
    /// Whether [`WifiControl::enter_wifi_reconfiguration`] fails, as when the setup AP does not come up.
    reconfiguration_fails: bool,
    /// Holds every [`WifiControl::enter_wifi_reconfiguration`] until notified,
    /// so a test can act while the setup AP comes up.
    reconfiguration_gate: Option<Arc<Notify>>,
    /// Counts every [`WifiControl::enter_wifi_reconfiguration`], failed ones too.
    reconfigurations: Arc<AtomicUsize>,
    /// Holds every [`WifiControl::status`] until notified,
    /// so a test can act while the station is read.
    status_gate: Option<Arc<Notify>>,
    /// How many [`WifiControl::scan`]s still fail, as while the radio's interface is gone.
    failing_scans: AtomicUsize,
    /// Whether [`WifiControl::status`] reports the station without an address,
    /// as on a device whose network is out of range, until a join succeeds.
    station_offline: AtomicBool,
    /// What [`WifiControl::saved_networks`] reports; empty unless seeded or joined.
    saved_networks: Mutex<Vec<WifiStatus>>,
    /// The password and encryption each saved network joins with.
    saved_credentials: Mutex<HashMap<String, (Option<String>, EncryptionType)>>,
    wifi_enabled: Mutex<bool>,
    wifi_event_sender: broadcast::Sender<WifiEvent>,
    provisioning: MockProvisioningState,
    /// Host the mock captive portal redirects to. `None` leaves the HTTP
    /// handler falling back to the request's own `Host` header, which does not
    /// exercise the redirect; bmc-mock sets its own `localhost:<port>`.
    captive_portal_host: Mutex<Option<String>>,
    /// What [`NetworkConfig::ethernet_ipv4`] reports.
    /// The trait's default reads the host's real `eth0`, which no test wants to depend on.
    ethernet_ipv4: Mutex<Option<Ipv4Addr>>,
    /// Who raises the setup AP, or `None` on a board without Wi-Fi,
    /// where [`NetworkManager::wifi`] does not answer.
    wifi: Option<SetupApOwner>,
    setup_ap_client: Mutex<ClientReading>,
    /// Signalled after every successful hostname write; see
    /// [`NetworkConfig::hostname_change_notifier`].
    hostname_changed: Arc<Notify>,
}

/// What a mock scan finds, one entry per name
/// and encryption as the real drivers report it, strongest first.
///
/// It holds the setup AP's own name, a name broadcast with two encryptions,
/// open and secured networks across the signal bands, a name with diacritics,
/// one at the 32-byte SSID limit, and enough for several pages.
const MOCK_SCAN: &[(&str, i32, EncryptionType)] = &[
    ("Home", -42, EncryptionType::Wpa2_3),
    ("MockAP", -50, EncryptionType::Wpa2),
    ("Workshop", -55, EncryptionType::Wpa1_2),
    ("Cafe Guest", -58, EncryptionType::None),
    ("Office", -63, EncryptionType::Wpa2),
    ("Home", -67, EncryptionType::Wpa2),
    ("Žluťoučký kůň", -69, EncryptionType::Wpa2),
    ("Neighbour 5G", -71, EncryptionType::Wpa2_3),
    (
        "ThisNetworkNameIsThirtyTwoBytes!",
        -74,
        EncryptionType::Wpa2,
    ),
    ("Library Free Wi-Fi", -79, EncryptionType::None),
    ("Printer-Setup", -84, EncryptionType::None),
];

/// Capacity of the mock WiFi event channel: enough for a scan's
/// start/end pair to be buffered for a listener that is momentarily behind.
const WIFI_EVENTS_CAPACITY: usize = 4;

impl Default for MockNetworkManager {
    fn default() -> Self {
        Self {
            hostname: Mutex::new(Some("mock".to_owned())),
            network_config: Mutex::new(NetworkProtocolConfig::Dhcp),
            connected_wifi: Mutex::new(None),
            join_fails: false,
            join_gate: None,
            reconfiguration_fails: false,
            reconfiguration_gate: None,
            reconfigurations: Arc::default(),
            status_gate: None,
            failing_scans: AtomicUsize::new(0),
            station_offline: AtomicBool::new(false),
            saved_networks: Mutex::new(Vec::new()),
            saved_credentials: Mutex::new(HashMap::new()),
            wifi_enabled: Mutex::new(true),
            wifi_event_sender: broadcast::channel(WIFI_EVENTS_CAPACITY).0,
            provisioning: MockProvisioningState::default(),
            captive_portal_host: Mutex::new(None),
            ethernet_ipv4: Mutex::new(None),
            wifi: Some(SetupApOwner::Platform),
            setup_ap_client: Mutex::new(ClientReading::Absent),
            hostname_changed: Arc::new(Notify::new()),
        }
    }
}

impl MockNetworkManager {
    /// Builds a mock seeded with a provisioning state, so callers (e.g.
    /// bmc-mock) can start it factory-default or setup-pending.
    #[must_use]
    pub fn with_provisioning(factory_default: bool, setup_pending: bool) -> Self {
        Self {
            provisioning: MockProvisioningState::new(factory_default, setup_pending),
            ..Self::default()
        }
    }

    /// Saves an enabled station network for `ssid`, as a device configured
    /// for it reports one from [`WifiControl::saved_networks`].
    #[must_use]
    pub fn with_saved_station(self, ssid: impl Into<String>) -> Self {
        lock(&self.saved_networks).push(WifiStatus {
            enabled: true,
            configuration: Some(WifiConfiguration {
                mode: WifiMode::Station,
                ssid: ssid.into(),
                ..WifiConfiguration::default()
            }),
            sta_link_state: None,
        });
        self
    }

    /// Saves `ssid` as the enabled station network and every other as disabled,
    /// as a successful join leaves the real drivers' configuration.
    fn remember(&self, ssid: &str, password: Option<String>, encryption: EncryptionType) {
        let mut saved = lock(&self.saved_networks);
        for status in saved.iter_mut() {
            status.enabled = false;
        }
        saved.retain(|status| {
            status
                .configuration
                .as_ref()
                .is_none_or(|config| config.ssid != ssid)
        });
        saved.push(WifiStatus {
            enabled: true,
            configuration: Some(WifiConfiguration {
                mode: WifiMode::Station,
                ssid: ssid.to_owned(),
                encryption_type: encryption,
            }),
            sta_link_state: None,
        });
        lock(&self.saved_credentials).insert(ssid.to_owned(), (password, encryption));
    }

    /// Waits for the join gate, if any, unless the join is cancelled first.
    async fn wait_for_network(&self, cancel: &JoinCancel) -> Result<(), JoinCancelled> {
        let Some(gate) = &self.join_gate else {
            return Ok(());
        };
        tokio::select! {
            biased;
            how = cancel.cancelled() => Err(JoinCancelled(how)),
            () = gate.notified() => Ok(()),
        }
    }

    /// Makes every join fail.
    /// [`WifiControl::wifi_save_and_connect`] keeps the station it had,
    /// as the real drivers do, and [`WifiControl::wifi_initial_setup`]
    /// leaves the device in its setup.
    #[must_use]
    pub fn with_failing_join(self) -> Self {
        Self {
            join_fails: true,
            ..self
        }
    }

    /// Makes every [`WifiControl::wifi_save_and_connect`] and [`WifiControl::wifi_initial_setup`]
    /// wait for `gate` before it finishes, as a real join waits on the radio.
    /// A join cancelled meanwhile ends there, leaving the station as it was, as the real drivers do.
    #[must_use]
    pub fn with_join_gate(self, gate: Arc<Notify>) -> Self {
        Self {
            join_gate: Some(gate),
            ..self
        }
    }

    /// Makes every [`WifiControl::enter_wifi_reconfiguration`] fail and leave the device as it was.
    #[must_use]
    pub fn with_failing_reconfiguration(self) -> Self {
        Self {
            reconfiguration_fails: true,
            ..self
        }
    }

    /// Makes every [`WifiControl::enter_wifi_reconfiguration`] wait for `gate`
    /// before it starts, as a real one waits on the radio.
    #[must_use]
    pub fn with_reconfiguration_gate(self, gate: Arc<Notify>) -> Self {
        Self {
            reconfiguration_gate: Some(gate),
            ..self
        }
    }

    /// Counts every [`WifiControl::enter_wifi_reconfiguration`] into `tried`.
    #[must_use]
    pub fn counting_reconfigurations(self, tried: Arc<AtomicUsize>) -> Self {
        Self {
            reconfigurations: tried,
            ..self
        }
    }

    /// Makes every [`WifiControl::status`] wait for `gate` before it answers.
    #[must_use]
    pub fn with_status_gate(self, gate: Arc<Notify>) -> Self {
        Self {
            status_gate: Some(gate),
            ..self
        }
    }

    /// Makes the next `count` [`WifiControl::scan`]s fail,
    /// as they do while the radio's interface is gone after the setup AP goes down.
    #[must_use]
    pub fn with_failing_scans(self, count: usize) -> Self {
        Self {
            failing_scans: AtomicUsize::new(count),
            ..self
        }
    }

    /// Leaves the station without an address, as on a device whose network is out of range.
    #[must_use]
    pub fn without_station_address(self) -> Self {
        Self {
            station_offline: AtomicBool::new(true),
            ..self
        }
    }

    /// Takes the station's address away, as when its network goes out of range.
    pub fn lose_station_address(&self) {
        self.station_offline.store(true, Ordering::SeqCst);
    }

    /// Takes the Wi-Fi away, as on a board with only a cable.
    #[must_use]
    pub fn without_wifi(self) -> Self {
        Self { wifi: None, ..self }
    }

    /// Gives the board Wi-Fi whose setup AP `owner` raises,
    /// and so decides whether a cable parks it.
    #[must_use]
    pub fn with_setup_ap_owner(self, owner: SetupApOwner) -> Self {
        Self {
            wifi: Some(owner),
            ..self
        }
    }

    /// Sets the host [`WifiControl::captive_portal_redirect_host`] reports, so
    /// the captive-portal redirect is exercisable against the mock.
    #[must_use]
    pub fn with_captive_portal_host(self, host: impl Into<String>) -> Self {
        *lock(&self.captive_portal_host) = Some(host.into());
        self
    }

    /// Plugs a cable into the mock, or pulls it out again with `None`:
    /// [`NetworkConfig::ethernet_ipv4`] reports `ip` from now on.
    /// Takes `&self` because a cable goes in and out while something already
    /// holds the manager, which is the half of it a builder cannot reach.
    pub fn publish_ethernet_ipv4(&self, ip: Option<Ipv4Addr>) {
        *lock(&self.ethernet_ipv4) = ip;
    }

    /// Joins a client to the mock's setup AP,
    /// or lets it leave with `false`.
    pub fn publish_setup_ap_client(&self, joined: bool) {
        *lock(&self.setup_ap_client) = if joined {
            ClientReading::Joined
        } else {
            ClientReading::Absent
        };
    }

    /// Hangs every reading of the setup AP's client from now on.
    pub fn stall_setup_ap_client(&self) {
        *lock(&self.setup_ap_client) = ClientReading::Hangs;
    }
}

fn lock<T>(guard: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    guard.lock().expect("BUG: mock network state lock poisoned")
}

#[async_trait]
impl NetworkConfig for MockNetworkManager {
    async fn hostname(&self) -> Option<String> {
        lock(&self.hostname).clone()
    }

    fn mac_address(&self) -> Option<String> {
        Some("02:00:00:00:00:01".to_owned())
    }

    async fn ip_address(&self) -> Option<IpAddr> {
        Some(IpAddr::V4(Ipv4Addr::LOCALHOST))
    }

    async fn ethernet_ipv4(&self) -> Option<Ipv4Addr> {
        *lock(&self.ethernet_ipv4)
    }

    async fn network_config(&self) -> Option<NetworkProtocolConfig> {
        Some(lock(&self.network_config).clone())
    }

    async fn set_network_config(&self, config: NetworkProtocolConfig) -> anyhow::Result<()> {
        *lock(&self.network_config) = config;
        Ok(())
    }

    async fn set_hostname(&self, hostname: String) -> anyhow::Result<()> {
        crate::validate_hostname(&hostname)?;
        *lock(&self.hostname) = Some(hostname);
        self.hostname_changed.notify_one();
        Ok(())
    }

    async fn network_info(&self) -> anyhow::Result<NetworkInfo> {
        Ok(NetworkInfo {
            hostname: self.hostname().await,
            mac_address: self.mac_address().and_then(|mac| mac.parse().ok()),
            ..NetworkInfo::default()
        })
    }

    fn eth_data(&self) -> IfaceData {
        IfaceData::default()
    }

    fn hostname_change_notifier(&self) -> Arc<Notify> {
        self.hostname_changed.clone()
    }
}

#[async_trait]
impl WifiControl for MockNetworkManager {
    async fn scan(&self) -> anyhow::Result<Vec<WifiScanItem>> {
        let failing =
            self.failing_scans
                .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |left| {
                    left.checked_sub(1)
                });
        if failing.is_ok() {
            anyhow::bail!("the mock radio's interface is gone");
        }
        // Bracket the scan with the same events the real managers emit, so the
        // LED and widget scan listeners fire in mock runs too.
        let _ = self.wifi_event_sender.send(WifiEvent::ScanStarted);
        let items = MOCK_SCAN
            .iter()
            .map(|(ssid, signal_dbm, encryption)| {
                WifiScanItem::new((*ssid).to_owned(), *signal_dbm, *encryption)
            })
            .collect();
        let _ = self.wifi_event_sender.send(WifiEvent::ScanEnded);
        Ok(items)
    }

    async fn status(&self) -> anyhow::Result<WifiData> {
        if let Some(gate) = &self.status_gate {
            gate.notified().await;
        }
        // The mock simulates a station that reached the network, with the
        // address `ip_address` reports. Reflect the stored radio flag and the
        // connected network so `set_wifi_enabled` and a setup are observable.
        let configuration = lock(&self.connected_wifi).as_ref().map_or_else(
            || WifiConfiguration {
                ssid: "MockAP".to_owned(),
                ..WifiConfiguration::default()
            },
            |config| WifiConfiguration {
                mode: WifiMode::Station,
                ssid: config.ssid.clone(),
                encryption_type: config.encryption,
            },
        );
        Ok(WifiData {
            iface: IfaceData {
                ip: if self.station_offline.load(Ordering::SeqCst) {
                    None
                } else {
                    self.ip_address().await
                },
                mac: self.mac_address().and_then(|mac| mac.parse().ok()),
            },
            status: WifiStatus {
                enabled: *lock(&self.wifi_enabled),
                configuration: Some(configuration),
                ..WifiStatus::default()
            },
        })
    }

    async fn saved_networks(&self) -> anyhow::Result<Vec<WifiStatus>> {
        Ok(lock(&self.saved_networks).clone())
    }

    async fn saved_network_config(&self, ssid: &str) -> anyhow::Result<Option<WifiNetworkConfig>> {
        let saved = lock(&self.saved_networks).iter().any(|status| {
            status
                .configuration
                .as_ref()
                .is_some_and(|config| config.ssid == ssid)
        });
        let (password, encryption) = lock(&self.saved_credentials)
            .get(ssid)
            .cloned()
            .unwrap_or((None, EncryptionType::None));
        Ok(saved.then(|| WifiNetworkConfig {
            ssid: ssid.to_owned(),
            password,
            encryption,
        }))
    }

    async fn forget_network(&self, ssid: &str) -> anyhow::Result<()> {
        lock(&self.saved_networks).retain(|status| {
            status
                .configuration
                .as_ref()
                .is_none_or(|config| config.ssid != ssid)
        });
        lock(&self.saved_credentials).remove(ssid);
        let mut connected = lock(&self.connected_wifi);
        if connected.as_ref().is_some_and(|config| config.ssid == ssid) {
            *connected = None;
        }
        Ok(())
    }

    async fn ap_ssid(&self) -> Option<String> {
        Some("MockAP".to_owned())
    }

    async fn ssid(&self) -> anyhow::Result<String> {
        Ok(lock(&self.connected_wifi)
            .as_ref()
            .map_or_else(|| "MockAP".to_owned(), |config| config.ssid.clone()))
    }

    async fn wifi_save_and_connect(
        &self,
        ssid: String,
        password: Option<String>,
        encryption: EncryptionType,
        cancel: JoinCancel,
    ) -> anyhow::Result<()> {
        self.wait_for_network(&cancel).await?;
        if self.join_fails {
            anyhow::bail!("mock join to {ssid} failed");
        }
        self.remember(&ssid, password.clone(), encryption);
        self.station_offline.store(false, Ordering::SeqCst);
        *lock(&self.connected_wifi) = Some(WifiNetworkConfig {
            ssid,
            password,
            encryption,
        });
        Ok(())
    }

    async fn set_wifi_enabled(&self, enable: bool) -> anyhow::Result<()> {
        *lock(&self.wifi_enabled) = enable;
        Ok(())
    }

    async fn init_wifi_ap(&self) -> anyhow::Result<()> {
        Ok(())
    }

    async fn stop_wifi_ap(&self) -> anyhow::Result<()> {
        Ok(())
    }

    async fn wifi_initial_setup(
        &self,
        config: WifiNetworkConfig,
        cancel: JoinCancel,
    ) -> Result<(), InitialSetupError> {
        if let Err(JoinCancelled(how)) = self.wait_for_network(&cancel).await {
            return Err(InitialSetupError::Cancelled(how));
        }
        if self.join_fails {
            return Err(InitialSetupError::WifiConnectionFailure(format!(
                "mock join to {} failed",
                config.ssid
            )));
        }
        *lock(&self.connected_wifi) = Some(config);
        self.provisioning
            .advance()
            .await
            .map_err(|e| InitialSetupError::UnexpectedFailure(e.to_string()))
    }

    async fn revert_to_initial_setup(&self) -> Result<(), InitialSetupError> {
        self.provisioning.publish_setup_ap_active(true);
        Ok(())
    }

    async fn enter_wifi_reconfiguration(&self) -> Result<(), InitialSetupError> {
        self.reconfigurations.fetch_add(1, Ordering::Relaxed);
        if let Some(gate) = &self.reconfiguration_gate {
            gate.notified().await;
        }
        if self.reconfiguration_fails {
            return Err(InitialSetupError::UnexpectedFailure(
                "mock setup AP did not come up".to_owned(),
            ));
        }
        self.provisioning
            .mark_wifi_reconfig()
            .await
            .map_err(|e| InitialSetupError::UnexpectedFailure(e.to_string()))?;
        // The mock has no radio to wait for, so the AP is up as soon as the
        // flag moves; announce it here for the same reason the UCI backend
        // announces it after activation.
        self.provisioning.publish_setup_ap_active(true);
        Ok(())
    }

    async fn exit_wifi_reconfiguration(&self) -> Result<(), InitialSetupError> {
        self.provisioning
            .clear_wifi_reconfig()
            .await
            .map_err(|e| InitialSetupError::UnexpectedFailure(e.to_string()))
    }

    async fn captive_portal_redirect_host(&self) -> Option<String> {
        lock(&self.captive_portal_host).clone()
    }

    async fn setup_ap_up(&self) -> bool {
        *self.provisioning.watch_setup_ap_active().borrow()
    }

    async fn setup_ap_client(&self) -> SetupApClient {
        // A down AP may leave the real radio without an answer.
        if !self.setup_ap_up().await {
            return SetupApClient::Unknown;
        }
        let reading = *lock(&self.setup_ap_client);
        match reading {
            ClientReading::Joined => SetupApClient::Joined,
            ClientReading::Absent => SetupApClient::Absent,
            ClientReading::Hangs => std::future::pending().await,
        }
    }

    fn cable_parks_setup_ap(&self) -> bool {
        self.wifi == Some(SetupApOwner::Platform)
    }

    fn subscribe_wifi_events(&self) -> broadcast::Receiver<WifiEvent> {
        self.wifi_event_sender.subscribe()
    }
}

impl NetworkManager for MockNetworkManager {
    fn wifi(&self) -> Option<&dyn WifiControl> {
        self.wifi.map(|_| self as &dyn WifiControl)
    }

    fn provisioning(&self) -> &dyn ProvisioningState {
        &self.provisioning
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::JoinStop;
    use bmc_net_types::network::BmcState;

    fn block_on<F: std::future::Future>(future: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("BUG: failed to build test runtime")
            .block_on(future)
    }

    #[test]
    fn a_failing_first_join_leaves_the_device_in_its_setup() {
        block_on(async {
            let mock = MockNetworkManager::with_provisioning(true, false).with_failing_join();
            let joined = mock
                .wifi_initial_setup(
                    WifiNetworkConfig {
                        ssid: "Home".to_owned(),
                        password: Some("pass".to_owned()),
                        encryption: EncryptionType::Wpa2,
                    },
                    JoinCancel::never(),
                )
                .await;
            assert!(
                matches!(joined, Err(InitialSetupError::WifiConnectionFailure(_))),
                "{joined:?}"
            );
            assert_eq!(
                mock.provisioning().device_state().await,
                BmcState::FactoryDefault
            );
        });
    }

    /// Asks `mock` to join Office, cancelled `how` while the join waits for its network.
    async fn office_cancelled(mock: &MockNetworkManager, how: JoinStop) -> anyhow::Result<()> {
        let (canceller, cancel) = JoinCancel::new();
        let joining = mock.wifi_save_and_connect(
            "Office".to_owned(),
            Some("wrong".to_owned()),
            EncryptionType::Wpa2,
            cancel,
        );
        let cancelling = async {
            tokio::task::yield_now().await;
            canceller.cancel(how);
        };
        tokio::join!(joining, cancelling).0
    }

    #[test]
    fn a_join_cancelled_while_it_waits_ends_cancelled() {
        block_on(async {
            for how in [JoinStop::Stop, JoinStop::Switch] {
                let mock = MockNetworkManager::default().with_join_gate(Arc::default());
                let joined = office_cancelled(&mock, how).await;
                let err = joined.expect_err("a cancelled join is no success");
                assert_eq!(JoinCancelled::of(&err), Some(how));
            }
        });
    }

    #[test]
    fn a_join_cancelled_while_it_waits_remembers_nothing() {
        block_on(async {
            let mock = MockNetworkManager::default()
                .with_saved_station("Home")
                .with_join_gate(Arc::default());
            let _ = office_cancelled(&mock, JoinStop::Stop).await;
            let saved = mock.saved_network_config("Office").await;
            assert!(matches!(saved, Ok(None)), "{saved:?}");
        });
    }

    #[test]
    fn a_first_join_cancelled_while_it_waits_stays_in_the_setup() {
        block_on(async {
            let mock =
                MockNetworkManager::with_provisioning(true, false).with_join_gate(Arc::default());
            let (canceller, cancel) = JoinCancel::new();
            canceller.cancel(JoinStop::Stop);
            let config = WifiNetworkConfig {
                ssid: "Home".to_owned(),
                password: None,
                encryption: EncryptionType::None,
            };
            let joined = mock.wifi_initial_setup(config, cancel).await;
            assert!(
                matches!(joined, Err(InitialSetupError::Cancelled(JoinStop::Stop))),
                "{joined:?}"
            );
            assert_eq!(
                mock.provisioning().device_state().await,
                BmcState::FactoryDefault
            );
        });
    }

    #[test]
    fn a_scan_after_the_failing_ones_finds_networks() {
        block_on(async {
            let mock = MockNetworkManager::default().with_failing_scans(2);
            let failed = [mock.scan().await.is_err(), mock.scan().await.is_err()];
            let found = mock.scan().await.map(|items| items.is_empty());
            assert_eq!((failed, found.ok()), ([true, true], Some(false)));
        });
    }

    #[test]
    fn the_setup_ap_follows_the_provisioning_watch() {
        block_on(async {
            let mock = MockNetworkManager::with_provisioning(true, false);
            assert!(mock.setup_ap_up().await, "factory default runs the AP");
            mock.provisioning().publish_setup_ap_active(false);
            assert!(!mock.setup_ap_up().await);
        });
    }

    #[test]
    fn setters_and_provisioning_transitions_are_observable() {
        block_on(async {
            let mock = MockNetworkManager {
                provisioning: MockProvisioningState::new(true, false),
                ..MockNetworkManager::default()
            };

            // Hostname setter is observable.
            mock.set_hostname("deck".to_owned())
                .await
                .expect("set hostname");
            assert_eq!(mock.hostname().await.as_deref(), Some("deck"));

            // The provisioning state machine advances observably, and mirrors
            // the device's FactoryDefault -> SetupPending -> Operational path.
            assert_eq!(
                mock.provisioning().device_state().await,
                BmcState::FactoryDefault
            );
            mock.provisioning().advance().await.expect("advance");
            assert_eq!(
                mock.provisioning().device_state().await,
                BmcState::SetupPending
            );
            mock.provisioning().advance().await.expect("advance");
            assert_eq!(
                mock.provisioning().device_state().await,
                BmcState::Operational
            );
        });
    }
}
