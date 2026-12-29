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

//! Wi-Fi setup from the device's own screen, over `deck_wifi_setup_v1`:
//! scans answered with ids, and joins started by id or by name through the setup's own join,
//! so they share its progress feed and its one-join-at-a-time rule.

use std::collections::{BTreeMap, BTreeSet};
use std::pin::pin;
use std::sync::Arc;

use bmc_net_types::wifi::{EncryptionType, SignalStrength, WifiScanItem};
use bmc_upgrade::firmware::FirmwareIndex;
use futures::future::{Fuse, FusedFuture, FutureExt};
use tokio::sync::mpsc::UnboundedReceiver;
use tracing::{info, warn};

use crate::BmcManager;
use crate::compositor::{
    Compositor, WifiConnectDecline, WifiJoinAnswer, WifiJoinId, WifiScanAnswer, WifiScanEntry,
    WifiSetupCommand,
};
use crate::initial_setup::{InitialSetup, JoinSource, WifiSetupError};
use crate::manager::{BmcState, WifiNetworkConfig};

/// A network is a name broadcast with one encryption,
/// the unit the scan lists and a join needs.
type Network = (String, EncryptionType);

/// An id per network, handed out the first time a scan finds it
/// and kept for as long as bmc runs, so an id on screen survives a rescan.
#[derive(Debug, Default)]
struct NetworkIds {
    ids: BTreeMap<Network, u32>,
    /// Indexed by id.
    networks: Vec<Network>,
}

impl NetworkIds {
    /// `None` once the ids run out.
    fn id(&mut self, ssid: &str, encryption: EncryptionType) -> Option<u32> {
        let network = (ssid.to_owned(), encryption);
        if let Some(id) = self.ids.get(&network) {
            return Some(*id);
        }
        let id = u32::try_from(self.networks.len()).ok()?;
        self.networks.push(network.clone());
        self.ids.insert(network, id);
        Some(id)
    }

    fn network(&self, id: u32) -> Option<&Network> {
        self.networks.get(usize::try_from(id).ok()?)
    }

    /// A scan as the overlay is told it, marking the `remembered` networks.
    fn entries(
        &mut self,
        scan: Vec<WifiScanItem>,
        remembered: &BTreeSet<Network>,
    ) -> Vec<WifiScanEntry> {
        scan.into_iter()
            .filter(is_heard)
            .filter_map(|item| {
                let Some(id) = self.id(&item.ssid, item.encryption_type) else {
                    warn!("No Wi-Fi network id left for {:?}", item.ssid);
                    return None;
                };
                Some(WifiScanEntry {
                    id,
                    secured: item.encryption_type != EncryptionType::None,
                    signal_dbm: item.signal_level,
                    remembered: remembered.contains(&(item.ssid.clone(), item.encryption_type)),
                    ssid: item.ssid,
                })
            })
            .collect()
    }

    /// The join a connect asks for and the setup it belongs to, or why it cannot start.
    fn join(
        &self,
        state: BmcState,
        on_screen: bool,
        id: u32,
        password: Option<String>,
    ) -> Result<(WifiNetworkConfig, SetupJoin), WifiConnectDecline> {
        let setup = setup_join(state, on_screen).ok_or(WifiConnectDecline::NotInSetup)?;
        let (ssid, encryption) = self.network(id).ok_or(WifiConnectDecline::UnknownNetwork)?;
        let config = WifiNetworkConfig {
            ssid: ssid.clone(),
            password: password_for(*encryption, password)?,
            encryption: *encryption,
        };
        Ok((config, setup))
    }
}

/// As [`NetworkIds::join`], for a network named rather than scanned.
fn join_hidden(
    state: BmcState,
    on_screen: bool,
    ssid: String,
    encryption: EncryptionType,
    password: Option<String>,
) -> Result<(WifiNetworkConfig, SetupJoin), WifiConnectDecline> {
    let setup = setup_join(state, on_screen).ok_or(WifiConnectDecline::NotInSetup)?;
    if is_blank_name(&ssid) {
        return Err(WifiConnectDecline::MissingName);
    }
    let config = WifiNetworkConfig {
        ssid,
        password: password_for(encryption, password)?,
        encryption,
    };
    Ok((config, setup))
}

/// Only the password's presence is checked: a wrong key fails the join itself,
/// as the driver judges it, rather than against a second copy of its rules.
fn password_for(
    encryption: EncryptionType,
    password: Option<String>,
) -> Result<Option<String>, WifiConnectDecline> {
    if encryption == EncryptionType::None {
        return Ok(None);
    }
    let given = password.filter(|password| !password.is_empty());
    given.map(Some).ok_or(WifiConnectDecline::MissingPassword)
}

/// The setup a Wi-Fi join belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SetupJoin {
    First,
    /// A set-up device joining another network.
    Reconfiguration,
    /// A set-up device joining a network from the on-screen setup,
    /// on the one it stays on or on none, with no setup access point either way.
    WhileConnected,
}

/// The setup a join in `state` belongs to, or `None` outside the Wi-Fi setup,
/// where neither the screen nor the web wizard may scan or join.
/// `on_screen` says whether the on-screen setup is open on an operational device.
pub(crate) fn setup_join(state: BmcState, on_screen: bool) -> Option<SetupJoin> {
    match state {
        BmcState::FactoryDefault => Some(SetupJoin::First),
        BmcState::WifiReconfiguration => Some(SetupJoin::Reconfiguration),
        BmcState::Operational if on_screen => Some(SetupJoin::WhileConnected),
        BmcState::SetupPending | BmcState::Operational | BmcState::Unsupported => None,
    }
}

/// Whether a scanned network is still heard.
/// One with no signal is one the radio has lost, and neither setup lists it.
pub(crate) fn is_heard(item: &WifiScanItem) -> bool {
    item.signal_strength() != SignalStrength::Offline
}

/// Whether `ssid` names no network, which neither setup tries to join.
pub(crate) fn is_blank_name(ssid: &str) -> bool {
    ssid.trim().is_empty()
}

/// What the Wi-Fi setup reads and does on the device.
pub(crate) trait SetupDevice {
    async fn state(&self) -> BmcState;
    /// Whether the on-screen setup is open.
    fn on_screen(&self) -> bool;
    async fn scan(&self) -> anyhow::Result<Vec<WifiScanItem>>;
    async fn remembered(&self) -> BTreeSet<Network>;
    /// What joins the remembered network `ssid`, `None` when the device remembers none.
    async fn saved_network(&self, ssid: &str) -> Option<WifiNetworkConfig>;
    /// Starts joining `config` through the setup's own join.
    fn join(&self, config: WifiNetworkConfig, setup: SetupJoin) -> Result<(), WifiSetupError>;
    async fn start_access_point(&self);
    /// Stops the join under way, the device going back to the network it was on.
    fn stop_join(&self);
    fn close(&self);
    /// Closes the setup with its hotspot up, leaving the hotspot for the saved networks.
    fn close_with_hotspot(&self);
}

struct LiveDevice<T: BmcManager, F: FirmwareIndex> {
    manager: Arc<T>,
    initial_setup: InitialSetup<T, F>,
}

impl<T: BmcManager, F: FirmwareIndex> SetupDevice for LiveDevice<T, F> {
    async fn state(&self) -> BmcState {
        self.manager
            .network_manager()
            .provisioning()
            .device_state()
            .await
    }

    fn on_screen(&self) -> bool {
        self.initial_setup.on_screen_setup().is_open()
    }

    async fn scan(&self) -> anyhow::Result<Vec<WifiScanItem>> {
        match self.manager.network_manager().wifi() {
            Some(wifi) => wifi.scan().await,
            None => Err(anyhow::anyhow!("the device has no Wi-Fi")),
        }
    }

    async fn remembered(&self) -> BTreeSet<Network> {
        let Some(wifi) = self.manager.network_manager().wifi() else {
            return BTreeSet::new();
        };
        match wifi.saved_networks().await {
            Ok(saved) => saved
                .into_iter()
                .filter_map(|status| status.configuration)
                .map(|config| (config.ssid, config.encryption_type))
                .collect(),
            Err(err) => {
                warn!(error = %format_args!("{err:#}"), "Cannot read the saved Wi-Fi networks");
                BTreeSet::new()
            }
        }
    }

    async fn saved_network(&self, ssid: &str) -> Option<WifiNetworkConfig> {
        let wifi = self.manager.network_manager().wifi()?;
        match wifi.saved_network_config(ssid).await {
            Ok(saved) => saved,
            Err(err) => {
                warn!(%ssid, error = %format_args!("{err:#}"), "Cannot read a saved Wi-Fi network");
                None
            }
        }
    }

    fn join(&self, config: WifiNetworkConfig, setup: SetupJoin) -> Result<(), WifiSetupError> {
        self.initial_setup
            .connect_to_wifi(config, setup, JoinSource::OnScreen)
    }

    /// On its own task, so the commands after it are not held up by a join it waits for.
    async fn start_access_point(&self) {
        let setup = self.initial_setup.clone();
        tokio::spawn(async move { setup.start_access_point().await });
    }

    fn stop_join(&self) {
        if self.initial_setup.wifi_joins().stop().is_none() {
            info!("Wi-Fi setup stop: no join under way");
        }
    }

    fn close(&self) {
        self.initial_setup.on_screen_setup().close();
    }

    fn close_with_hotspot(&self) {
        drop(self.initial_setup.close_hotspot_setup());
    }
}

/// Serve the overlay's Wi-Fi setup commands.
pub(crate) fn spawn_wifi_setup_handler<T, F>(
    compositor: Arc<dyn Compositor>,
    manager: Arc<T>,
    initial_setup: InitialSetup<T, F>,
) where
    T: BmcManager,
    F: FirmwareIndex,
{
    let commands = compositor.wifi_setup_receiver();
    let device = LiveDevice {
        manager,
        initial_setup,
    };
    tokio::spawn(async move {
        serve(commands, &device, &*compositor).await;
    });
}

/// Answer each command in turn, reading the device state afresh for every one.
/// A scan runs beside the commands rather than hold them up for the seconds the radio takes.
/// One asked for while a scan runs is answered by that scan,
/// since the answer goes to every overlay and each scan takes the setup AP off the air.
/// A connect meanwhile goes by the ids of the last scan answered.
async fn serve(
    mut commands: UnboundedReceiver<WifiSetupCommand>,
    device: &impl SetupDevice,
    compositor: &dyn Compositor,
) {
    let mut ids = NetworkIds::default();
    let mut scan = pin!(Fuse::terminated());
    loop {
        let command = tokio::select! {
            // A finished scan is answered before the commands sent after it.
            biased;
            scanned = &mut scan, if !scan.is_terminated() => {
                answer_scan(&mut ids, scanned, compositor);
                continue;
            }
            command = commands.recv() => command,
        };
        let Some(command) = command else {
            if !scan.is_terminated() {
                answer_scan(&mut ids, (&mut scan).await, compositor);
            }
            return;
        };
        match command {
            WifiSetupCommand::Scan => {
                if scan.is_terminated() {
                    scan.set(scan_in_setup(device).fuse());
                }
            }
            WifiSetupCommand::Connect {
                join: reply_to,
                id,
                password,
            } => {
                let state = device.state().await;
                let on_screen = device.on_screen();
                let network = ids.network(id).cloned();
                let password = given_or_saved(device, state, on_screen, network, password).await;
                let asked = ids.join(state, on_screen, id, password);
                answer_connect(
                    reply_to,
                    asked,
                    state,
                    |config, setup| device.join(config, setup),
                    compositor,
                );
            }
            WifiSetupCommand::ConnectHidden {
                join: reply_to,
                ssid,
                encryption,
                password,
            } => {
                let state = device.state().await;
                let on_screen = device.on_screen();
                let network = Some((ssid.clone(), encryption));
                let password = given_or_saved(device, state, on_screen, network, password).await;
                let asked = join_hidden(state, on_screen, ssid, encryption, password);
                answer_connect(
                    reply_to,
                    asked,
                    state,
                    |config, setup| device.join(config, setup),
                    compositor,
                );
            }
            WifiSetupCommand::StartAccessPoint => device.start_access_point().await,
            WifiSetupCommand::StopJoin => device.stop_join(),
            // A first boot's list is its only way through the setup, with no clock to return to.
            WifiSetupCommand::Close => match device.state().await {
                BmcState::FactoryDefault => info!("Closing the first setup refused"),
                BmcState::WifiReconfiguration => device.close_with_hotspot(),
                BmcState::Operational | BmcState::SetupPending | BmcState::Unsupported => {
                    device.close();
                }
            },
        }
    }
}

/// The password a connect gave, or else the one the device saved for `network`,
/// so a remembered network joins without asking for it again.
/// The saved one goes only to the encryption it was saved with:
/// a same-named network with other encryption, such as an impostor's weaker one, never gets it.
async fn given_or_saved(
    device: &impl SetupDevice,
    state: BmcState,
    on_screen: bool,
    network: Option<Network>,
    password: Option<String>,
) -> Option<String> {
    let given = password.filter(|password| !password.is_empty());
    if given.is_some() || setup_join(state, on_screen).is_none() {
        return given;
    }
    let (ssid, encryption) = network?;
    let saved = device.saved_network(&ssid).await?;
    if saved.encryption == encryption {
        saved.password
    } else {
        info!(%ssid, ?encryption, saved = ?saved.encryption, "Saved Wi-Fi password withheld");
        None
    }
}

/// What a scan found, before its networks are given ids.
enum Scanned {
    Found {
        scan: Vec<WifiScanItem>,
        remembered: BTreeSet<Network>,
    },
    Failed,
}

/// Scan in the Wi-Fi setup only.
/// A scan refused or failed is answered too, as failed rather than empty,
/// so the overlay's wait for it ends and its list stands.
async fn scan_in_setup(device: &impl SetupDevice) -> Scanned {
    let state = device.state().await;
    if setup_join(state, device.on_screen()).is_none() {
        info!(%state, "Wi-Fi setup scan refused");
        return Scanned::Failed;
    }
    match device.scan().await {
        Ok(scan) => Scanned::Found {
            scan,
            remembered: device.remembered().await,
        },
        Err(e) => {
            warn!("Wi-Fi setup scan failed: {e:#}");
            Scanned::Failed
        }
    }
}

fn answer_scan(ids: &mut NetworkIds, scanned: Scanned, compositor: &dyn Compositor) {
    let answer = match scanned {
        Scanned::Found { scan, remembered } => {
            WifiScanAnswer::Found(ids.entries(scan, &remembered))
        }
        Scanned::Failed => WifiScanAnswer::Failed,
    };
    if let Err(e) = compositor.broadcast_wifi_scan(answer) {
        warn!("broadcast_wifi_scan failed: {e}");
    }
}

/// Start the join a connect asked for through `join`,
/// and tell the overlay's join `reply_to` whether it started.
fn answer_connect(
    reply_to: WifiJoinId,
    asked: Result<(WifiNetworkConfig, SetupJoin), WifiConnectDecline>,
    state: BmcState,
    join: impl FnOnce(WifiNetworkConfig, SetupJoin) -> Result<(), WifiSetupError>,
    compositor: &dyn Compositor,
) {
    let started = asked.and_then(|(config, setup)| {
        join(config, setup).map_err(|WifiSetupError::InProgress| WifiConnectDecline::Busy)
    });
    let answer = match started {
        Ok(()) => WifiJoinAnswer::Started,
        Err(reason) => {
            info!(?reason, %state, "Wi-Fi setup join declined");
            WifiJoinAnswer::Declined(reason)
        }
    };
    if let Err(e) = compositor.answer_wifi_join(reply_to, answer) {
        warn!("answer_wifi_join failed: {e}");
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::time::Duration;

    use tokio::sync::Semaphore;

    use super::*;
    use crate::compositor::testing::RecordingCompositor;

    fn answers(compositor: &RecordingCompositor) -> Vec<(WifiJoinId, WifiJoinAnswer)> {
        compositor
            .wifi_join_answers
            .lock()
            .expect("BUG: recording compositor lock must not be poisoned")
            .clone()
    }

    fn scans(compositor: &RecordingCompositor) -> Vec<WifiScanAnswer> {
        compositor
            .wifi_scans
            .lock()
            .expect("BUG: recording compositor lock must not be poisoned")
            .clone()
    }

    /// A join as the device was asked to start it.
    type Joined = (String, EncryptionType, Option<String>, SetupJoin);

    /// A device in `state` that records what the setup asks of it.
    struct FakeDevice {
        state: BmcState,
        on_screen: Cell<bool>,
        scan: Result<Vec<WifiScanItem>, &'static str>,
        /// Remembered networks, by name.
        saved: BTreeMap<String, WifiNetworkConfig>,
        scans_made: Cell<usize>,
        /// When set, holds each scan until a permit is added.
        scan_gate: Option<Semaphore>,
        scans_running: Cell<usize>,
        saved_reads: Cell<usize>,
        /// How many joins start before the rest find one under way.
        joins_left: Cell<usize>,
        joined: RefCell<Vec<Joined>>,
        access_points_started: Cell<usize>,
        hotspot_closes: Cell<usize>,
        joins_stopped: Cell<usize>,
    }

    impl FakeDevice {
        fn in_state(state: BmcState) -> Self {
            Self {
                state,
                on_screen: Cell::new(false),
                scan: Ok(Vec::new()),
                saved: BTreeMap::new(),
                scans_made: Cell::new(0),
                scan_gate: None,
                scans_running: Cell::new(0),
                saved_reads: Cell::new(0),
                joins_left: Cell::new(usize::MAX),
                joined: RefCell::new(Vec::new()),
                access_points_started: Cell::new(0),
                hotspot_closes: Cell::new(0),
                joins_stopped: Cell::new(0),
            }
        }

        fn on_screen() -> Self {
            let device = Self::in_state(BmcState::Operational);
            device.on_screen.set(true);
            device
        }

        fn hearing(self, scan: Vec<WifiScanItem>) -> Self {
            Self {
                scan: Ok(scan),
                ..self
            }
        }

        fn remembering(
            mut self,
            ssid: &str,
            encryption: EncryptionType,
            password: Option<&str>,
        ) -> Self {
            self.saved.insert(
                ssid.to_owned(),
                WifiNetworkConfig {
                    ssid: ssid.to_owned(),
                    password: password.map(str::to_owned),
                    encryption,
                },
            );
            self
        }

        fn scanning_slowly(self) -> Self {
            Self {
                scan_gate: Some(Semaphore::new(0)),
                ..self
            }
        }

        fn finish_one_scan(&self) {
            self.scan_gate
                .as_ref()
                .expect("BUG: only a slow scan is finished by hand")
                .add_permits(1);
        }

        fn joined(&self) -> Vec<Joined> {
            self.joined.borrow().clone()
        }
    }

    impl SetupDevice for FakeDevice {
        async fn state(&self) -> BmcState {
            self.state
        }

        fn on_screen(&self) -> bool {
            self.on_screen.get()
        }

        async fn scan(&self) -> anyhow::Result<Vec<WifiScanItem>> {
            self.scans_made.set(self.scans_made.get() + 1);
            if let Some(gate) = &self.scan_gate {
                self.scans_running.set(self.scans_running.get() + 1);
                gate.acquire()
                    .await
                    .expect("BUG: the gate is never closed")
                    .forget();
                self.scans_running.set(self.scans_running.get() - 1);
            }
            self.scan.clone().map_err(|reason| anyhow::anyhow!(reason))
        }

        async fn remembered(&self) -> BTreeSet<Network> {
            self.saved
                .values()
                .map(|config| (config.ssid.clone(), config.encryption))
                .collect()
        }

        async fn saved_network(&self, ssid: &str) -> Option<WifiNetworkConfig> {
            self.saved_reads.set(self.saved_reads.get() + 1);
            self.saved.get(ssid).map(|config| WifiNetworkConfig {
                ssid: config.ssid.clone(),
                password: config.password.clone(),
                encryption: config.encryption,
            })
        }

        fn join(&self, config: WifiNetworkConfig, setup: SetupJoin) -> Result<(), WifiSetupError> {
            let left = self.joins_left.get();
            if left == 0 {
                return Err(WifiSetupError::InProgress);
            }
            self.joins_left.set(left - 1);
            self.joined
                .borrow_mut()
                .push((config.ssid, config.encryption, config.password, setup));
            Ok(())
        }

        async fn start_access_point(&self) {
            self.on_screen.set(false);
            self.access_points_started
                .set(self.access_points_started.get() + 1);
        }

        fn stop_join(&self) {
            self.joins_stopped.set(self.joins_stopped.get() + 1);
        }

        fn close(&self) {
            self.on_screen.set(false);
        }

        fn close_with_hotspot(&self) {
            self.hotspot_closes.set(self.hotspot_closes.get() + 1);
        }
    }

    /// Serves `commands` to `device` until they run out.
    async fn serve_all(
        commands: Vec<WifiSetupCommand>,
        device: &FakeDevice,
        compositor: &RecordingCompositor,
    ) {
        let (sender, received) = tokio::sync::mpsc::unbounded_channel();
        for command in commands {
            sender
                .send(command)
                .expect("BUG: the receiver is held until serve ends");
        }
        drop(sender);
        serve(received, device, compositor).await;
    }

    /// Runs `serve` beside `overlay`, which drops `commands` once done, failing if serve hangs.
    async fn serve_beside(
        received: UnboundedReceiver<WifiSetupCommand>,
        device: &FakeDevice,
        compositor: &RecordingCompositor,
        overlay: impl Future<Output = ()>,
    ) {
        let served = async {
            tokio::join!(serve(received, device, compositor), overlay);
        };
        tokio::time::timeout(Duration::from_secs(5), served)
            .await
            .expect("BUG: serve handles every command and ends once commands stop");
    }

    async fn until(done: impl Fn() -> bool) {
        while !done() {
            tokio::task::yield_now().await;
        }
    }

    fn send(
        commands: &tokio::sync::mpsc::UnboundedSender<WifiSetupCommand>,
        command: WifiSetupCommand,
    ) {
        commands
            .send(command)
            .expect("BUG: serve holds the receiver until the sender drops");
    }

    #[tokio::test]
    async fn a_close_is_handled_while_a_scan_is_still_out() {
        let compositor = RecordingCompositor::default();
        let device = FakeDevice::on_screen().scanning_slowly();
        let (commands, received) = tokio::sync::mpsc::unbounded_channel();
        let overlay = async {
            send(&commands, WifiSetupCommand::Scan);
            send(&commands, WifiSetupCommand::Close);
            until(|| !device.on_screen.get()).await;
            assert!(
                scans(&compositor).is_empty(),
                "the scan was answered before the close"
            );
            device.finish_one_scan();
            drop(commands);
        };
        serve_beside(received, &device, &compositor, overlay).await;
        assert_eq!(scans(&compositor).len(), 1);
    }

    #[tokio::test]
    async fn scans_asked_for_during_a_scan_are_answered_by_it() {
        let compositor = RecordingCompositor::default();
        let device = FakeDevice::on_screen().scanning_slowly();
        let (commands, received) = tokio::sync::mpsc::unbounded_channel();
        let overlay = async {
            send(&commands, WifiSetupCommand::Scan);
            until(|| device.scans_running.get() == 1).await;
            send(&commands, WifiSetupCommand::Scan);
            send(&commands, WifiSetupCommand::Scan);
            send(&commands, WifiSetupCommand::StartAccessPoint);
            until(|| device.access_points_started.get() == 1).await;
            device.finish_one_scan();
            drop(commands);
        };
        serve_beside(received, &device, &compositor, overlay).await;
        assert_eq!((device.scans_made.get(), scans(&compositor).len()), (1, 1));
    }

    #[tokio::test]
    async fn a_scan_asked_for_after_an_answer_scans_again() {
        let compositor = RecordingCompositor::default();
        let device = FakeDevice::on_screen().scanning_slowly();
        let (commands, received) = tokio::sync::mpsc::unbounded_channel();
        let overlay = async {
            send(&commands, WifiSetupCommand::Scan);
            device.finish_one_scan();
            until(|| scans(&compositor).len() == 1).await;
            send(&commands, WifiSetupCommand::Scan);
            device.finish_one_scan();
            drop(commands);
        };
        serve_beside(received, &device, &compositor, overlay).await;
        assert_eq!((device.scans_made.get(), scans(&compositor).len()), (2, 2));
    }

    #[tokio::test]
    async fn a_connect_during_a_scan_goes_by_the_ids_answered_so_far() {
        let compositor = RecordingCompositor::default();
        let device = FakeDevice::in_state(BmcState::FactoryDefault)
            .hearing(vec![item("Cafe", -60, EncryptionType::None)])
            .scanning_slowly();
        let first_id_handed_out = 0;
        let connect = |join| WifiSetupCommand::Connect {
            join,
            id: first_id_handed_out,
            password: None,
        };
        let (commands, received) = tokio::sync::mpsc::unbounded_channel();
        let overlay = async {
            send(&commands, WifiSetupCommand::Scan);
            send(&commands, connect(WifiJoinId(1)));
            until(|| answers(&compositor).len() == 1).await;
            device.finish_one_scan();
            until(|| scans(&compositor).len() == 1).await;
            send(&commands, connect(WifiJoinId(2)));
            drop(commands);
        };
        serve_beside(received, &device, &compositor, overlay).await;
        assert_eq!(
            answers(&compositor),
            [
                (
                    WifiJoinId(1),
                    WifiJoinAnswer::Declined(WifiConnectDecline::UnknownNetwork)
                ),
                (WifiJoinId(2), WifiJoinAnswer::Started),
            ]
        );
    }

    #[tokio::test]
    async fn a_scan_answers_during_on_screen_setup() {
        let compositor = RecordingCompositor::default();
        let device = FakeDevice::on_screen().hearing(vec![item("Home", -50, EncryptionType::Wpa2)]);
        answer_scan(
            &mut NetworkIds::default(),
            scan_in_setup(&device).await,
            &compositor,
        );
        assert!(
            matches!(scans(&compositor).as_slice(), [WifiScanAnswer::Found(entries)] if entries.len() == 1),
            "{:?}",
            scans(&compositor)
        );
    }

    #[tokio::test]
    async fn a_scan_marks_the_remembered_networks() {
        let compositor = RecordingCompositor::default();
        let device = FakeDevice::on_screen()
            .hearing(vec![
                item("Cafe", -60, EncryptionType::None),
                item("Home", -50, EncryptionType::Wpa2),
            ])
            .remembering("Home", EncryptionType::Wpa2, Some("saved"));
        answer_scan(
            &mut NetworkIds::default(),
            scan_in_setup(&device).await,
            &compositor,
        );
        let marked: Vec<Vec<bool>> = scans(&compositor)
            .into_iter()
            .map(|answer| match answer {
                WifiScanAnswer::Found(entries) => {
                    entries.into_iter().map(|entry| entry.remembered).collect()
                }
                WifiScanAnswer::Failed => Vec::new(),
            })
            .collect();
        assert_eq!(marked, [vec![false, true]]);
    }

    #[tokio::test]
    async fn a_remembered_network_joins_without_a_password() {
        let compositor = RecordingCompositor::default();
        let device = FakeDevice::on_screen()
            .hearing(vec![item("Home", -50, EncryptionType::Wpa2)])
            .remembering("Home", EncryptionType::Wpa2, Some("saved"));
        let first_id_handed_out = 0;
        serve_all(
            vec![
                WifiSetupCommand::Scan,
                WifiSetupCommand::Connect {
                    join: WifiJoinId(1),
                    id: first_id_handed_out,
                    password: None,
                },
            ],
            &device,
            &compositor,
        )
        .await;
        assert_eq!(
            device.joined(),
            [(
                "Home".to_owned(),
                EncryptionType::Wpa2,
                Some("saved".to_owned()),
                SetupJoin::WhileConnected
            )]
        );
    }

    #[tokio::test]
    async fn a_remembered_hidden_network_joins_without_a_password() {
        let compositor = RecordingCompositor::default();
        let device = FakeDevice::in_state(BmcState::WifiReconfiguration).remembering(
            "Hidden",
            EncryptionType::Wpa2,
            Some("saved"),
        );
        serve_all(
            vec![WifiSetupCommand::ConnectHidden {
                join: WifiJoinId(1),
                ssid: "Hidden".to_owned(),
                encryption: EncryptionType::Wpa2,
                password: Some(String::new()),
            }],
            &device,
            &compositor,
        )
        .await;
        assert_eq!(
            device.joined(),
            [(
                "Hidden".to_owned(),
                EncryptionType::Wpa2,
                Some("saved".to_owned()),
                SetupJoin::Reconfiguration
            )]
        );
    }

    #[tokio::test]
    async fn an_unremembered_secured_network_still_needs_a_password() {
        let compositor = RecordingCompositor::default();
        let device = FakeDevice::on_screen()
            .hearing(vec![item("Home", -50, EncryptionType::Wpa2)])
            .remembering("Other", EncryptionType::Wpa2, Some("saved"));
        let first_id_handed_out = 0;
        serve_all(
            vec![
                WifiSetupCommand::Scan,
                WifiSetupCommand::Connect {
                    join: WifiJoinId(1),
                    id: first_id_handed_out,
                    password: None,
                },
            ],
            &device,
            &compositor,
        )
        .await;
        assert_eq!(
            answers(&compositor),
            [(
                WifiJoinId(1),
                WifiJoinAnswer::Declined(WifiConnectDecline::MissingPassword)
            )]
        );
    }

    #[tokio::test]
    async fn a_saved_password_is_not_given_to_a_same_named_weaker_network() {
        let compositor = RecordingCompositor::default();
        let device = FakeDevice::on_screen()
            .hearing(vec![item("Home", -50, EncryptionType::Wep)])
            .remembering("Home", EncryptionType::Wpa2, Some("saved"));
        let first_id_handed_out = 0;
        serve_all(
            vec![
                WifiSetupCommand::Scan,
                WifiSetupCommand::Connect {
                    join: WifiJoinId(1),
                    id: first_id_handed_out,
                    password: None,
                },
            ],
            &device,
            &compositor,
        )
        .await;
        assert_eq!(
            answers(&compositor),
            [(
                WifiJoinId(1),
                WifiJoinAnswer::Declined(WifiConnectDecline::MissingPassword)
            )]
        );
    }

    #[tokio::test]
    async fn a_hidden_network_named_with_weaker_encryption_gets_no_saved_password() {
        let compositor = RecordingCompositor::default();
        let device = FakeDevice::in_state(BmcState::WifiReconfiguration).remembering(
            "Hidden",
            EncryptionType::Wpa2_3,
            Some("saved"),
        );
        serve_all(
            vec![WifiSetupCommand::ConnectHidden {
                join: WifiJoinId(1),
                ssid: "Hidden".to_owned(),
                encryption: EncryptionType::Wpa2,
                password: None,
            }],
            &device,
            &compositor,
        )
        .await;
        assert_eq!(
            answers(&compositor),
            [(
                WifiJoinId(1),
                WifiJoinAnswer::Declined(WifiConnectDecline::MissingPassword)
            )]
        );
    }

    #[tokio::test]
    async fn a_network_heard_with_other_encryption_is_not_marked_remembered() {
        let compositor = RecordingCompositor::default();
        let device = FakeDevice::on_screen()
            .hearing(vec![item("Home", -50, EncryptionType::None)])
            .remembering("Home", EncryptionType::Wpa2, Some("saved"));
        answer_scan(
            &mut NetworkIds::default(),
            scan_in_setup(&device).await,
            &compositor,
        );
        let marked: Vec<Vec<bool>> = scans(&compositor)
            .into_iter()
            .map(|answer| match answer {
                WifiScanAnswer::Found(entries) => {
                    entries.into_iter().map(|entry| entry.remembered).collect()
                }
                WifiScanAnswer::Failed => Vec::new(),
            })
            .collect();
        assert_eq!(marked, [vec![false]]);
    }

    #[tokio::test]
    async fn a_connect_outside_the_setup_reads_no_saved_password() {
        let compositor = RecordingCompositor::default();
        let device = FakeDevice::in_state(BmcState::Operational).remembering(
            "Home",
            EncryptionType::Wpa2,
            Some("saved"),
        );
        serve_all(
            vec![WifiSetupCommand::ConnectHidden {
                join: WifiJoinId(1),
                ssid: "Home".to_owned(),
                encryption: EncryptionType::Wpa2,
                password: None,
            }],
            &device,
            &compositor,
        )
        .await;
        assert_eq!(device.saved_reads.get(), 0);
    }

    #[tokio::test]
    async fn a_given_password_wins_over_the_saved_one() {
        let compositor = RecordingCompositor::default();
        let device = FakeDevice::in_state(BmcState::FactoryDefault).remembering(
            "Home",
            EncryptionType::Wpa2,
            Some("old"),
        );
        serve_all(
            vec![WifiSetupCommand::ConnectHidden {
                join: WifiJoinId(1),
                ssid: "Home".to_owned(),
                encryption: EncryptionType::Wpa2,
                password: Some("new".to_owned()),
            }],
            &device,
            &compositor,
        )
        .await;
        let passwords: Vec<_> = device
            .joined()
            .into_iter()
            .map(|(_, _, password, _)| password)
            .collect();
        assert_eq!(passwords, [Some("new".to_owned())]);
    }

    #[tokio::test]
    async fn the_screen_starting_the_access_point_starts_it() {
        let compositor = RecordingCompositor::default();
        let device = FakeDevice::on_screen();
        serve_all(
            vec![WifiSetupCommand::StartAccessPoint],
            &device,
            &compositor,
        )
        .await;
        assert_eq!(device.access_points_started.get(), 1);
    }

    #[tokio::test]
    async fn the_screen_stopping_a_join_stops_it_and_leaves_the_setup_open() {
        let compositor = RecordingCompositor::default();
        let device = FakeDevice::on_screen();
        serve_all(vec![WifiSetupCommand::StopJoin], &device, &compositor).await;
        assert_eq!(
            (device.joins_stopped.get(), device.on_screen.get()),
            (1, true)
        );
    }

    #[tokio::test]
    async fn the_screen_closing_ends_the_on_screen_setup_only() {
        let compositor = RecordingCompositor::default();
        let device = FakeDevice::on_screen();
        serve_all(vec![WifiSetupCommand::Close], &device, &compositor).await;
        assert_eq!(
            (device.on_screen.get(), device.access_points_started.get()),
            (false, 0)
        );
    }

    #[tokio::test]
    async fn the_screen_closing_with_the_hotspot_up_leaves_the_hotspot() {
        let compositor = RecordingCompositor::default();
        let device = FakeDevice::in_state(BmcState::WifiReconfiguration);
        serve_all(vec![WifiSetupCommand::Close], &device, &compositor).await;
        assert_eq!(device.hotspot_closes.get(), 1);
    }

    #[tokio::test]
    async fn the_screen_closing_without_a_hotspot_leaves_no_hotspot() {
        let compositor = RecordingCompositor::default();
        let device = FakeDevice::on_screen();
        serve_all(vec![WifiSetupCommand::Close], &device, &compositor).await;
        assert_eq!(device.hotspot_closes.get(), 0);
    }

    #[tokio::test]
    async fn the_screen_closing_a_first_setup_leaves_it_open() {
        let compositor = RecordingCompositor::default();
        let device = FakeDevice::in_state(BmcState::FactoryDefault);
        device.on_screen.set(true);
        serve_all(vec![WifiSetupCommand::Close], &device, &compositor).await;
        assert!(device.on_screen.get());
    }

    #[test]
    fn a_connect_during_on_screen_setup_joins_while_connected() {
        assert_eq!(
            setup_join(BmcState::Operational, true),
            Some(SetupJoin::WhileConnected)
        );
    }

    #[test]
    fn the_on_screen_setup_does_not_change_the_other_setups() {
        for (state, setup) in [
            (BmcState::FactoryDefault, Some(SetupJoin::First)),
            (
                BmcState::WifiReconfiguration,
                Some(SetupJoin::Reconfiguration),
            ),
            (BmcState::SetupPending, None),
            (BmcState::Unsupported, None),
        ] {
            assert_eq!(setup_join(state, true), setup, "{state}");
        }
    }

    #[tokio::test]
    async fn a_connect_joins_by_the_id_an_earlier_scan_handed_out() {
        let compositor = RecordingCompositor::default();
        let device = FakeDevice::in_state(BmcState::FactoryDefault).hearing(vec![item(
            "Home",
            -50,
            EncryptionType::Wpa2,
        )]);
        let (commands, received) = tokio::sync::mpsc::unbounded_channel();
        let overlay = async {
            commands
                .send(WifiSetupCommand::Scan)
                .expect("BUG: serve holds the receiver until the sender drops");
            let id = loop {
                if let Some(WifiScanAnswer::Found(entries)) = scans(&compositor).first()
                    && let Some(entry) = entries.first()
                {
                    break entry.id;
                }
                tokio::task::yield_now().await;
            };
            commands
                .send(WifiSetupCommand::Connect {
                    join: WifiJoinId(1),
                    id,
                    password: Some("pass".to_owned()),
                })
                .expect("BUG: serve holds the receiver until the sender drops");
            drop(commands);
        };
        let served = async {
            tokio::join!(serve(received, &device, &compositor), overlay);
        };
        tokio::time::timeout(Duration::from_secs(5), served)
            .await
            .expect("BUG: serve answers the scan with what it found and ends once commands stop");
        let joined: Vec<_> = device.joined().into_iter().map(|(ssid, ..)| ssid).collect();
        assert_eq!(joined, ["Home"]);
    }

    #[tokio::test]
    async fn a_failed_scan_is_answered_as_failed_not_as_empty() {
        let compositor = RecordingCompositor::default();
        let device = FakeDevice {
            scan: Err("radio busy"),
            ..FakeDevice::in_state(BmcState::FactoryDefault)
        };
        answer_scan(
            &mut NetworkIds::default(),
            scan_in_setup(&device).await,
            &compositor,
        );
        assert_eq!(scans(&compositor), [WifiScanAnswer::Failed]);
    }

    #[tokio::test]
    async fn a_scan_in_the_wifi_setup_is_answered_with_what_it_found() {
        let compositor = RecordingCompositor::default();
        let device = FakeDevice::in_state(BmcState::FactoryDefault).hearing(vec![item(
            "Home",
            -50,
            EncryptionType::Wpa2,
        )]);
        answer_scan(
            &mut NetworkIds::default(),
            scan_in_setup(&device).await,
            &compositor,
        );
        let names: Vec<Option<Vec<String>>> = scans(&compositor)
            .into_iter()
            .map(|answer| match answer {
                WifiScanAnswer::Found(entries) => {
                    Some(entries.into_iter().map(|entry| entry.ssid).collect())
                }
                WifiScanAnswer::Failed => None,
            })
            .collect();
        assert_eq!(names, [Some(vec!["Home".to_owned()])]);
    }

    #[tokio::test]
    async fn outside_the_wifi_setup_a_scan_is_answered_without_scanning() {
        for state in [
            BmcState::SetupPending,
            BmcState::Operational,
            BmcState::Unsupported,
        ] {
            let compositor = RecordingCompositor::default();
            let device =
                FakeDevice::in_state(state).hearing(vec![item("Home", -50, EncryptionType::Wpa2)]);
            answer_scan(
                &mut NetworkIds::default(),
                scan_in_setup(&device).await,
                &compositor,
            );
            assert_eq!(
                (scans(&compositor), device.scans_made.get()),
                (vec![WifiScanAnswer::Failed], 0),
                "{state}"
            );
        }
    }

    #[test]
    fn a_join_already_under_way_declines_the_connect_as_busy() {
        let compositor = RecordingCompositor::default();
        let mut ids = NetworkIds::default();
        let id = ids
            .id("Cafe", EncryptionType::None)
            .expect("BUG: a new table has ids left");
        answer_connect(
            WifiJoinId(1),
            ids.join(BmcState::FactoryDefault, false, id, None),
            BmcState::FactoryDefault,
            |_, _| Err(WifiSetupError::InProgress),
            &compositor,
        );
        assert_eq!(
            answers(&compositor),
            [(
                WifiJoinId(1),
                WifiJoinAnswer::Declined(WifiConnectDecline::Busy)
            )]
        );
    }

    #[tokio::test]
    async fn each_join_is_answered_under_its_own_id() {
        let compositor = RecordingCompositor::default();
        let device = FakeDevice {
            joins_left: Cell::new(1),
            ..FakeDevice::in_state(BmcState::FactoryDefault)
        };
        let commands = [WifiJoinId(1), WifiJoinId(2)]
            .map(|join| WifiSetupCommand::ConnectHidden {
                join,
                ssid: "Hidden".to_owned(),
                encryption: EncryptionType::None,
                password: None,
            })
            .into();
        serve_all(commands, &device, &compositor).await;
        assert_eq!(
            answers(&compositor),
            [
                (WifiJoinId(1), WifiJoinAnswer::Started),
                (
                    WifiJoinId(2),
                    WifiJoinAnswer::Declined(WifiConnectDecline::Busy)
                ),
            ]
        );
    }

    #[test]
    fn a_refused_connect_never_starts_a_join() {
        let mut ids = NetworkIds::default();
        let secured = ids
            .id("Home", EncryptionType::Wpa2)
            .expect("BUG: a new table has ids left");
        let never_handed_out = secured + 1;
        for (state, id, password, reason) in [
            (
                BmcState::FactoryDefault,
                never_handed_out,
                None,
                WifiConnectDecline::UnknownNetwork,
            ),
            (
                BmcState::Operational,
                secured,
                Some("pass".to_owned()),
                WifiConnectDecline::NotInSetup,
            ),
            (
                BmcState::FactoryDefault,
                secured,
                None,
                WifiConnectDecline::MissingPassword,
            ),
        ] {
            let compositor = RecordingCompositor::default();
            answer_connect(
                WifiJoinId(1),
                ids.join(state, false, id, password),
                state,
                |_, _| panic!("started a join refused as {reason:?}"),
                &compositor,
            );
            assert_eq!(
                answers(&compositor),
                [(WifiJoinId(1), WifiJoinAnswer::Declined(reason))]
            );
        }
    }

    #[test]
    fn a_started_join_is_answered_as_started() {
        let compositor = RecordingCompositor::default();
        let mut ids = NetworkIds::default();
        let id = ids
            .id("Home", EncryptionType::Wpa2)
            .expect("BUG: a new table has ids left");
        let joined = RefCell::new(None);
        answer_connect(
            WifiJoinId(1),
            ids.join(
                BmcState::WifiReconfiguration,
                false,
                id,
                Some("pass".to_owned()),
            ),
            BmcState::WifiReconfiguration,
            |config: WifiNetworkConfig, setup| {
                joined.replace(Some((config.ssid, setup)));
                Ok(())
            },
            &compositor,
        );
        assert_eq!(
            joined.into_inner(),
            Some(("Home".to_owned(), SetupJoin::Reconfiguration))
        );
        assert_eq!(
            answers(&compositor),
            [(WifiJoinId(1), WifiJoinAnswer::Started)]
        );
    }

    fn item(ssid: &str, signal_level: i32, encryption_type: EncryptionType) -> WifiScanItem {
        WifiScanItem::new(ssid.to_owned(), signal_level, encryption_type)
    }

    #[test]
    fn a_network_keeps_its_id_on_a_later_scan() {
        let mut ids = NetworkIds::default();
        let first = ids.entries(
            vec![
                item("Cafe", -60, EncryptionType::None),
                item("Home", -50, EncryptionType::Wpa2),
            ],
            &BTreeSet::new(),
        );
        let later = ids.entries(
            vec![item("Home", -70, EncryptionType::Wpa2)],
            &BTreeSet::new(),
        );
        assert_eq!(later[0].id, first[1].id);
    }

    #[test]
    fn one_name_with_two_encryptions_is_two_networks() {
        let mut ids = NetworkIds::default();
        let entries = ids.entries(
            vec![
                item("Home", -50, EncryptionType::Wpa2),
                item("Home", -55, EncryptionType::Wpa2_3),
            ],
            &BTreeSet::new(),
        );
        assert_ne!(entries[0].id, entries[1].id);
    }

    #[test]
    fn an_entry_with_no_signal_is_left_out() {
        let mut ids = NetworkIds::default();
        let entries = ids.entries(
            vec![
                item("Lost", 0, EncryptionType::Wpa2),
                item("Home", -50, EncryptionType::Wpa2),
            ],
            &BTreeSet::new(),
        );
        let names: Vec<_> = entries.iter().map(|entry| entry.ssid.as_str()).collect();
        assert_eq!(names, ["Home"]);
    }

    #[test]
    fn a_name_holding_a_nul_joins_by_that_name() {
        let mut ids = NetworkIds::default();
        let entries = ids.entries(
            vec![item("Home\0Guest", -50, EncryptionType::Wpa2)],
            &BTreeSet::new(),
        );
        let [entry] = entries.as_slice() else {
            panic!("BUG: the network is listed, got {entries:?}");
        };
        let (config, _) = ids
            .join(
                BmcState::FactoryDefault,
                false,
                entry.id,
                Some("pass".to_owned()),
            )
            .expect("BUG: a factory-default device joins a scanned network");
        assert_eq!(config.ssid, "Home\0Guest");
    }

    #[test]
    fn only_an_open_network_reads_as_unsecured() {
        let mut ids = NetworkIds::default();
        let entries = ids.entries(
            vec![
                item("Cafe", -60, EncryptionType::None),
                item("Old", -60, EncryptionType::Wep),
            ],
            &BTreeSet::new(),
        );
        let secured: Vec<_> = entries.iter().map(|entry| entry.secured).collect();
        assert_eq!(secured, [false, true]);
    }

    #[test]
    fn a_connect_joins_the_entry_its_id_named_with_its_encryption() {
        let mut ids = NetworkIds::default();
        let entries = ids.entries(
            vec![
                item("Home", -50, EncryptionType::Wpa2),
                item("Home", -55, EncryptionType::Wpa2_3),
            ],
            &BTreeSet::new(),
        );
        let (config, setup) = ids
            .join(
                BmcState::FactoryDefault,
                false,
                entries[1].id,
                Some("pass".to_owned()),
            )
            .expect("BUG: a factory-default device joins a scanned network");
        assert_eq!(
            (
                config.ssid.as_str(),
                config.encryption,
                config.password.as_deref(),
                setup
            ),
            (
                "Home",
                EncryptionType::Wpa2_3,
                Some("pass"),
                SetupJoin::First
            )
        );
    }

    #[test]
    fn a_secured_network_given_no_password_is_declined() {
        let mut ids = NetworkIds::default();
        let id = ids
            .id("Home", EncryptionType::Wpa2)
            .expect("BUG: a new table has ids left");
        for password in [None, Some(String::new())] {
            assert_eq!(
                ids.join(BmcState::FactoryDefault, false, id, password.clone())
                    .map(|_| ()),
                Err(WifiConnectDecline::MissingPassword),
                "{password:?}"
            );
        }
    }

    #[test]
    fn an_open_network_drops_a_password_it_was_given() {
        let mut ids = NetworkIds::default();
        let id = ids
            .id("Cafe", EncryptionType::None)
            .expect("BUG: a new table has ids left");
        let (config, _) = ids
            .join(
                BmcState::FactoryDefault,
                false,
                id,
                Some("stray".to_owned()),
            )
            .expect("BUG: an open network joins whatever it was given");
        assert_eq!(config.password, None);
    }

    #[test]
    fn a_connect_while_reconfiguring_reconfigures() {
        let mut ids = NetworkIds::default();
        let id = ids
            .id("Cafe", EncryptionType::None)
            .expect("BUG: a new table has ids left");
        let (_, setup) = ids
            .join(BmcState::WifiReconfiguration, false, id, None)
            .expect("BUG: a reconfiguring device joins a scanned network");
        assert_eq!(setup, SetupJoin::Reconfiguration);
    }

    #[test]
    fn a_connect_outside_the_wifi_setup_is_declined() {
        let mut ids = NetworkIds::default();
        let id = ids
            .id("Home", EncryptionType::Wpa2)
            .expect("BUG: a new table has ids left");
        for state in [
            BmcState::SetupPending,
            BmcState::Operational,
            BmcState::Unsupported,
        ] {
            assert_eq!(
                ids.join(state, false, id, None).map(|_| ()),
                Err(WifiConnectDecline::NotInSetup),
                "{state}"
            );
        }
    }

    #[test]
    fn a_connect_to_an_id_never_handed_out_is_declined() {
        let ids = NetworkIds::default();
        assert_eq!(
            ids.join(BmcState::FactoryDefault, false, 0, None)
                .map(|_| ()),
            Err(WifiConnectDecline::UnknownNetwork)
        );
    }

    #[tokio::test]
    async fn a_hidden_connect_joins_the_network_it_names_unscanned() {
        let compositor = RecordingCompositor::default();
        let device = FakeDevice::in_state(BmcState::WifiReconfiguration);
        serve_all(
            vec![WifiSetupCommand::ConnectHidden {
                join: WifiJoinId(1),
                ssid: "Hidden".to_owned(),
                encryption: EncryptionType::Wpa2_3,
                password: Some("pass".to_owned()),
            }],
            &device,
            &compositor,
        )
        .await;
        assert_eq!(
            device.joined(),
            [(
                "Hidden".to_owned(),
                EncryptionType::Wpa2_3,
                Some("pass".to_owned()),
                SetupJoin::Reconfiguration
            )]
        );
        assert_eq!(
            answers(&compositor),
            [(WifiJoinId(1), WifiJoinAnswer::Started)]
        );
    }

    #[test]
    fn a_refused_hidden_connect_says_why() {
        for (state, ssid, password, reason) in [
            (
                BmcState::FactoryDefault,
                " ",
                Some("pass"),
                WifiConnectDecline::MissingName,
            ),
            (
                BmcState::Operational,
                "Hidden",
                Some("pass"),
                WifiConnectDecline::NotInSetup,
            ),
            (
                BmcState::FactoryDefault,
                "Hidden",
                Some(""),
                WifiConnectDecline::MissingPassword,
            ),
        ] {
            assert_eq!(
                join_hidden(
                    state,
                    false,
                    ssid.to_owned(),
                    EncryptionType::Wpa2,
                    password.map(str::to_owned)
                )
                .map(|_| ()),
                Err(reason),
                "{state} {ssid:?}"
            );
        }
    }

    #[test]
    fn an_open_hidden_network_drops_a_password_it_was_given() {
        let (config, _) = join_hidden(
            BmcState::FactoryDefault,
            false,
            "Hidden".to_owned(),
            EncryptionType::None,
            Some("stray".to_owned()),
        )
        .expect("BUG: an open hidden network joins whatever it was given");
        assert_eq!(config.password, None);
    }
}
