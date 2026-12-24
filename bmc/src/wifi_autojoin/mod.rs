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

//! Keeps a Wi-Fi-only board online with the networks it remembers, as a phone does.
//!
//! Offline for a while, the board joins the best remembered network in range,
//! and after a few minutes with none it opens the Wi-Fi list on its screen,
//! where it keeps joining what it can. It never raises the setup hotspot by itself.
//! While a hotspot someone opened is up, it looks for a remembered network now and then
//! and goes back to it once nobody is on the hotspot.
//!
//! The radio is the only one, and the hotspot goes down whenever the station
//! searches, so the two take turns rather than run together.

use std::collections::HashSet;
use std::net::IpAddr;
use std::sync::Arc;

use bmc_net::{JoinCancelled, WifiControl};
use bmc_net_types::network::BmcState;
use bmc_net_types::wifi::{WifiMode, WifiScanItem, WifiStatus};
use bmc_platform::HardwareProfile;
use tokio::time::{Duration, Instant};
use tracing::{debug, info, warn};

use crate::initial_setup::{InitialSetup, JoinSource};
use crate::manager::BmcManager;
use crate::wifi_setup::SetupJoin;
use crate::wifi_status::{RetryPlan, WifiActivity};
use bmc_upgrade::firmware::FirmwareIndex;

#[cfg(test)]
mod tests;

/// How often the board looks at its uplink.
const TICK: Duration = Duration::from_secs(10);
/// How long the board waits out a drop before it looks for another network:
/// a router restarting or a station roaming comes back by itself.
const OFFLINE_GRACE: Duration = Duration::from_secs(30);
/// The waits between rounds that found no network to join, the last one repeating.
const RETRY_BACKOFF: [Duration; 4] = [
    Duration::from_secs(30),
    Duration::from_secs(60),
    Duration::from_secs(120),
    Duration::from_secs(300),
];
/// The wait after a round whose scan failed: the radio comes back by itself,
/// as its interface does some 20 s after the setup hotspot goes down.
const SCAN_RETRY: Duration = Duration::from_secs(5);
/// How long a round someone asked for keeps scanning, [`SCAN_RETRY`] apart,
/// a radio not ready yet: long enough for the interface to come back.
const ASKED_SCAN_PATIENCE: Duration = Duration::from_secs(30);
/// How long the board stays offline before it opens the on-screen Wi-Fi list.
const LIST_AFTER: Duration = Duration::from_secs(180);
/// Between the hotspot's looks for a remembered network.
const HOTSPOT_RETRY: Duration = Duration::from_secs(120);
/// How long the hotspot waits before its first look,
/// so the board does not leave the setup someone started while they read it.
const HOTSPOT_IDLE: Duration = Duration::from_secs(600);

/// What the board does about its uplink on one tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    Wait,
    /// Join the best remembered network in range.
    Join,
    /// Open the Wi-Fi list on a screen that shows one.
    /// Never the setup hotspot: an open access point raised because the network went away
    /// would let anyone nearby point the board at a network of their own.
    OpenList,
    /// From the hotspot someone opened, go back to a remembered network in range.
    Rejoin,
}

/// What started a [`Step::Join`] round.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Trigger {
    /// Someone asked for it: the tray shows it looking, and it waits for a radio not ready to scan.
    Asked,
    /// The policy's timers.
    Due,
}

/// How a [`Step::Join`] round ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum JoinRound {
    Joined,
    /// The scan worked, and no remembered network in range joined.
    NothingJoined,
    /// The radio could not scan, so the round never got to look.
    ScanFailed,
}

/// A scan the radio could not run, logged where it failed.
#[derive(Debug)]
struct ScanFailed;

/// Whether the station is on its network, as the board reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Uplink {
    Online,
    Offline,
}

/// The timers behind [`Step`], kept apart from the radio so they can be tested.
#[derive(Debug, Default)]
pub(crate) struct Policy {
    offline_since: Option<Instant>,
    next_join: Option<Instant>,
    failed_rounds: usize,
    /// When the hotspot's next look for a network is due; `None` outside the hotspot.
    next_rejoin: Option<Instant>,
    /// Whether someone asked for the next join round to run at once.
    join_now: bool,
    /// Whether this offline stretch has had its Wi-Fi list opened,
    /// which stays open while the board joins on as before.
    setup_opened: bool,
}

impl Policy {
    /// The step for a board in `state` whose station reads `uplink`, at `now`.
    pub(crate) fn step(&mut self, state: BmcState, uplink: Uplink, now: Instant) -> Step {
        match state {
            BmcState::Operational => {
                self.leave_hotspot();
                self.operational(uplink, now)
            }
            BmcState::WifiReconfiguration => {
                self.offline_since = None;
                self.next_join = None;
                self.failed_rounds = 0;
                self.join_now = false;
                self.setup_opened = false;
                self.in_hotspot(now)
            }
            BmcState::FactoryDefault | BmcState::SetupPending | BmcState::Unsupported => {
                *self = Self::default();
                Step::Wait
            }
        }
    }

    fn operational(&mut self, uplink: Uplink, now: Instant) -> Step {
        if uplink == Uplink::Online {
            self.offline_since = None;
            self.next_join = None;
            self.failed_rounds = 0;
            self.join_now = false;
            self.setup_opened = false;
            return Step::Wait;
        }
        let since = *self.offline_since.get_or_insert(now);
        if std::mem::take(&mut self.join_now) {
            return Step::Join;
        }
        let offline = now.duration_since(since);
        if offline >= LIST_AFTER && !self.setup_opened {
            self.setup_opened = true;
            return Step::OpenList;
        }
        if offline < OFFLINE_GRACE || self.next_join.is_some_and(|at| now < at) {
            return Step::Wait;
        }
        Step::Join
    }

    fn in_hotspot(&mut self, now: Instant) -> Step {
        let due = *self.next_rejoin.get_or_insert(now + HOTSPOT_IDLE);
        if now < due {
            return Step::Wait;
        }
        self.next_rejoin = Some(now + HOTSPOT_RETRY);
        Step::Rejoin
    }

    fn leave_hotspot(&mut self) {
        self.next_rejoin = None;
    }

    /// Makes the next operational, offline step a [`Step::Join`], whatever the timers say.
    pub(crate) fn retry_now(&mut self) {
        self.join_now = true;
    }

    /// When the next [`Step::Join`] round is due, `None` unless the board is offline and operational.
    pub(crate) fn next_attempt(&self) -> Option<Instant> {
        let grace_over = self.offline_since? + OFFLINE_GRACE;
        Some(self.next_join.map_or(grace_over, |at| at.max(grace_over)))
    }

    /// When to look again before the next tick: once the next round is due.
    pub(crate) fn wake_at(&self, now: Instant) -> Option<Instant> {
        self.next_attempt().filter(|&due| due > now)
    }

    /// Records a [`Step::Join`] round that joined a network.
    pub(crate) fn joined(&mut self) {
        self.offline_since = None;
        self.next_join = None;
        self.failed_rounds = 0;
    }

    /// Records a [`Step::Join`] round that joined nothing, which puts off the next one.
    pub(crate) fn join_failed(&mut self, now: Instant) {
        let wait = RETRY_BACKOFF[self.failed_rounds.min(RETRY_BACKOFF.len() - 1)];
        self.failed_rounds += 1;
        self.next_join = Some(now + wait);
    }

    /// Records a [`Step::Join`] round whose scan failed, which looked at no network:
    /// the next one comes soon and the backoff stays where it was.
    pub(crate) fn scan_failed(&mut self, now: Instant) {
        self.next_join = Some(now + SCAN_RETRY);
    }

    /// Whether this offline stretch had its Wi-Fi list opened.
    pub(crate) fn setup_opened(&self) -> bool {
        self.setup_opened
    }

    /// Records the list this policy opened closed by the owner, or one no screen showed,
    /// still offline: it opens again once the board has waited out another offline stretch.
    pub(crate) fn setup_closed(&mut self, now: Instant) {
        self.setup_opened = false;
        self.offline_since = Some(now);
    }
}

/// The remembered networks in range, best first: the last one joined,
/// then the others by signal.
#[must_use]
pub(crate) fn candidates(saved: &[WifiStatus], in_range: &[WifiScanItem]) -> Vec<String> {
    let mut found: Vec<(&WifiStatus, i32)> = saved
        .iter()
        .filter_map(|status| {
            let config = status.configuration.as_ref()?;
            if config.mode != WifiMode::Station || config.ssid.is_empty() {
                return None;
            }
            let signal = in_range
                .iter()
                .filter(|item| item.ssid == config.ssid)
                .map(|item| item.signal_level)
                .max()?;
            Some((status, signal))
        })
        .collect();
    found.sort_by_key(|(status, signal)| (!status.enabled, -signal));
    let mut seen = HashSet::new();
    found
        .into_iter()
        .filter_map(|(status, _)| status.configuration.as_ref().map(|c| c.ssid.clone()))
        .filter(|ssid| seen.insert(ssid.clone()))
        .collect()
}

/// The network the next round tries first, as far as it can be told without a scan:
/// the one last joined if it is still saved, else the one last tried.
#[must_use]
pub(crate) fn retry_target(saved: &[WifiStatus], last_tried: Option<&str>) -> Option<String> {
    let stations = || {
        saved
            .iter()
            .filter_map(|status| Some((status, status.configuration.as_ref()?)))
            .filter(|(_, config)| config.mode == WifiMode::Station && !config.ssid.is_empty())
    };
    stations()
        .find(|(status, _)| status.enabled)
        .map(|(_, config)| config.ssid.clone())
        .or_else(|| {
            let last = last_tried?;
            stations()
                .any(|(_, config)| config.ssid == last)
                .then(|| last.to_owned())
        })
}

/// Whether Wi-Fi is the board's only way online: no cable port, and a radio.
/// Only such a board runs the policy: one with a port has another way online,
/// and its platform owns the hotspot.
pub(crate) fn wifi_only(manager: &impl BmcManager) -> bool {
    !HardwareProfile::for_product(manager.platform().product())
        .capabilities()
        .ethernet_supported
        && manager.network_manager().wifi().is_some()
}

/// Runs the policy for as long as the board runs, on a [`wifi_only`] board.
/// `list_offered` says whether the screen lists networks for an on-screen setup.
pub(crate) fn spawn<T, F>(
    manager: Arc<T>,
    setup: InitialSetup<T, F>,
    list_offered: impl Fn() -> bool + Send + 'static,
) where
    T: BmcManager + 'static,
    F: FirmwareIndex + 'static,
{
    tokio::spawn(async move {
        let activity = setup.wifi_activity();
        let mut policy = Policy::default();
        let mut address_loss = AddressLoss::default();
        let mut last_tried = None;
        let mut ticks = tokio::time::interval(TICK);
        ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            let wake_at = policy.wake_at(Instant::now());
            let mut trigger = Trigger::Due;
            tokio::select! {
                _ = ticks.tick() => {}
                () = async {
                    match wake_at {
                        Some(at) => tokio::time::sleep_until(at).await,
                        None => std::future::pending().await,
                    }
                } => {}
                () = activity.retry_now_requested() => {
                    info!("asked to look for a remembered Wi-Fi network now");
                    policy.retry_now();
                    trigger = Trigger::Asked;
                }
            }
            let network = manager.network_manager();
            let Some(wifi) = network.wifi() else {
                return;
            };
            let state = network.provisioning().device_state().await;
            let address = bmc_net::station_ip_address(network).await;
            if address_loss.read(&address) {
                setup.station_lost_its_address();
            }
            let uplink = uplink_of(&address);
            if uplink == Uplink::Online {
                setup.station_online().await;
                // Back online, a stop no longer says anything about the next round.
                drop(setup.join_lock().take_stopped());
            } else if state == BmcState::Operational
                && policy.setup_opened()
                && !setup.on_screen_setup().is_open()
            {
                policy.setup_closed(Instant::now());
            }
            let now = Instant::now();
            match policy.step(state, uplink, now) {
                Step::Wait => {}
                Step::Join => {
                    let round = join_best(wifi, &setup, &activity, &mut last_tried, trigger).await;
                    match round {
                        JoinRound::Joined => policy.joined(),
                        JoinRound::NothingJoined => policy.join_failed(Instant::now()),
                        JoinRound::ScanFailed => policy.scan_failed(Instant::now()),
                    }
                }
                Step::OpenList => {
                    if setup.start_on_screen_setup(list_offered()).await {
                        info!("no remembered Wi-Fi network for a while; opening the Wi-Fi list");
                    } else {
                        info!("no remembered Wi-Fi network for a while; no screen lists networks");
                        policy.setup_closed(Instant::now());
                    }
                }
                Step::Rejoin => rejoin_from_hotspot(wifi, &setup).await,
            }
            activity.set_retry(retry_plan(wifi, &policy, last_tried.as_deref()).await);
            // Cleared after the plan is in, so the tray never reads a round over with the old plan.
            activity.set_attempting(None);
            activity.set_looking(false);
        }
    });
}

/// Auto-join's next attempt as the tray shows it, `None` when there is none or no network to name.
async fn retry_plan(
    wifi: &dyn WifiControl,
    policy: &Policy,
    last_tried: Option<&str>,
) -> Option<RetryPlan> {
    let due = policy.next_attempt()?;
    let saved = wifi.saved_networks().await.ok()?;
    Some(RetryPlan {
        ssid: retry_target(&saved, last_tried)?,
        due,
    })
}

/// An address on the station is the uplink; a status nobody can read counts
/// as offline, since a board whose radio never answers is offline all the same.
fn uplink_of(address: &anyhow::Result<Option<IpAddr>>) -> Uplink {
    match address {
        Ok(Some(_)) => Uplink::Online,
        Ok(None) | Err(_) => Uplink::Offline,
    }
}

/// Tells a station that lost its address from one reading without it,
/// as during a roam or a renewal, and from a status that could not be read.
#[derive(Debug, Default)]
pub(crate) struct AddressLoss {
    readings_without: usize,
}

impl AddressLoss {
    /// The readings in a row without an address that make a loss.
    const READINGS: usize = 2;

    /// Takes the next reading. Returns whether the station has lost its address.
    pub(crate) fn read(&mut self, address: &anyhow::Result<Option<IpAddr>>) -> bool {
        self.readings_without = match address {
            Ok(None) => self.readings_without + 1,
            Ok(Some(_)) | Err(_) => 0,
        };
        self.readings_without >= Self::READINGS
    }
}

/// The remembered networks in range, best first; none where the saved ones cannot be read.
async fn in_range(wifi: &dyn WifiControl) -> Result<Vec<String>, ScanFailed> {
    let saved = match wifi.saved_networks().await {
        Ok(saved) => saved,
        Err(err) => {
            warn!(error = %format_args!("{err:#}"), "cannot read the saved Wi-Fi networks");
            return Ok(Vec::new());
        }
    };
    if saved.is_empty() {
        return Ok(Vec::new());
    }
    match wifi.scan().await {
        Ok(scan) => Ok(candidates(&saved, &scan)),
        Err(err) => {
            warn!(error = %format_args!("{err:#}"), "cannot scan for remembered Wi-Fi networks");
            Err(ScanFailed)
        }
    }
}

/// [`in_range`], scanning again [`SCAN_RETRY`] apart while the radio cannot scan,
/// until `patience` runs out.
async fn in_range_within(
    wifi: &dyn WifiControl,
    patience: Duration,
) -> Result<Vec<String>, ScanFailed> {
    let give_up = Instant::now() + patience;
    loop {
        match in_range(wifi).await {
            Err(ScanFailed) if Instant::now() + SCAN_RETRY <= give_up => {
                tokio::time::sleep(SCAN_RETRY).await;
            }
            found => return found,
        }
    }
}

/// Tries the remembered networks in range, best first, until one joins,
/// telling `activity` which one it is after meanwhile. Through the scan,
/// a round someone asked for shows it is looking, and one the timers started
/// leaves the plan the tray shows.
pub(crate) async fn join_best<T, F>(
    wifi: &dyn WifiControl,
    setup: &InitialSetup<T, F>,
    activity: &WifiActivity,
    last_tried: &mut Option<String>,
    trigger: Trigger,
) -> JoinRound
where
    T: BmcManager + 'static,
    F: FirmwareIndex + 'static,
{
    let patience = match trigger {
        Trigger::Asked => {
            activity.set_looking(true);
            ASKED_SCAN_PATIENCE
        }
        Trigger::Due => Duration::ZERO,
    };
    // Taken before the scan, so a stop during it is the next round's.
    let stopped = setup.join_lock().take_stopped();
    let Ok(found) = in_range_within(wifi, patience).await else {
        return JoinRound::ScanFailed;
    };
    for ssid in found {
        if stopped.as_ref() == Some(&ssid) {
            info!(%ssid, "passing over the Wi-Fi network the user just stopped joining");
            continue;
        }
        activity.set_attempting(Some(ssid.clone()));
        let config = match wifi.saved_network_config(&ssid).await {
            Ok(Some(config)) => config,
            Ok(None) => continue,
            Err(err) => {
                warn!(%ssid, error = %format_args!("{err:#}"), "cannot read a saved Wi-Fi network");
                continue;
            }
        };
        *last_tried = Some(ssid.clone());
        match setup.join_quietly(config).await {
            Some(Ok(())) => return JoinRound::Joined,
            Some(Err(err)) if JoinCancelled::of(&err).is_some() => {
                info!(%ssid, "the user took over from auto-join; ending this round");
                return JoinRound::NothingJoined;
            }
            Some(Err(err)) => {
                warn!(%ssid, error = %format_args!("{err:#}"), "cannot join a remembered Wi-Fi network");
            }
            None => {
                debug!(%ssid, "another Wi-Fi join is under way, or the station is back; ending this round");
                return JoinRound::NothingJoined;
            }
        }
    }
    JoinRound::NothingJoined
}

/// From the hotspot, joins the best remembered network in range,
/// unless someone is on the hotspot, setting the board up.
async fn rejoin_from_hotspot<T, F>(wifi: &dyn WifiControl, setup: &InitialSetup<T, F>)
where
    T: BmcManager + 'static,
    F: FirmwareIndex + 'static,
{
    if wifi.setup_ap_client().await != bmc_net::SetupApClient::Absent {
        return;
    }
    let Some(ssid) = in_range(wifi)
        .await
        .ok()
        .and_then(|found| found.into_iter().next())
    else {
        return;
    };
    let config = match wifi.saved_network_config(&ssid).await {
        Ok(Some(config)) => config,
        Ok(None) => return,
        Err(err) => {
            warn!(%ssid, error = %format_args!("{err:#}"), "cannot read a saved Wi-Fi network");
            return;
        }
    };
    info!(%ssid, "a remembered Wi-Fi network is back; leaving the setup hotspot");
    if let Err(err) =
        setup.connect_to_wifi(config, SetupJoin::Reconfiguration, JoinSource::Autojoin)
    {
        info!(%err, "the setup hotspot is busy; looking again later");
    }
}
