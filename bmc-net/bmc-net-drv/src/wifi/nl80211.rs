// Copyright (C) 2024  Braiins Systems s.r.o.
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

use anyhow::{Context, Result, anyhow, bail};
use async_trait::async_trait;
use bmc_net_types::wifi::{EncryptionType, WifiMode, WifiScanItem, WifiStatus};
use log::{debug, warn};
use scanner::WifiScanner;
use serde::Deserialize;
use serde_json::json;
use sta::WifiSta;
use std::fmt::Debug;
use tokio::sync::Mutex;
use tokio::task::JoinHandle;
use tokio::time::{self, Duration, Instant, MissedTickBehavior};
use wl_nl80211::Nl80211Handle;

use super::join::{JoinCancel, JoinCancelled, Rollback, Waited, settle, wait_or_cancel};
use super::uci::{
    HtMode, SavedStation, UciHelper, map_uci_iface_to_wifi_status, pick_reported_status,
};
use super::utils::{
    ATTEMPTS_TO_ACTIVATE_AP, ATTEMPTS_TO_GET_IP, CommandUtils, WifiCommand, WifiUtils,
    filter_empty_ssid, filter_unsupported_enc, has_ipv4_address, mark_connected,
    station_authorized_on, station_dump_on, wait_for_address, wait_for_interface_up,
    wait_for_station_authorized, wait_for_wireless_config,
};
use super::{SharedCache, WifiDriver};
use crate::WIRELESS_CONFIG_FILE_PATH;

mod bss;
mod clients;
mod scan_dump;
mod scanner;
mod sta;

const WIFI_AP_CHANNEL: u32 = 1;
// Default beaconing interval in hostapd is 100, but that's too short which leads
// to clients being disconnected during wifi scanning in APSTA mode.
const WIFI_AP_BEACON_INTERVAL: u32 = 500;

pub struct OpenwrtWifiManager {
    scan_result_list: Mutex<SharedCache<Vec<WifiScanItem>>>,
    wifi_status_cache: Mutex<SharedCache<Vec<WifiStatus>>>,
    wlan_dev_syspath: String,
    nl80211_handle: Nl80211Handle,
    nl80211_task_handle: JoinHandle<()>,
}

#[expect(clippy::missing_fields_in_debug)]
impl Debug for OpenwrtWifiManager {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OpenwrtWifiManager")
            .field("wlan_dev_syspath", &self.wlan_dev_syspath)
            .finish()
    }
}

impl OpenwrtWifiManager {
    const WIFI_INTERACTION_DELAY: Duration = Duration::from_secs(5);

    pub fn new(wlan_dev_syspath: &str) -> anyhow::Result<Self> {
        let (connection, nl80211_handle, _) = wl_nl80211::new_connection()?;
        let nl80211_task_handle = tokio::spawn(connection);

        Ok(Self {
            scan_result_list: Mutex::new(SharedCache::new(Self::WIFI_INTERACTION_DELAY)),
            wifi_status_cache: Mutex::new(SharedCache::new(Self::WIFI_INTERACTION_DELAY)),
            wlan_dev_syspath: wlan_dev_syspath.to_owned(),
            nl80211_handle,
            nl80211_task_handle,
        })
    }

    pub async fn get_phy_macaddress(&self) -> anyhow::Result<String> {
        let phy = WifiUtils::get_phy_path_by_syspath(&self.wlan_dev_syspath).await?;
        let mac = tokio::fs::read_to_string(phy.join("macaddress"))
            .await
            .map_err(|e| {
                anyhow!(
                    "Could not obtain phy's macaddress at {}/macaddress: {e}",
                    phy.display()
                )
            })?
            .trim()
            .to_owned();

        Ok(mac)
    }

    async fn get_wifi_filtered_scan_list(
        handle: &Nl80211Handle,
        device: &str,
    ) -> Result<Vec<WifiScanItem>> {
        Ok(WifiScanner::wifi_scan(handle, device)
            .await?
            .into_iter()
            .filter(filter_unsupported_enc)
            .filter(filter_empty_ssid)
            .collect())
    }

    async fn configure_wifi_iface(
        &self,
        mode: WifiMode,
        ssid: String,
        password: Option<String>,
        encryption: EncryptionType,
    ) -> Result<(), anyhow::Error> {
        let uci = UciHelper::new(&self.wlan_dev_syspath);
        uci.wifi_iface_disable_all().await?;
        uci.wifi_iface_configure(mode, ssid, encryption, password.unwrap_or_default())
            .await?;

        uci.save_changes().await
    }

    /// After a join that did not end on its network, save the station that was active before
    /// back as the enabled one, and with `bring_up` put it back on the air and wait for it,
    /// so a typo in an SSID or a password does not leave the device offline.
    /// A join replacing this one ends that wait: it reconfigures the radio itself.
    /// Errors are logged: the caller reports how the join ended itself.
    async fn restore_station(
        &self,
        previous: Option<SavedStation>,
        attempted: &str,
        bring_up: bool,
        cancel: &JoinCancel,
    ) {
        let Some(previous) = previous else {
            return;
        };
        let previous_ssid = previous.ssid().to_owned();
        let uci = UciHelper::new(&self.wlan_dev_syspath);
        let saved = async {
            uci.restore_station(previous).await?;
            uci.save_changes().await
        }
        .await;
        let restored = match saved {
            Ok(()) if bring_up => self.enable_radio(true).await,
            restored => restored,
        };
        if let Err(e) = restored {
            warn!(
                "Leaving {attempted}, the previous station {previous_ssid} could not be restored: {e:#}"
            );
            return;
        }
        if !bring_up {
            debug!(
                "Leaving {attempted} for another join; saved the previous station {previous_ssid} back"
            );
            return;
        }
        // Any session counts: the attempt's reload already ended the one from before it.
        tokio::select! {
            () = cancel.switched() => {
                debug!("Another join replaces the restore of {previous_ssid}");
            }
            joined = self.wait_until_joined(&previous_ssid, None) => match joined {
                Ok(()) => warn!("Left {attempted}; restored the previous station {previous_ssid}"),
                Err(e) => warn!(
                    "Left {attempted}; the previous station {previous_ssid} is configured again but not back on its network: {e:#}"
                ),
            },
        }
    }

    /// Joins `ssid`, putting back the station from before where the join fails or is stopped.
    async fn join_station(
        &self,
        ssid: String,
        password: Option<String>,
        encryption: EncryptionType,
        cancel: JoinCancel,
    ) -> Result<()> {
        if let Some(how) = cancel.stopped() {
            return Err(JoinCancelled(how).into());
        }
        let uci = UciHelper::new(&self.wlan_dev_syspath);
        // Remember the station we are leaving so a failed join can put it back,
        // and the section the attempt overwrites, so a wrong password is not remembered.
        let previous = uci.saved_station().await;
        let attempted_before = uci.station(&ssid).await?;
        let unchanged = previous
            .as_ref()
            .is_some_and(|saved| saved.matches(&ssid, password.as_deref(), encryption));
        if unchanged && self.station_authorized_now(&ssid).await {
            debug!("The station is already joined to {ssid} with this config");
            return match wait_or_cancel(self.wait_until_joined(&ssid, None), &cancel).await {
                Waited::Joined => Ok(()),
                Waited::Failed(e) => Err(e),
                Waited::Cancelled(how) => Err(JoinCancelled(how).into()),
            };
        }
        self.configure_wifi_iface(WifiMode::Station, ssid.clone(), password, encryption)
            .await?;
        let reloaded_at = Instant::now();
        self.enable_radio(true).await?;
        // Rewriting an unchanged config may not re-associate, so a session from
        // before the reload is the one asked for; otherwise it is the one the reload ends.
        let since = (!unchanged).then_some(reloaded_at);
        let waited = wait_or_cancel(self.wait_until_joined(&ssid, since), &cancel).await;
        let rollback = StationRollback {
            manager: self,
            attempted: &ssid,
            attempted_before,
            previous,
            cancel: &cancel,
        };
        settle(waited, &rollback).await
    }

    async fn station_authorized_now(&self, ssid: &str) -> bool {
        match WifiUtils::get_device_by_syspath(&self.wlan_dev_syspath).await {
            Ok(device) => station_authorized_on(&device, ssid).await,
            Err(_) => false,
        }
    }

    /// Waits until the station is authorized on `ssid` and holds an address.
    /// The netdev is looked up on every poll: a reload of this USB radio
    /// removes it for seconds and brings it back under a new name.
    async fn wait_until_joined(&self, ssid: &str, since: Option<Instant>) -> Result<()> {
        let syspath = self.wlan_dev_syspath.as_str();
        wait_for_station_authorized(
            || async move {
                let device = WifiUtils::get_device_by_syspath(syspath).await.ok()?;
                station_dump_on(&device, ssid).await
            },
            ssid,
            ATTEMPTS_TO_GET_IP,
            since,
        )
        .await?;
        wait_for_address(
            || async move {
                match WifiUtils::get_device_by_syspath(syspath).await {
                    Ok(device) => has_ipv4_address(device).await,
                    Err(_) => false,
                }
            },
            ATTEMPTS_TO_GET_IP,
        )
        .await
    }

    async fn configure_radio_for_ap(&self) -> Result<(), anyhow::Error> {
        let uci = UciHelper::new(&self.wlan_dev_syspath);
        uci.wifi_radio_configure_ap_channel(WIFI_AP_CHANNEL).await?;
        uci.wifi_radio_configure_beacon_int(WIFI_AP_BEACON_INTERVAL)
            .await?;
        uci.wifi_radio_configure_ht_mode(HtMode::NoHt).await?;
        uci.save_changes().await
    }

    async fn get_status_all(
        nl80211_handle: Nl80211Handle,
        wlan_dev_syspath: String,
    ) -> Result<Vec<WifiStatus>> {
        // Saved config first: with the radio disabled netifd deletes the VIF, so
        // there is no netdev to ask and the status is the config with
        // `enabled: false` rather than an error.
        let uci = UciHelper::new(&wlan_dev_syspath);
        let (radio_enabled, wifi_ifaces) = uci.radio_state_with_ifaces().await?;
        let sta_link_state = match WifiUtils::get_device_by_syspath(&wlan_dev_syspath).await {
            Ok(device) => WifiSta::link_details(nl80211_handle, &device)
                .await
                .inspect_err(|e| debug!("Unable to get WiFi STA link details: {e}"))
                .ok(),
            Err(e) => {
                debug!("No WiFi netdev, reporting the saved config only: {e}");
                None
            }
        };
        let wifi_statuses = wifi_ifaces
            .into_iter()
            .map(|iface| map_uci_iface_to_wifi_status(iface, sta_link_state.clone(), radio_enabled))
            .collect();

        Ok(wifi_statuses)
    }
}

#[async_trait]
impl WifiDriver for OpenwrtWifiManager {
    async fn ap_ssid(&self) -> Option<String> {
        let uci = UciHelper::new(&self.wlan_dev_syspath);
        let config = uci.wifi_iface_find_enabled().await?;

        if config.mode == WifiMode::Ap {
            Some(config.ssid)
        } else {
            None
        }
    }

    async fn ap_has_client(&self) -> Result<bool> {
        let device = WifiUtils::get_device_by_syspath(&self.wlan_dev_syspath).await?;
        // The live mode, not the saved one: an AP written to the config
        // is still a station until the reload switches the radio.
        let mode = radio_mode(&device).await?;
        if !clients::lists_clients(&mode).with_context(|| format!("reading {device}'s clients"))? {
            return Ok(false);
        }
        clients::any_associated(&device).await
    }

    async fn sta_ssid(&self) -> Option<String> {
        let uci = UciHelper::new(&self.wlan_dev_syspath);
        let config = uci.wifi_iface_find_enabled().await?;

        if config.mode == WifiMode::Station {
            Some(config.ssid)
        } else {
            None
        }
    }

    async fn wifi_device_name(&self) -> Result<String, anyhow::Error> {
        WifiUtils::get_device_by_syspath(&self.wlan_dev_syspath).await
    }

    async fn enable_radio(&self, enable: bool) -> Result<()> {
        let uci = UciHelper::new(&self.wlan_dev_syspath);
        uci.wifi_radio_enable(enable).await?;
        uci.save_changes().await?;
        WifiCommand::reload().await
    }

    async fn wait_for_ap_active(&self) -> Result<()> {
        wait_for_ap_active(&self.wlan_dev_syspath, ATTEMPTS_TO_ACTIVATE_AP).await?;
        // hostapd reports the AP enabled about a second
        // before netifd brings the `wifi_ap` interface up with its address.
        // dnsmasq's DHCP range for the AP depends on that address
        // (`dhcp_add` returns early without a device),
        // so the raise is only complete once netifd says so.
        wait_for_interface_up(WifiMode::Ap.to_uci_network(), ATTEMPTS_TO_ACTIVATE_AP).await
    }

    async fn configure_ap_mode(
        &self,
        ssid: String,
        password: Option<String>,
        encryption: EncryptionType,
    ) -> Result<()> {
        self.configure_radio_for_ap().await?;
        self.configure_wifi_iface(WifiMode::Ap, ssid, password, encryption)
            .await?;
        // The UCI writes above are inert until a reload; enabling the radio
        // last keeps that to a single one.
        self.enable_radio(true).await
    }

    async fn stop_ap(&self) -> Result<()> {
        // Disable only AP-mode sections: a station enabled by `save_and_connect`
        // must survive tearing down the setup AP, otherwise stopping the AP
        // right after a successful reconfiguration drops connectivity.
        let uci = UciHelper::new(&self.wlan_dev_syspath);
        uci.wifi_iface_disable_by_mode(WifiMode::Ap).await?;
        uci.save_changes().await?;
        WifiCommand::reload().await
    }

    async fn save_and_connect(
        &self,
        ssid: String,
        password: Option<String>,
        encryption: EncryptionType,
        cancel: JoinCancel,
    ) -> Result<()> {
        let joined = self.join_station(ssid, password, encryption, cancel).await;
        // A status read during the join or the restore would otherwise be served for seconds after it.
        self.wifi_status_cache.lock().await.clear();
        joined
    }

    async fn station_credentials(
        &self,
        ssid: &str,
    ) -> Result<Option<(Option<String>, EncryptionType)>> {
        let uci = UciHelper::new(&self.wlan_dev_syspath);
        Ok(uci
            .station(ssid)
            .await?
            .map(|station| station.credentials()))
    }

    async fn forget_station(&self, ssid: &str) -> Result<()> {
        let uci = UciHelper::new(&self.wlan_dev_syspath);
        let was_enabled = uci.forget_station(ssid).await?;
        uci.save_changes().await?;
        self.wifi_status_cache.lock().await.clear();
        if was_enabled {
            WifiCommand::reload().await?;
        }
        Ok(())
    }

    async fn scan(&self) -> Result<Vec<WifiScanItem>> {
        let device = WifiUtils::get_device_by_syspath(&self.wlan_dev_syspath).await?;
        let handle = self.nl80211_handle.clone();
        let mut items = self
            .scan_result_list
            .lock()
            .await
            .cached_or_else(Box::pin(async move {
                Self::get_wifi_filtered_scan_list(&handle, &device).await
            }))
            .await?;
        mark_connected(&mut items, self.sta_ssid().await);
        Ok(items)
    }

    async fn status(&self) -> Result<WifiStatus> {
        pick_reported_status(&self.status_all().await?).ok_or_else(|| {
            anyhow!("No WiFi interface configured. Please check your configuration.")
        })
    }

    async fn status_all(&self) -> Result<Vec<WifiStatus>> {
        let wlan_dev_syspath = self.wlan_dev_syspath.clone();
        let nl80211_handle = self.nl80211_handle.clone();
        self.wifi_status_cache
            .lock()
            .await
            .cached_or_else::<anyhow::Error>(Box::pin(async move {
                Self::get_status_all(nl80211_handle, wlan_dev_syspath).await
            }))
            .await
    }

    async fn reset_config(&self, keep_stations: bool) -> Result<()> {
        let kept = if keep_stations {
            UciHelper::new(&self.wlan_dev_syspath).stations().await?
        } else {
            Vec::new()
        };
        debug!(
            "Removing wireless config, keeping {} saved stations",
            kept.len()
        );
        match tokio::fs::remove_file(WIRELESS_CONFIG_FILE_PATH).await {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                debug!("File {WIRELESS_CONFIG_FILE_PATH} not found");
            }
            Err(e) => bail!("Unable to remove wireless config: {e}"),
        }
        WifiCommand::config().await?;
        wait_for_wireless_config().await?;
        let uci = UciHelper::new(&self.wlan_dev_syspath);
        uci.add_stations(kept).await?;
        uci.save_changes().await
    }
}

/// What undoes a join of `attempted` on this radio.
struct StationRollback<'a> {
    manager: &'a OpenwrtWifiManager,
    attempted: &'a str,
    /// The attempted network's saved section before the join wrote it, `None` where it had none.
    attempted_before: Option<SavedStation>,
    /// The station the join left.
    previous: Option<SavedStation>,
    cancel: &'a JoinCancel,
}

impl Rollback for StationRollback<'_> {
    async fn put_back(&self) {
        let put_back = async {
            let uci = UciHelper::new(&self.manager.wlan_dev_syspath);
            uci.put_back_station(self.attempted, self.attempted_before.clone())
                .await?;
            uci.save_changes().await
        };
        if let Err(e) = put_back.await {
            warn!(
                "Cannot put back the saved {} after leaving its join: {e:#}",
                self.attempted
            );
        }
    }

    async fn restore(&self, bring_up: bool) {
        self.manager
            .restore_station(self.previous.clone(), self.attempted, bring_up, self.cancel)
            .await;
    }
}

/// Mode string `iwinfo` reports for an interface beaconing as an access point;
/// the same spelling the scan filter matches on.
const IWINFO_AP_MODE: &str = "Master";

const AP_ACTIVE_WAIT_INTERVAL: Duration = Duration::from_secs(1);

#[derive(Deserialize)]
struct IwinfoInfo {
    mode: String,
}

/// The mode `iwinfo` reports `device` in right now, [`IWINFO_AP_MODE`] for an access point.
async fn radio_mode(device: &str) -> Result<String> {
    let param = json!({ "device": device }).to_string();
    let output = CommandUtils::call_ubus_cmd(&["call", "iwinfo", "info", &param]).await?;
    Ok(serde_json::from_str::<IwinfoInfo>(&output)?.mode)
}

/// Polls `iwinfo` until the device under `syspath` reports it is beaconing as
/// an access point.
///
/// The device name is resolved on every attempt: right after a reload the
/// netdev is legitimately absent (a USB radio re-binds for seconds) and it may
/// come back under a different name, so a one-shot resolve fails a revert that
/// would have succeeded moments later.
///
/// Individual query failures are retried rather than propagated: right after a
/// reload the interface is legitimately absent or mid-reconfiguration, so one
/// failed call says nothing about the eventual outcome.
///
/// Exhausting every attempt is a failure either way: an interface that never
/// answered `iwinfo` for the whole window is not one a client can join, and
/// reporting it as up would only move the failure to the phone trying to
/// associate.
async fn wait_for_ap_active(syspath: &str, attempts: u8) -> Result<()> {
    let mut interval = time::interval(AP_ACTIVE_WAIT_INTERVAL);
    interval.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let mut mode_observed = false;

    for i in 0..attempts {
        interval.tick().await;
        debug!("Waiting for the AP under {syspath} to broadcast. Attempt {i}/{attempts}");

        let device = match WifiUtils::get_device_by_syspath(syspath).await {
            Ok(device) => device,
            Err(e) => {
                debug!("WiFi device not present yet: {e}");
                continue;
            }
        };
        match radio_mode(&device).await {
            Ok(mode) if mode == IWINFO_AP_MODE => return Ok(()),
            Ok(mode) => {
                mode_observed = true;
                debug!("{device} is in mode {mode}, waiting for AP");
            }
            Err(e) => debug!("Unable to read iwinfo info for {device}: {e:#}"),
        }
    }

    if mode_observed {
        bail!("Access point under {syspath} did not start broadcasting")
    }
    bail!("Access point under {syspath} never answered iwinfo, it is not up")
}

impl Drop for OpenwrtWifiManager {
    fn drop(&mut self) {
        self.nl80211_task_handle.abort();
    }
}
