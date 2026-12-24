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

//! Server state and dispatch for `deck_wifi_setup_v1`.
//!
//! Remembers whether a client has joined the setup AP, to replay it on bind,
//! buffers the overlay's requests as [`WifiSetupCommand`]s,
//! and holds each join's object until bmc answers it.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use ::deck_wifi_setup_v1::server::deck_wifi_join_v1::{self, DeckWifiJoinV1};
use ::deck_wifi_setup_v1::server::deck_wifi_setup_v1::{self, DeckWifiSetupV1};
use bmc::compositor::{
    WifiConnectDecline, WifiJoinAnswer, WifiJoinId, WifiScanAnswer, WifiSetupCommand,
};
use bmc_net_types::wifi::EncryptionType;
use smithay::reexports::wayland_server::backend::ClientId;
use smithay::reexports::wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, WEnum,
};

use super::state::CompositorState;
use super::wire_text::wire_text;

#[derive(Debug, Default)]
pub struct WifiSetupState {
    pub resources: Vec<DeckWifiSetupV1>,
    pub setup_client: bool,
    /// The network the device stays on, replayed to a client that binds later.
    pub staying_on: Option<String>,
    /// Whether any bound resource understands `staying_on`,
    /// read by bmc off the compositor thread.
    pub offers_staying_on: Arc<AtomicBool>,
    pub pending_commands: Vec<WifiSetupCommand>,
    joins: HashMap<WifiJoinId, DeckWifiJoinV1>,
    next_join: u64,
}

impl WifiSetupState {
    /// A client that vanishes without a `destroy` is reaped on the next emit.
    fn prune(&mut self) {
        self.resources.retain(Resource::is_alive);
        self.publish_offers_staying_on();
    }

    fn publish_offers_staying_on(&self) {
        let offers = self
            .resources
            .iter()
            .any(|r| r.version() >= deck_wifi_setup_v1::EVT_STAYING_ON_SINCE);
        self.offers_staying_on.store(offers, Ordering::Relaxed);
    }

    pub fn drain_commands(&mut self) -> Vec<WifiSetupCommand> {
        std::mem::take(&mut self.pending_commands)
    }

    /// Answer a scan: its entries, then the `scan_done`
    /// that closes them, or one `scan_failed`.
    pub fn scan(&mut self, answer: &WifiScanAnswer) {
        self.prune();
        for r in &self.resources {
            match answer {
                WifiScanAnswer::Found(entries) => {
                    for entry in entries {
                        r.network(
                            entry.id,
                            wire_text(entry.ssid.as_str()),
                            entry.signal_dbm,
                            u32::from(entry.secured),
                        );
                    }
                    if r.version() >= deck_wifi_setup_v1::EVT_REMEMBERED_SINCE {
                        for entry in entries.iter().filter(|e| e.remembered) {
                            r.remembered(entry.id);
                        }
                    }
                    r.scan_done();
                }
                WifiScanAnswer::Failed => r.scan_failed(),
            }
        }
    }

    pub fn set_setup_client(&mut self, joined: bool) {
        if self.setup_client == joined {
            return;
        }
        self.setup_client = joined;
        self.prune();
        for r in &self.resources {
            r.setup_client(u32::from(joined));
        }
    }

    /// Tell the clients that understand it which network the device stays on,
    /// and the clients that bind later.
    pub fn set_staying_on(&mut self, ssid: Option<String>) {
        self.prune();
        for r in &self.resources {
            send_staying_on(r, ssid.as_deref());
        }
        self.staying_on = ssid;
    }

    fn hold_join(&mut self, join: DeckWifiJoinV1) -> WifiJoinId {
        let id = WifiJoinId(self.next_join);
        self.next_join += 1;
        self.joins.insert(id, join);
        id
    }

    /// Send `answer` on the join `join` names, which destroys its object.
    pub fn answer_join(&mut self, join: WifiJoinId, answer: WifiJoinAnswer) {
        let Some(resource) = self.joins.remove(&join) else {
            return;
        };
        match answer {
            WifiJoinAnswer::Started => resource.started(),
            WifiJoinAnswer::Declined(reason) => resource.declined(decline_reason(reason)),
        }
    }

    /// Answer the join of a command bmc never received, so its overlay is not left waiting.
    pub fn decline_undelivered(&mut self, command: &WifiSetupCommand) {
        match command {
            WifiSetupCommand::Connect { join, .. }
            | WifiSetupCommand::ConnectHidden { join, .. } => {
                let unavailable = WifiJoinAnswer::Declined(WifiConnectDecline::Unavailable);
                self.answer_join(*join, unavailable);
            }
            WifiSetupCommand::Scan
            | WifiSetupCommand::StartAccessPoint
            | WifiSetupCommand::Close
            | WifiSetupCommand::StopJoin => {}
        }
    }

    #[cfg(test)]
    fn held_joins(&self) -> usize {
        self.joins.len()
    }
}

fn send_staying_on(resource: &DeckWifiSetupV1, ssid: Option<&str>) {
    if resource.version() >= deck_wifi_setup_v1::EVT_STAYING_ON_SINCE {
        resource.staying_on(wire_text(ssid.unwrap_or_default()));
    }
}

fn decline_reason(reason: WifiConnectDecline) -> deck_wifi_join_v1::DeclineReason {
    use deck_wifi_join_v1::DeclineReason;
    match reason {
        WifiConnectDecline::Busy => DeclineReason::Busy,
        WifiConnectDecline::UnknownNetwork => DeclineReason::UnknownNetwork,
        WifiConnectDecline::NotInSetup => DeclineReason::NotInSetup,
        WifiConnectDecline::MissingPassword => DeclineReason::MissingPassword,
        WifiConnectDecline::MissingName => DeclineReason::MissingName,
        WifiConnectDecline::Unavailable => DeclineReason::Unavailable,
    }
}

impl GlobalDispatch<DeckWifiSetupV1, ()> for CompositorState {
    fn bind(
        state: &mut Self,
        _handle: &DisplayHandle,
        _client: &Client,
        resource: New<DeckWifiSetupV1>,
        (): &(),
        data_init: &mut DataInit<'_, Self>,
    ) {
        let resource = data_init.init(resource, ());
        resource.setup_client(u32::from(state.wifi_setup.setup_client));
        send_staying_on(&resource, state.wifi_setup.staying_on.as_deref());
        state.wifi_setup.resources.push(resource);
        state.wifi_setup.publish_offers_staying_on();
    }
}

impl Dispatch<DeckWifiSetupV1, ()> for CompositorState {
    fn request(
        state: &mut Self,
        _client: &Client,
        resource: &DeckWifiSetupV1,
        request: deck_wifi_setup_v1::Request,
        (): &(),
        _dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, Self>,
    ) {
        let command = match request {
            deck_wifi_setup_v1::Request::Scan => WifiSetupCommand::Scan,
            deck_wifi_setup_v1::Request::Connect { join, id, password } => {
                let join = state.wifi_setup.hold_join(data_init.init(join, ()));
                WifiSetupCommand::Connect { join, id, password }
            }
            deck_wifi_setup_v1::Request::ConnectHidden {
                join,
                ssid,
                encryption,
                password,
            } => {
                let join = data_init.init(join, ());
                let Some(encryption) = encryption_type(encryption) else {
                    resource.post_error(
                        deck_wifi_setup_v1::Error::InvalidEncryption,
                        "connect_hidden named no encryption entry",
                    );
                    return;
                };
                WifiSetupCommand::ConnectHidden {
                    join: state.wifi_setup.hold_join(join),
                    ssid,
                    encryption,
                    password,
                }
            }
            deck_wifi_setup_v1::Request::StartAccessPoint => WifiSetupCommand::StartAccessPoint,
            deck_wifi_setup_v1::Request::Close => WifiSetupCommand::Close,
            deck_wifi_setup_v1::Request::StopJoin => WifiSetupCommand::StopJoin,
            // `destroyed` drops the resource.
            deck_wifi_setup_v1::Request::Destroy => return,
            // By opcode: a later request's `Debug` would print its arguments,
            // a secret among them.
            other => {
                tracing::warn!(
                    opcode = other.opcode(),
                    "Unknown deck_wifi_setup_v1 request"
                );
                return;
            }
        };
        state.wifi_setup.pending_commands.push(command);
    }

    /// Also on a client that went away without a `destroy`,
    /// whose screen no longer lists networks.
    fn destroyed(state: &mut Self, _client: ClientId, resource: &DeckWifiSetupV1, (): &()) {
        state.wifi_setup.resources.retain(|r| r != resource);
        state.wifi_setup.publish_offers_staying_on();
    }
}

/// The interface has no requests: the compositor sends its one event and destroys it.
impl Dispatch<DeckWifiJoinV1, ()> for CompositorState {
    fn request(
        _state: &mut Self,
        _client: &Client,
        _resource: &DeckWifiJoinV1,
        _request: deck_wifi_join_v1::Request,
        (): &(),
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, Self>,
    ) {
    }
}

fn encryption_type(encryption: WEnum<deck_wifi_setup_v1::Encryption>) -> Option<EncryptionType> {
    use deck_wifi_setup_v1::Encryption;
    match encryption.into_result().ok()? {
        Encryption::None => Some(EncryptionType::None),
        Encryption::Wep => Some(EncryptionType::Wep),
        Encryption::WepShared => Some(EncryptionType::WepShared),
        Encryption::Wpa => Some(EncryptionType::Wpa),
        Encryption::WpaWpa2 => Some(EncryptionType::Wpa1_2),
        Encryption::Wpa2 => Some(EncryptionType::Wpa2),
        Encryption::Wpa2Wpa3 => Some(EncryptionType::Wpa2_3),
        _ => None,
    }
}

pub fn create_global(display: &DisplayHandle) {
    display.create_global::<CompositorState, DeckWifiSetupV1, ()>(
        DeckWifiSetupV1::interface().version,
        (),
    );
}

/// Drives a real in-process Wayland client/server pair,
/// so every message is checked as the overlay sends and sees it.
#[cfg(test)]
mod bind_wire_test {
    use std::io::ErrorKind;
    use std::os::unix::net::UnixStream;
    use std::sync::Arc;

    use ::deck_wifi_setup_v1::client::deck_wifi_join_v1::{self as join_api, DeclineReason};
    use ::deck_wifi_setup_v1::client::deck_wifi_setup_v1 as client_api;
    use bmc::compositor::{
        WifiConnectDecline, WifiJoinAnswer, WifiJoinId, WifiScanAnswer, WifiScanEntry,
        WifiSetupCommand,
    };
    use bmc_platform::{HardwareProfile, Product};
    use smithay::reexports::wayland_server::Display;
    use wayland_client::backend::WaylandError;
    use wayland_client::protocol::wl_registry;
    use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle, WEnum};

    use crate::compositor::state::{ClientState, CompositorState};

    #[derive(Clone, Debug, PartialEq, Eq)]
    enum Heard {
        Network {
            id: u32,
            ssid: String,
            signal_dbm: i32,
            secured: u32,
        },
        ScanDone,
        SetupClient(u32),
        ScanFailed,
        Remembered(u32),
        StayingOn(String),
        /// The join the test tagged with this number started.
        Started(u32),
        /// The join the test tagged with this number was declined.
        Declined(u32, WEnum<DeclineReason>),
    }

    struct TestClient {
        // How many times the global is bound.
        // Requests go out on the first bind.
        binds: usize,
        version: u32,
        wifi_setup: Option<client_api::DeckWifiSetupV1>,
        heard: Vec<Heard>,
    }

    impl Dispatch<wl_registry::WlRegistry, ()> for TestClient {
        fn event(
            state: &mut Self,
            registry: &wl_registry::WlRegistry,
            event: wl_registry::Event,
            (): &(),
            _: &Connection,
            qh: &QueueHandle<Self>,
        ) {
            if let wl_registry::Event::Global {
                name,
                interface,
                version,
            } = event
                && interface == "deck_wifi_setup_v1"
            {
                for _ in 0..state.binds {
                    let bound = registry.bind(name, version.min(state.version), qh, ());
                    state.wifi_setup.get_or_insert(bound);
                }
            }
        }
    }

    impl Dispatch<client_api::DeckWifiSetupV1, ()> for TestClient {
        fn event(
            state: &mut Self,
            _: &client_api::DeckWifiSetupV1,
            event: client_api::Event,
            (): &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            state.heard.push(match event {
                client_api::Event::Network {
                    id,
                    ssid,
                    signal_dbm,
                    secured,
                } => Heard::Network {
                    id,
                    ssid,
                    signal_dbm,
                    secured,
                },
                client_api::Event::ScanDone => Heard::ScanDone,
                client_api::Event::SetupClient { joined } => Heard::SetupClient(joined),
                client_api::Event::ScanFailed => Heard::ScanFailed,
                client_api::Event::Remembered { id } => Heard::Remembered(id),
                client_api::Event::StayingOn { ssid } => Heard::StayingOn(ssid),
                other => panic!("BUG: an event this test does not know: {other:?}"),
            });
        }
    }

    impl Dispatch<join_api::DeckWifiJoinV1, u32> for TestClient {
        fn event(
            state: &mut Self,
            _: &join_api::DeckWifiJoinV1,
            event: join_api::Event,
            tag: &u32,
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            state.heard.push(match event {
                join_api::Event::Started => Heard::Started(*tag),
                join_api::Event::Declined { reason } => Heard::Declined(*tag, reason),
                other => panic!("BUG: an event this test does not know: {other:?}"),
            });
        }
    }

    struct Wire {
        display: Display<CompositorState>,
        compositor: CompositorState,
        conn: Connection,
        queue: EventQueue<TestClient>,
        client: TestClient,
    }

    impl Wire {
        /// A compositor and a client that has seen its globals
        /// and bound `deck_wifi_setup_v1`.
        fn bound() -> Self {
            Self::bound_times(1)
        }

        fn bound_times(binds: usize) -> Self {
            let mut wire = Self::advertised(binds, 1);
            // What the binds replay is left for `hear`.
            wire.send_requests();
            wire
        }

        fn bound_at(version: u32) -> Self {
            let mut wire = Self::advertised(1, version);
            wire.send_requests();
            wire
        }

        /// As [`Self::bound_times`], with the binds
        /// queued on the client but not yet sent.
        fn advertised(binds: usize, version: u32) -> Self {
            let display: Display<CompositorState> =
                Display::new().expect("BUG: test Wayland display should initialize");
            let compositor = CompositorState::new(
                &display,
                480,
                1280,
                480,
                1280,
                60_000,
                "test-seat",
                &HardwareProfile::for_product(Product::Bmc100),
            );
            let (server_stream, client_stream) =
                UnixStream::pair().expect("BUG: unix socket pair should be creatable");
            display
                .handle()
                .insert_client(server_stream, Arc::new(ClientState::default()))
                .expect("BUG: test client stream should be insertable into a fresh display");
            let conn = Connection::from_socket(client_stream)
                .expect("BUG: test client socket should form a valid connection");
            let queue = conn.new_event_queue();
            let mut wire = Self {
                display,
                compositor,
                conn,
                queue,
                client: TestClient {
                    binds,
                    version,
                    wifi_setup: None,
                    heard: Vec::new(),
                },
            };
            wire.conn.display().get_registry(&wire.queue.handle(), ());
            wire.round_trip();
            wire
        }

        fn round_trip(&mut self) {
            self.conn
                .flush()
                .expect("BUG: test client flush should succeed on a live socket pair");
            self.display
                .dispatch_clients(&mut self.compositor)
                .expect("BUG: test server dispatch should succeed on a live socket pair");
            self.display
                .flush_clients()
                .expect("BUG: test server flush should succeed on a live socket pair");
            self.queue
                .blocking_dispatch(&mut self.client)
                .expect("BUG: test client dispatch should succeed once the server has replied");
        }

        /// Send the client's requests and let the server take them in.
        fn send_requests(&mut self) {
            self.conn
                .flush()
                .expect("BUG: test client flush should succeed on a live socket pair");
            self.display
                .dispatch_clients(&mut self.compositor)
                .expect("BUG: test server dispatch should succeed on a live socket pair");
        }

        /// What the server has sent since, read without waiting for more,
        /// so an emit that sends nothing fails the test rather than hanging it.
        fn hear(&mut self) -> Vec<Heard> {
            self.display
                .flush_clients()
                .expect("BUG: test server flush should succeed on a live socket pair");
            if let Some(guard) = self.queue.prepare_read() {
                match guard.read() {
                    Ok(_) => {}
                    Err(WaylandError::Io(error)) if error.kind() == ErrorKind::WouldBlock => {}
                    Err(error) => panic!("BUG: test client read failed: {error}"),
                }
            }
            self.queue
                .dispatch_pending(&mut self.client)
                .expect("BUG: test client dispatch should succeed on what it has read");
            std::mem::take(&mut self.client.heard)
        }

        fn wifi_setup(&self) -> &client_api::DeckWifiSetupV1 {
            self.client
                .wifi_setup
                .as_ref()
                .expect("BUG: deck_wifi_setup_v1 should have been advertised")
        }

        /// Ask to join the scanned network `id`, its answer tagged `tag`.
        fn connect(&self, tag: u32, id: u32, password: Option<&str>) {
            self.wifi_setup()
                .connect(id, password.map(str::to_owned), &self.queue.handle(), tag);
        }
    }

    #[test]
    fn a_bind_learns_whether_a_client_has_joined() {
        let mut wire = Wire::advertised(1, 1);
        wire.compositor.wifi_setup.set_setup_client(true);
        wire.send_requests();
        assert_eq!(wire.hear(), [Heard::SetupClient(1)]);
    }

    fn entry(id: u32, ssid: &str, remembered: bool) -> WifiScanEntry {
        WifiScanEntry {
            id,
            ssid: ssid.to_owned(),
            signal_dbm: -50,
            secured: true,
            remembered,
        }
    }

    #[test]
    fn a_version_1_client_hears_neither_staying_on_nor_remembered() {
        let mut wire = Wire::advertised(1, 1);
        wire.compositor
            .wifi_setup
            .set_staying_on(Some("HomeNet".to_owned()));
        wire.send_requests();
        wire.compositor
            .wifi_setup
            .scan(&WifiScanAnswer::Found(vec![entry(3, "HomeNet", true)]));
        assert_eq!(
            wire.hear()
                .into_iter()
                .filter(|h| matches!(h, Heard::StayingOn(_) | Heard::Remembered(_)))
                .collect::<Vec<_>>(),
            []
        );
    }

    #[test]
    fn a_version_2_bind_learns_the_network_the_device_stays_on() {
        let mut wire = Wire::advertised(1, 2);
        wire.compositor
            .wifi_setup
            .set_staying_on(Some("HomeNet".to_owned()));
        wire.send_requests();
        assert_eq!(
            wire.hear(),
            [
                Heard::SetupClient(0),
                Heard::StayingOn("HomeNet".to_owned())
            ]
        );
    }

    #[test]
    fn staying_on_cleared_is_announced_as_an_empty_name() {
        let mut wire = Wire::bound_at(2);
        wire.hear();
        wire.compositor
            .wifi_setup
            .set_staying_on(Some("HomeNet".to_owned()));
        wire.compositor.wifi_setup.set_staying_on(None);
        assert_eq!(
            wire.hear(),
            [
                Heard::StayingOn("HomeNet".to_owned()),
                Heard::StayingOn(String::new())
            ]
        );
    }

    #[test]
    fn remembered_networks_are_marked_between_the_entries_and_scan_done() {
        let mut wire = Wire::bound_at(2);
        wire.hear();
        wire.compositor.wifi_setup.scan(&WifiScanAnswer::Found(vec![
            entry(3, "HomeNet", true),
            entry(4, "Cafe", false),
            entry(5, "Office", true),
        ]));
        let heard: Vec<_> = wire
            .hear()
            .into_iter()
            .map(|h| match h {
                Heard::Network { id, .. } => format!("network {id}"),
                Heard::Remembered(id) => format!("remembered {id}"),
                Heard::ScanDone => "ScanDone".to_owned(),
                other @ (Heard::SetupClient(_)
                | Heard::ScanFailed
                | Heard::StayingOn(_)
                | Heard::Started(_)
                | Heard::Declined(..)) => format!("{other:?}"),
            })
            .collect();
        assert_eq!(
            heard,
            [
                "network 3",
                "network 4",
                "network 5",
                "remembered 3",
                "remembered 5",
                "ScanDone"
            ]
        );
    }

    #[test]
    fn the_staying_on_offer_follows_the_bound_version() {
        let offered = |version| {
            let wire = Wire::bound_at(version);
            wire.compositor
                .wifi_setup
                .offers_staying_on
                .load(std::sync::atomic::Ordering::Relaxed)
        };
        assert_eq!((offered(1), offered(2)), (false, true));
    }

    #[test]
    fn a_client_gone_without_destroy_no_longer_offers_staying_on() {
        let Wire {
            mut display,
            mut compositor,
            conn,
            queue,
            client,
        } = Wire::bound_at(2);
        drop((client, queue, conn));

        display
            .dispatch_clients(&mut compositor)
            .expect("BUG: a hung-up client is reaped, not an error");

        assert!(
            !compositor
                .wifi_setup
                .offers_staying_on
                .load(std::sync::atomic::Ordering::Relaxed)
        );
    }

    #[test]
    fn the_new_requests_reach_bmc_as_commands() {
        let mut wire = Wire::bound_at(2);
        wire.wifi_setup().start_access_point();
        wire.wifi_setup().close();
        wire.wifi_setup().stop_join();
        wire.send_requests();
        assert_eq!(
            wire.compositor.wifi_setup.drain_commands(),
            [
                WifiSetupCommand::StartAccessPoint,
                WifiSetupCommand::Close,
                WifiSetupCommand::StopJoin
            ]
        );
    }

    #[test]
    fn a_client_reported_joined_twice_is_announced_once() {
        let mut wire = Wire::bound();
        wire.hear();
        wire.compositor.wifi_setup.set_setup_client(true);
        wire.compositor.wifi_setup.set_setup_client(true);
        assert_eq!(wire.hear(), [Heard::SetupClient(1)]);
    }

    #[test]
    fn the_overlay_requests_reach_bmc_as_commands() {
        let mut wire = Wire::bound();
        wire.wifi_setup().scan();
        wire.connect(0, 7, Some("hunter22"));
        wire.connect(1, 8, None);
        wire.send_requests();
        assert_eq!(
            wire.compositor.wifi_setup.drain_commands(),
            [
                WifiSetupCommand::Scan,
                WifiSetupCommand::Connect {
                    join: WifiJoinId(0),
                    id: 7,
                    password: Some("hunter22".to_owned())
                },
                WifiSetupCommand::Connect {
                    join: WifiJoinId(1),
                    id: 8,
                    password: None
                },
            ]
        );
    }

    #[test]
    fn a_hidden_connect_reaches_bmc_with_the_encryption_it_named() {
        use bmc_net_types::wifi::EncryptionType;
        use client_api::Encryption;

        let pairs = [
            (Encryption::None, EncryptionType::None),
            (Encryption::Wep, EncryptionType::Wep),
            (Encryption::WepShared, EncryptionType::WepShared),
            (Encryption::Wpa, EncryptionType::Wpa),
            (Encryption::WpaWpa2, EncryptionType::Wpa1_2),
            (Encryption::Wpa2, EncryptionType::Wpa2),
            (Encryption::Wpa2Wpa3, EncryptionType::Wpa2_3),
        ];
        let mut wire = Wire::bound();
        for (sent, _) in pairs {
            wire.wifi_setup().connect_hidden(
                "Hidden".to_owned(),
                sent,
                Some("pass".to_owned()),
                &wire.queue.handle(),
                0,
            );
        }
        wire.send_requests();
        let expected: Vec<_> = (0..)
            .zip(pairs)
            .map(|(join, (_, encryption))| WifiSetupCommand::ConnectHidden {
                join: WifiJoinId(join),
                ssid: "Hidden".to_owned(),
                encryption,
                password: Some("pass".to_owned()),
            })
            .collect();
        assert_eq!(wire.compositor.wifi_setup.drain_commands(), expected);
    }

    #[test]
    fn an_encryption_outside_the_enum_is_refused() {
        assert_eq!(super::encryption_type(WEnum::Unknown(99)), None);
    }

    #[test]
    fn a_scan_arrives_entry_by_entry_and_then_closes() {
        let mut wire = Wire::bound();
        wire.hear();
        wire.compositor.wifi_setup.scan(&WifiScanAnswer::Found(vec![
            WifiScanEntry {
                id: 3,
                ssid: "HomeNet".to_owned(),
                signal_dbm: -48,
                secured: true,
                remembered: false,
            },
            WifiScanEntry {
                id: 4,
                ssid: "Cafe Guest".to_owned(),
                signal_dbm: -58,
                secured: false,
                remembered: false,
            },
        ]));
        assert_eq!(
            wire.hear(),
            [
                Heard::Network {
                    id: 3,
                    ssid: "HomeNet".to_owned(),
                    signal_dbm: -48,
                    secured: 1
                },
                Heard::Network {
                    id: 4,
                    ssid: "Cafe Guest".to_owned(),
                    signal_dbm: -58,
                    secured: 0
                },
                Heard::ScanDone,
            ]
        );
    }

    #[test]
    fn a_failed_scan_closes_with_scan_failed_and_no_scan_done() {
        let mut wire = Wire::bound();
        wire.hear();
        wire.compositor.wifi_setup.scan(&WifiScanAnswer::Failed);
        assert_eq!(wire.hear(), [Heard::ScanFailed]);
    }

    #[test]
    fn a_declined_join_carries_its_reason() {
        let mut wire = Wire::bound();
        wire.hear();
        for (tag, (reason, on_the_wire)) in (0..).zip([
            (WifiConnectDecline::Busy, DeclineReason::Busy),
            (
                WifiConnectDecline::UnknownNetwork,
                DeclineReason::UnknownNetwork,
            ),
            (WifiConnectDecline::NotInSetup, DeclineReason::NotInSetup),
            (
                WifiConnectDecline::MissingPassword,
                DeclineReason::MissingPassword,
            ),
            (WifiConnectDecline::MissingName, DeclineReason::MissingName),
            (WifiConnectDecline::Unavailable, DeclineReason::Unavailable),
        ]) {
            wire.connect(tag, 7, None);
            wire.send_requests();
            wire.compositor
                .wifi_setup
                .answer_join(WifiJoinId(tag.into()), WifiJoinAnswer::Declined(reason));
            assert_eq!(
                wire.hear(),
                [Heard::Declined(tag, WEnum::Value(on_the_wire))],
                "{reason:?}"
            );
        }
    }

    #[test]
    fn each_answer_reaches_the_join_it_names_alone() {
        let mut wire = Wire::bound();
        wire.hear();
        wire.connect(10, 7, None);
        wire.connect(11, 8, None);
        wire.send_requests();
        let joins = wire.compositor.wifi_setup.drain_commands();
        let [
            WifiSetupCommand::Connect { join: first, .. },
            WifiSetupCommand::Connect { join: second, .. },
        ] = joins.as_slice()
        else {
            panic!("BUG: two connects make two commands, got {joins:?}");
        };
        wire.compositor
            .wifi_setup
            .answer_join(*second, WifiJoinAnswer::Started);
        wire.compositor
            .wifi_setup
            .answer_join(*first, WifiJoinAnswer::Declined(WifiConnectDecline::Busy));
        assert_eq!(
            wire.hear(),
            [
                Heard::Started(11),
                Heard::Declined(10, WEnum::Value(DeclineReason::Busy)),
            ]
        );
    }

    #[test]
    fn an_answered_join_is_held_no_longer() {
        let mut wire = Wire::bound();
        wire.hear();
        wire.connect(0, 7, None);
        wire.send_requests();
        assert_eq!(wire.compositor.wifi_setup.held_joins(), 1);
        wire.compositor
            .wifi_setup
            .answer_join(WifiJoinId(0), WifiJoinAnswer::Started);
        assert_eq!(
            (wire.hear(), wire.compositor.wifi_setup.held_joins()),
            (vec![Heard::Started(0)], 0)
        );
    }

    #[test]
    fn a_join_bmc_never_received_is_declined_as_unavailable() {
        let mut wire = Wire::bound();
        wire.hear();
        wire.wifi_setup().scan();
        wire.connect(4, 7, None);
        wire.send_requests();
        for command in wire.compositor.wifi_setup.drain_commands() {
            wire.compositor.wifi_setup.decline_undelivered(&command);
        }
        assert_eq!(
            (wire.hear(), wire.compositor.wifi_setup.held_joins()),
            (
                vec![Heard::Declined(4, WEnum::Value(DeclineReason::Unavailable))],
                0
            )
        );
    }

    #[test]
    fn a_scan_reaches_every_binding() {
        let mut wire = Wire::bound_times(2);
        wire.hear();
        wire.compositor
            .wifi_setup
            .scan(&WifiScanAnswer::Found(vec![WifiScanEntry {
                id: 3,
                ssid: "HomeNet".to_owned(),
                signal_dbm: -48,
                secured: true,
                remembered: false,
            }]));
        let network = Heard::Network {
            id: 3,
            ssid: "HomeNet".to_owned(),
            signal_dbm: -48,
            secured: 1,
        };
        assert_eq!(
            wire.hear(),
            [network.clone(), Heard::ScanDone, network, Heard::ScanDone]
        );
    }
}
