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

//! The Wi-Fi state the settings tray shows, on a Wi-Fi-only board.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use bmc_net::{NetworkManager, WifiControl};
use bmc_net_types::network::{BmcState, WifiData};
use bmc_net_types::wifi::WifiMode;
use tokio::sync::Notify;
use tokio::time::{Duration, Instant};
use tracing::{debug, info, warn};

use crate::compositor::{Compositor, WifiState, WifiStatus};
use crate::initial_setup::JoinLock;
use crate::manager::BmcManager;

#[cfg(test)]
mod tests;

/// How often the reporter reads the radio between the changes it is told of.
const POLL: Duration = Duration::from_secs(3);

/// Auto-join's next attempt: the network it tries first, and when.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RetryPlan {
    pub(crate) ssid: String,
    pub(crate) due: Instant,
}

/// What auto-join plans, shared with the reporter.
#[derive(Debug, Default)]
pub(crate) struct WifiActivity {
    retry: Mutex<Option<RetryPlan>>,
    /// The network an auto-join round under way is after, through its scan and between its joins.
    attempting: Mutex<Option<String>>,
    /// Whether a round someone asked for is under way, looking for a network before it joins one.
    looking: AtomicBool,
    retry_now: Notify,
    changed: Notify,
}

impl WifiActivity {
    pub(crate) fn set_retry(&self, plan: Option<RetryPlan>) {
        let mut retry = self.retry.lock().unwrap_or_else(PoisonError::into_inner);
        if *retry != plan {
            *retry = plan;
            self.changed.notify_one();
        }
    }

    pub(crate) fn retry(&self) -> Option<RetryPlan> {
        self.retry
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub(crate) fn set_attempting(&self, ssid: Option<String>) {
        let mut attempting = self
            .attempting
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if *attempting != ssid {
            *attempting = ssid;
            self.changed.notify_one();
        }
    }

    pub(crate) fn attempting(&self) -> Option<String> {
        self.attempting
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub(crate) fn set_looking(&self, looking: bool) {
        if self.looking.swap(looking, Ordering::AcqRel) != looking {
            self.changed.notify_one();
        }
    }

    pub(crate) fn looking(&self) -> bool {
        self.looking.load(Ordering::Acquire)
    }

    pub(crate) fn request_retry_now(&self) {
        self.retry_now.notify_one();
    }

    pub(crate) async fn retry_now_requested(&self) {
        self.retry_now.notified().await;
    }
}

/// What the Wi-Fi state is computed from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Inputs {
    pub(crate) state: BmcState,
    /// The setup hotspot's SSID while it is up.
    pub(crate) setup_ap: Option<String>,
    pub(crate) joining: Option<String>,
    pub(crate) looking: bool,
    /// The network the station is on with an address.
    pub(crate) connected: Option<String>,
    pub(crate) retry: Option<RetryPlan>,
}

/// The state the tray shows for `inputs` at `now`.
/// A join in progress wins over the hotspot it takes down.
pub(crate) fn status(inputs: &Inputs, now: Instant) -> WifiStatus {
    let (state, ssid, retry_in) = if let Some(ssid) = &inputs.joining {
        (WifiState::Joining, ssid.clone(), Duration::ZERO)
    } else if inputs.looking {
        (WifiState::Looking, String::new(), Duration::ZERO)
    } else if let Some(ssid) = inputs.setup_ap.as_ref().filter(|_| in_setup(inputs.state)) {
        (WifiState::Hotspot, ssid.clone(), Duration::ZERO)
    } else if let Some(ssid) = &inputs.connected {
        (WifiState::Connected, ssid.clone(), Duration::ZERO)
    } else if let Some(plan) = &inputs.retry {
        (
            WifiState::Retrying,
            plan.ssid.clone(),
            whole_seconds_until(plan.due, now),
        )
    } else {
        (WifiState::Offline, String::new(), Duration::ZERO)
    };
    WifiStatus {
        state,
        ssid,
        retry_in,
    }
}

fn in_setup(state: BmcState) -> bool {
    match state {
        BmcState::FactoryDefault | BmcState::WifiReconfiguration => true,
        BmcState::SetupPending | BmcState::Operational | BmcState::Unsupported => false,
    }
}

fn whole_seconds_until(due: Instant, now: Instant) -> Duration {
    let left = due.saturating_duration_since(now);
    let seconds = left.as_secs() + u64::from(left.subsec_nanos() > 0);
    Duration::from_secs(seconds)
}

/// Sends the tray the Wi-Fi state whenever it changes, for as long as the board runs.
pub(crate) fn spawn_reporter<T: BmcManager + 'static>(
    compositor: Arc<dyn Compositor>,
    manager: Arc<T>,
    activity: Arc<WifiActivity>,
    joins: JoinLock,
) {
    tokio::spawn(async move {
        let mut setup_ap_active = manager
            .network_manager()
            .provisioning()
            .watch_setup_ap_active();
        let mut sent: Option<(WifiState, String, Option<Instant>)> = None;
        loop {
            let network = manager.network_manager();
            let Some(wifi) = network.wifi() else {
                return;
            };
            let inputs = read_inputs(network, wifi, &activity, &joins).await;
            let report = status(&inputs, Instant::now());
            let due = (report.state == WifiState::Retrying)
                .then(|| inputs.retry.as_ref().map(|plan| plan.due))
                .flatten();
            let key = (report.state, report.ssid.clone(), due);
            if sent.as_ref() != Some(&key) {
                debug!(?report, "Wi-Fi status changed");
                if let Err(err) = compositor.broadcast_wifi_status(report) {
                    warn!(%err, "cannot send the Wi-Fi status");
                }
                sent = Some(key);
            }
            tokio::select! {
                () = tokio::time::sleep(POLL) => {}
                () = activity.changed.notified() => {}
                () = joins.changed() => {}
                changed = setup_ap_active.changed() => {
                    if changed.is_err() {
                        return;
                    }
                }
            }
        }
    });
}

async fn read_inputs(
    network: &dyn NetworkManager,
    wifi: &dyn WifiControl,
    activity: &WifiActivity,
    joins: &JoinLock,
) -> Inputs {
    let state = network.provisioning().device_state().await;
    let setup_ap = if in_setup(state) && wifi.setup_ap_up().await {
        wifi.ap_ssid().await
    } else {
        None
    };
    Inputs {
        state,
        setup_ap,
        // A stopped join goes nowhere, even where auto-join's round is still after its network.
        joining: if joins.holds_a_join() {
            joins.joining()
        } else {
            activity.attempting()
        },
        looking: activity.looking(),
        connected: connected_station(wifi).await,
        retry: activity.retry(),
    }
}

/// The network the station is on, `None` while it has no address there or the radio cannot say.
pub(crate) async fn connected_station(wifi: &dyn WifiControl) -> Option<String> {
    match wifi.status().await {
        Ok(data) => connected_network(data),
        Err(err) => {
            debug!(error = %format_args!("{err:#}"), "cannot read the Wi-Fi status");
            None
        }
    }
}

/// The network the radio is associated with while the station has an address,
/// the configured one where the driver reads no link: a join writes that before the radio gets there.
fn connected_network(data: WifiData) -> Option<String> {
    let configuration = data.status.configuration?;
    if configuration.mode != WifiMode::Station || data.iface.ip.is_none() {
        return None;
    }
    Some(
        data.status
            .sta_link_state
            .map_or(configuration.ssid, |link| link.ssid),
    )
}

/// Whether the device remembers a station network to leave the hotspot for.
pub(crate) async fn has_saved_network(wifi: &dyn WifiControl) -> bool {
    match wifi.saved_networks().await {
        Ok(saved) => saved.iter().any(|network| {
            network
                .configuration
                .as_ref()
                .is_some_and(|config| config.mode == WifiMode::Station && !config.ssid.is_empty())
        }),
        Err(err) => {
            warn!(error = %format_args!("{err:#}"), "cannot read the saved Wi-Fi networks");
            false
        }
    }
}

/// Leaves the setup hotspot for the saved networks. Returns whether it did.
/// Ignored on a device that remembers none, which would be left with no way online.
pub(crate) async fn leave_hotspot(wifi: &dyn WifiControl) -> bool {
    if !has_saved_network(wifi).await {
        warn!("stop_wifi_hotspot ignored: no saved Wi-Fi network to leave the hotspot for");
        return false;
    }
    info!("leaving the setup hotspot for the saved Wi-Fi networks");
    if let Err(err) = wifi.exit_wifi_reconfiguration().await {
        warn!(%err, "cannot leave the setup hotspot");
        return false;
    }
    true
}
