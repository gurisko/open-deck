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

//! Server state and dispatch for the vendored `deck_settings_v1` protocol.
//!
//! Tracks the bound `deck_settings_v1` resources (one per overlay client), the
//! last effective brightness, volume, night-mode state, and setup-AP SSID
//! (replayed on bind), and buffers incoming requests as [`SettingsAction`]s the
//! compositor loop drains and forwards to bmc. The cached state and request
//! buffer are testable without live Wayland resources.

use std::time::{Duration, Instant};

use ::deck_settings_v1::server::deck_settings_v1::{self, Capability, DeckSettingsV1};
use bmc::compositor::{DeclineReason, WifiState, WifiStatus};
use bmc_platform::HardwareCapabilities;
use smithay::reexports::wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource,
};

use super::layer_surface::Preemption;
use super::state::CompositorState;
use super::wire_text::wire_text;

/// A control request from the overlay, drained by the compositor loop and
/// forwarded to bmc through the widget action channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsAction {
    SetBrightness(u8),
    SetVolume(u8),
    ToggleNightMode,
    Restart,
    ReconfigureWifi,
    ForgetWifi(String),
    JoinWifi(String),
    RetryWifiNow,
    StopWifiHotspot,
    StopWifiJoin,
    OpenStore,
    CloseStore,
}

/// Whether the App Store can open from the tray, and whether it is open.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StoreState {
    pub available: bool,
    pub open: bool,
}

/// Tracks bound settings resources and the values replayed to late binders.
#[derive(Debug)]
pub struct SettingsState {
    pub resources: Vec<DeckSettingsV1>,
    /// Static capability set, emitted first on every bind.
    pub caps: Capability,
    pub last_brightness: Option<u8>,
    pub last_volume: Option<u8>,
    pub last_wifi_ap: Option<String>,
    pub last_night_mode: Option<(bool, Option<String>)>,
    pub last_wifi_status: Option<CachedWifiStatus>,
    pub last_store: StoreState,
    pub pending_actions: Vec<SettingsAction>,
}

/// The Wi-Fi state last sent, its countdown kept as the moment it ends
/// so a late binder is told the seconds left then.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CachedWifiStatus {
    pub status: WifiStatus,
    pub retry_due: Instant,
}

impl CachedWifiStatus {
    fn new(status: WifiStatus, now: Instant) -> Self {
        Self {
            retry_due: now + status.retry_in,
            status,
        }
    }

    fn at(&self, now: Instant) -> WifiStatus {
        let left = self.retry_due.saturating_duration_since(now);
        let seconds = left.as_secs() + u64::from(left.subsec_nanos() > 0);
        WifiStatus {
            retry_in: Duration::from_secs(seconds),
            ..self.status.clone()
        }
    }
}

/// The wl_seat-style capability set; sound comes from the hardware profile.
pub fn caps_for(hardware_capabilities: &HardwareCapabilities) -> Capability {
    let mut caps = Capability::Brightness | Capability::WifiSetup;
    caps.set(Capability::Sound, hardware_capabilities.sound_supported);
    caps
}

impl SettingsState {
    pub fn new(caps: Capability) -> Self {
        Self {
            resources: Vec::new(),
            caps,
            last_brightness: None,
            last_volume: None,
            last_wifi_ap: None,
            last_night_mode: None,
            last_wifi_status: None,
            last_store: StoreState::default(),
            pending_actions: Vec::new(),
        }
    }

    /// Drop dead resources. Pure over the resource list. The disconnect
    /// backstop: a client that vanishes without a `destroy` is reaped here on
    /// the next emit.
    pub fn prune(&mut self) {
        self.resources.retain(Resource::is_alive);
    }

    /// Remove a session by resource identity, on its `destroy` request. Mirrors
    /// `screen_edge.rs` rather than depending on `is_alive` during the
    /// destructor.
    pub fn remove(&mut self, resource: &DeckSettingsV1) {
        self.resources.retain(|r| r != resource);
    }

    pub fn drain_actions(&mut self) -> Vec<SettingsAction> {
        std::mem::take(&mut self.pending_actions)
    }

    /// Record the effective brightness and emit it to every live resource.
    pub fn set_brightness(&mut self, value: u8) {
        self.last_brightness = Some(value);
        self.prune();
        for r in &self.resources {
            r.brightness(u32::from(value));
        }
    }

    /// Record the setup-AP SSID (`None` = inactive) and emit it; an inactive
    /// state is sent as the empty string.
    pub fn set_wifi_ap(&mut self, ssid: Option<String>) {
        self.last_wifi_ap.clone_from(&ssid);
        self.prune();
        let s = wire_text(ssid.unwrap_or_default());
        for r in &self.resources {
            r.wifi_ap(s.clone());
        }
    }

    /// Record the effective volume and emit it to every live v2 resource with
    /// the sound capability; on non-sound platforms the emit dies here so bmc
    /// stays platform-agnostic.
    pub fn set_volume(&mut self, value: u8) {
        if !self.caps.contains(Capability::Sound) {
            return;
        }
        self.last_volume = Some(value);
        self.prune();
        for r in self.resources.iter().filter(|r| r.version() >= 2) {
            r.volume(u32::from(value));
        }
    }

    /// Record the night-mode state and emit it to every live v2 resource.
    pub fn set_night_mode(&mut self, active: bool, until: Option<String>) {
        self.prune();
        for r in self.resources.iter().filter(|r| r.version() >= 2) {
            r.night_mode(u32::from(active), until.clone().map(wire_text));
        }
        self.last_night_mode = Some((active, until));
    }

    /// Record the Wi-Fi state and emit it to every live resource that knows the event.
    pub fn set_wifi_status(&mut self, status: WifiStatus) {
        self.prune();
        for r in &self.resources {
            send_wifi_status(r, &status);
        }
        self.last_wifi_status = Some(CachedWifiStatus::new(status, Instant::now()));
    }

    /// Record the App Store's state and, when it changed, emit it to every resource that knows the event.
    pub fn set_store(&mut self, store: StoreState) {
        if store == self.last_store {
            return;
        }
        self.last_store = store;
        self.prune();
        for r in &self.resources {
            send_store(r, store);
        }
    }

    /// One-shot decline notification: no cache, no bind replay.
    pub fn restart_declined(&mut self, reason: DeclineReason) {
        let reason = match reason {
            DeclineReason::UpgradeInProgress => deck_settings_v1::DeclineReason::UpgradeInProgress,
            DeclineReason::RestartFailed => deck_settings_v1::DeclineReason::RestartFailed,
        };
        self.prune();
        for r in self.resources.iter().filter(|r| r.version() >= 2) {
            if r.version() >= deck_settings_v1::EVT_RESTART_DECLINED_REASON_SINCE {
                r.restart_declined_reason(reason);
            } else {
                r.restart_declined(wire_text(reason.english()));
            }
        }
    }

    /// One-shot notice that the tray's join of `ssid` failed: no cache, no bind replay.
    pub fn wifi_join_failed(&mut self, ssid: &str) {
        self.prune();
        for r in self
            .resources
            .iter()
            .filter(|r| r.version() >= deck_settings_v1::EVT_WIFI_JOIN_FAILED_SINCE)
        {
            r.wifi_join_failed(wire_text(ssid));
        }
    }

    /// Tell every live v3 resource how the modal overlays changed, as the wire's flag:
    /// 1 when one maps over the scene, also over another, 0 once none is left.
    /// The tray retracts on 1. No cache, no bind replay.
    pub fn set_preempted(&mut self, preemption: Preemption) {
        let active = u32::from(preemption == Preemption::Begins);
        self.prune();
        for r in self.resources.iter().filter(|r| r.version() >= 3) {
            r.preempted(active);
        }
    }
}

fn send_store(resource: &DeckSettingsV1, store: StoreState) {
    if resource.version() >= deck_settings_v1::EVT_STORE_SINCE {
        resource.store(u32::from(store.available), u32::from(store.open));
    }
}

fn send_wifi_status(resource: &DeckSettingsV1, status: &WifiStatus) {
    if resource.version() < deck_settings_v1::EVT_WIFI_STATUS_SINCE {
        return;
    }
    let state = match status.state {
        WifiState::Connected => deck_settings_v1::WifiState::Connected,
        WifiState::Joining => deck_settings_v1::WifiState::Joining,
        WifiState::Retrying => deck_settings_v1::WifiState::Retrying,
        WifiState::Offline => deck_settings_v1::WifiState::Offline,
        WifiState::Hotspot => deck_settings_v1::WifiState::Hotspot,
        WifiState::Looking => deck_settings_v1::WifiState::Looking,
    };
    let retry_in = u32::try_from(status.retry_in.as_secs()).unwrap_or(u32::MAX);
    resource.wifi_status(state, wire_text(status.ssid.clone()), retry_in);
}

impl GlobalDispatch<DeckSettingsV1, ()> for CompositorState {
    fn bind(
        state: &mut Self,
        _handle: &DisplayHandle,
        _client: &Client,
        resource: New<DeckSettingsV1>,
        (): &(),
        data_init: &mut DataInit<'_, Self>,
    ) {
        let resource = data_init.init(resource, ());
        // Capabilities go out first, before any value replay, so the overlay
        // can gate its controls before rendering. Replay current values so a
        // late binder learns the state immediately. Only emit brightness and
        // volume once bmc has reported a real value — emitting 0 on a cold
        // cache would snap the slider to minimum until the first broadcast.
        // wifi_ap empty-on-unknown is fine: empty legitimately means "setup
        // inactive".
        if resource.version() >= 2 {
            resource.capabilities(state.settings.caps);
        }
        if let Some(b) = state.settings.last_brightness {
            resource.brightness(u32::from(b));
        }
        if resource.version() >= 2 {
            if state.settings.caps.contains(Capability::Sound)
                && let Some(v) = state.settings.last_volume
            {
                resource.volume(u32::from(v));
            }
            if let Some((active, until)) = state.settings.last_night_mode.clone() {
                resource.night_mode(u32::from(active), until.map(wire_text));
            }
        }
        resource.wifi_ap(wire_text(
            state.settings.last_wifi_ap.clone().unwrap_or_default(),
        ));
        if let Some(cached) = &state.settings.last_wifi_status {
            send_wifi_status(&resource, &cached.at(Instant::now()));
        }
        send_store(&resource, state.settings.last_store);
        state.settings.resources.push(resource);
    }
}

impl Dispatch<DeckSettingsV1, ()> for CompositorState {
    #[expect(clippy::too_many_lines, reason = "one arm per protocol request")]
    fn request(
        state: &mut Self,
        _client: &Client,
        resource: &DeckSettingsV1,
        request: deck_settings_v1::Request,
        (): &(),
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, Self>,
    ) {
        match request {
            deck_settings_v1::Request::SetBrightness { value } => {
                if !state.settings.caps.contains(Capability::Brightness) {
                    tracing::warn!("ignoring set_brightness: no brightness capability");
                    return;
                }
                let clamped = u8::try_from(value.min(100))
                    .expect("BUG: value.min(100) is in 0..=100, which fits u8");
                state
                    .settings
                    .pending_actions
                    .push(SettingsAction::SetBrightness(clamped));
            }
            deck_settings_v1::Request::SetVolume { value } => {
                if !state.settings.caps.contains(Capability::Sound) {
                    tracing::warn!("ignoring set_volume: no sound capability");
                    return;
                }
                let clamped = u8::try_from(value.min(100))
                    .expect("BUG: value.min(100) is in 0..=100, which fits u8");
                state
                    .settings
                    .pending_actions
                    .push(SettingsAction::SetVolume(clamped));
            }
            deck_settings_v1::Request::ToggleNightMode => {
                state
                    .settings
                    .pending_actions
                    .push(SettingsAction::ToggleNightMode);
            }
            deck_settings_v1::Request::Restart => {
                state.settings.pending_actions.push(SettingsAction::Restart);
            }
            deck_settings_v1::Request::ReconfigureWifi => {
                if !state.settings.caps.contains(Capability::WifiSetup) {
                    tracing::warn!("ignoring reconfigure_wifi: no wifi_setup capability");
                    return;
                }
                state
                    .settings
                    .pending_actions
                    .push(SettingsAction::ReconfigureWifi);
            }
            deck_settings_v1::Request::ForgetWifi { ssid } => {
                if !state.settings.caps.contains(Capability::WifiSetup) {
                    tracing::warn!("ignoring forget_wifi: no wifi_setup capability");
                    return;
                }
                state
                    .settings
                    .pending_actions
                    .push(SettingsAction::ForgetWifi(ssid));
            }
            deck_settings_v1::Request::JoinWifi { ssid } => {
                if !state.settings.caps.contains(Capability::WifiSetup) {
                    tracing::warn!("ignoring join_wifi: no wifi_setup capability");
                    return;
                }
                state
                    .settings
                    .pending_actions
                    .push(SettingsAction::JoinWifi(ssid));
            }
            deck_settings_v1::Request::RetryWifiNow => {
                if !state.settings.caps.contains(Capability::WifiSetup) {
                    tracing::warn!("ignoring retry_wifi_now: no wifi_setup capability");
                    return;
                }
                state
                    .settings
                    .pending_actions
                    .push(SettingsAction::RetryWifiNow);
            }
            deck_settings_v1::Request::StopWifiHotspot => {
                if !state.settings.caps.contains(Capability::WifiSetup) {
                    tracing::warn!("ignoring stop_wifi_hotspot: no wifi_setup capability");
                    return;
                }
                state
                    .settings
                    .pending_actions
                    .push(SettingsAction::StopWifiHotspot);
            }
            deck_settings_v1::Request::StopWifiJoin => {
                if !state.settings.caps.contains(Capability::WifiSetup) {
                    tracing::warn!("ignoring stop_wifi_join: no wifi_setup capability");
                    return;
                }
                state
                    .settings
                    .pending_actions
                    .push(SettingsAction::StopWifiJoin);
            }
            deck_settings_v1::Request::OpenStore => {
                state
                    .settings
                    .pending_actions
                    .push(SettingsAction::OpenStore);
            }
            deck_settings_v1::Request::CloseStore => {
                state
                    .settings
                    .pending_actions
                    .push(SettingsAction::CloseStore);
            }
            deck_settings_v1::Request::Destroy => {
                // Remove this session by resource identity, mirroring
                // screen_edge.rs — do not rely on `is_alive` timing during the
                // destructor (the spec requires the session drop on destroy).
                state.settings.remove(resource);
            }
            other => tracing::warn!("Unknown deck_settings_v1 request: {other:?}"),
        }
    }
}

/// Advertise the `deck_settings_v1` global.
pub fn create_global(display: &DisplayHandle) {
    display.create_global::<CompositorState, DeckSettingsV1, ()>(
        DeckSettingsV1::interface().version,
        (),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    use bmc_platform::{HardwareProfile, Product};

    fn deck_caps() -> Capability {
        caps_for(&HardwareProfile::for_product(Product::Bmc100).capabilities())
    }

    // Note: the request clamp, `remove`-by-identity, and event fan-out all need
    // live Wayland resources, so they are exercised by the on-device path, not
    // faked here (a unit test that re-implements the clamp can never fail). The
    // two tests below cover the genuinely pure surface.

    #[test]
    fn caches_last_values_for_late_bind() {
        let mut s = SettingsState::new(deck_caps());
        // set_* without resources just records (fan-out is a no-op).
        s.set_brightness(42);
        s.set_wifi_ap(Some("Deck setup".to_owned()));
        assert_eq!(s.last_brightness, Some(42));
        assert_eq!(s.last_wifi_ap.as_deref(), Some("Deck setup"));
        s.set_wifi_ap(None);
        assert_eq!(s.last_wifi_ap, None);
    }

    #[test]
    fn drain_actions_empties_the_buffer() {
        let mut s = SettingsState::new(deck_caps());
        s.pending_actions.push(SettingsAction::ReconfigureWifi);
        assert_eq!(s.drain_actions(), vec![SettingsAction::ReconfigureWifi]);
        assert!(s.drain_actions().is_empty());
    }

    #[test]
    fn caches_volume_and_night_mode_for_late_bind() {
        let mut s = SettingsState::new(deck_caps());
        s.set_volume(35);
        s.set_night_mode(true, Some("06:30".to_owned()));
        assert_eq!(s.last_volume, Some(35));
        assert_eq!(s.last_night_mode, Some((true, Some("06:30".to_owned()))));
    }

    #[test]
    fn does_not_cache_volume_without_sound_capability() {
        let silent = HardwareCapabilities {
            sound_supported: false,
            ..HardwareProfile::for_product(Product::Bmc100).capabilities()
        };
        let mut s = SettingsState::new(caps_for(&silent));
        s.set_volume(35);
        assert_eq!(s.last_volume, None);
    }

    // restart_declined is one-shot: bind replays exactly the caches below, so
    // proving they all stay empty proves a late binder never sees a decline.
    #[test]
    fn restart_declined_populates_no_replay_cache() {
        let mut s = SettingsState::new(deck_caps());
        s.restart_declined(DeclineReason::UpgradeInProgress);
        assert_eq!(s.last_brightness, None);
        assert_eq!(s.last_volume, None);
        assert_eq!(s.last_wifi_ap, None);
        assert_eq!(s.last_night_mode, None);
    }

    #[test]
    fn the_deck_offers_every_setting() {
        assert_eq!(
            deck_caps(),
            Capability::Brightness | Capability::Sound | Capability::WifiSetup
        );
    }

    #[test]
    fn caches_last_wifi_status_for_late_bind() {
        let mut s = SettingsState::new(deck_caps());
        let status = WifiStatus {
            state: WifiState::Retrying,
            ssid: "Home".to_owned(),
            retry_in: std::time::Duration::from_secs(12),
        };
        s.set_wifi_status(status.clone());
        assert_eq!(s.last_wifi_status.map(|cached| cached.status), Some(status));
    }
}

/// Drives a real in-process Wayland client/server pair
/// so a declined restart is checked as each tray sees it:
/// a v3 bind is sent the English sentence, a v4 bind the reason as a kind.
#[cfg(test)]
mod bind_wire_test {
    use super::StoreState;
    use std::io::ErrorKind;
    use std::os::unix::net::UnixStream;
    use std::sync::Arc;

    use ::deck_settings_v1::client::deck_settings_v1::{self as client_api, DeclineReason};
    use std::time::Duration;

    use bmc::compositor::{DeclineReason as BmcDeclineReason, WifiState, WifiStatus};
    use bmc_platform::{HardwareProfile, Product};
    use smithay::reexports::wayland_server::Display;
    use wayland_client::backend::WaylandError;
    use wayland_client::protocol::wl_registry;
    use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle, WEnum};

    use super::SettingsState;
    use crate::compositor::state::{ClientState, CompositorState};

    #[derive(Default)]
    struct TestClient {
        bind_version: u32,
        settings: Option<client_api::DeckSettingsV1>,
        sentences: Vec<String>,
        reasons: Vec<WEnum<DeclineReason>>,
        retry_in: Vec<u32>,
        join_failures: Vec<String>,
        stores: Vec<(u32, u32)>,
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
                && interface == "deck_settings_v1"
            {
                state.settings = Some(registry.bind::<client_api::DeckSettingsV1, _, _>(
                    name,
                    version.min(state.bind_version),
                    qh,
                    (),
                ));
            }
        }
    }

    impl Dispatch<client_api::DeckSettingsV1, ()> for TestClient {
        fn event(
            state: &mut Self,
            _: &client_api::DeckSettingsV1,
            event: client_api::Event,
            (): &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let client_api::Event::RestartDeclined { reason } = event {
                state.sentences.push(reason);
            } else if let client_api::Event::RestartDeclinedReason { reason } = event {
                state.reasons.push(reason);
            } else if let client_api::Event::WifiStatus { retry_in, .. } = event {
                state.retry_in.push(retry_in);
            } else if let client_api::Event::WifiJoinFailed { ssid } = event {
                state.join_failures.push(ssid);
            } else if let client_api::Event::Store { available, open } = event {
                state.stores.push((available, open));
            }
        }
    }

    /// What a tray bound at `bind_version` hears of a restart declined for an upgrade in progress.
    fn decline_as_seen_at(bind_version: u32) -> TestClient {
        bound_at(
            bind_version,
            |_| {},
            |settings| {
                settings.restart_declined(BmcDeclineReason::UpgradeInProgress);
            },
        )
    }

    /// What a tray bound at `bind_version` hears: `before` runs before it binds, `after` once it has.
    fn bound_at(
        bind_version: u32,
        before: impl FnOnce(&mut SettingsState),
        after: impl FnOnce(&mut SettingsState),
    ) -> TestClient {
        let mut display: Display<CompositorState> =
            Display::new().expect("BUG: test Wayland display should initialize");
        let mut compositor = CompositorState::new(
            &display,
            480,
            1280,
            480,
            1280,
            60_000,
            "test-seat",
            &HardwareProfile::for_product(Product::Bmc100),
        );
        before(&mut compositor.settings);
        let (server_stream, client_stream) =
            UnixStream::pair().expect("BUG: unix socket pair should be creatable");
        display
            .handle()
            .insert_client(server_stream, Arc::new(ClientState::default()))
            .expect("BUG: test client stream should be insertable into a fresh display");
        let conn = Connection::from_socket(client_stream)
            .expect("BUG: test client socket should form a valid connection");
        let mut queue: EventQueue<TestClient> = conn.new_event_queue();
        let qh = queue.handle();
        let mut client = TestClient {
            bind_version,
            ..TestClient::default()
        };

        conn.display().get_registry(&qh, ());
        // The registry's globals, then the bind and what it replays.
        for _ in 0..2 {
            conn.flush()
                .expect("BUG: test client flush should succeed on a live socket pair");
            display
                .dispatch_clients(&mut compositor)
                .expect("BUG: test server dispatch should succeed on a live socket pair");
            display
                .flush_clients()
                .expect("BUG: test server flush should succeed on a live socket pair");
            queue
                .blocking_dispatch(&mut client)
                .expect("BUG: test client dispatch should succeed once the server has replied");
        }
        assert!(
            client.settings.is_some(),
            "BUG: deck_settings_v1 global should have been advertised"
        );

        after(&mut compositor.settings);
        display
            .flush_clients()
            .expect("BUG: test server flush should succeed on a live socket pair");
        // What the server sent is already in the socket. Read only that,
        // so a decline that sends nothing fails the test rather than hanging it.
        if let Some(guard) = queue.prepare_read() {
            match guard.read() {
                Ok(_) => {}
                Err(WaylandError::Io(error)) if error.kind() == ErrorKind::WouldBlock => {}
                Err(error) => panic!("BUG: test client read failed: {error}"),
            }
        }
        queue
            .dispatch_pending(&mut client)
            .expect("BUG: test client dispatch should succeed on what it has read");
        client
    }

    #[test]
    fn a_late_binder_is_told_the_seconds_left_of_the_countdown() {
        let client = bound_at(
            super::deck_settings_v1::EVT_WIFI_STATUS_SINCE,
            |settings| {
                settings.set_wifi_status(WifiStatus {
                    state: WifiState::Retrying,
                    ssid: "Home".to_owned(),
                    retry_in: Duration::from_secs(12),
                });
                let cached = settings
                    .last_wifi_status
                    .as_mut()
                    .expect("BUG: the status was just cached");
                cached.retry_due -= Duration::from_secs(5);
            },
            |_| {},
        );
        assert_eq!(client.retry_in, [7]);
    }

    #[test]
    fn a_v3_tray_is_sent_the_english_sentence() {
        let client = decline_as_seen_at(3);
        assert_eq!(client.sentences, ["An upgrade is in progress"]);
        assert!(client.reasons.is_empty(), "{:?}", client.reasons);
    }

    #[test]
    fn a_v4_tray_is_sent_the_reason() {
        let client = decline_as_seen_at(4);
        assert_eq!(
            client.reasons,
            [WEnum::Value(DeclineReason::UpgradeInProgress)]
        );
        assert!(client.sentences.is_empty(), "{:?}", client.sentences);
    }

    #[test]
    fn a_tray_that_knows_the_event_is_told_a_join_failed() {
        let client = bound_at(
            super::deck_settings_v1::EVT_WIFI_JOIN_FAILED_SINCE,
            |_| {},
            |settings| settings.wifi_join_failed("Office"),
        );
        assert_eq!(client.join_failures, ["Office"]);
    }

    const STORE_OPEN: StoreState = StoreState {
        available: true,
        open: true,
    };

    #[test]
    fn a_tray_binding_is_told_the_store_as_it_is() {
        let client = bound_at(
            super::deck_settings_v1::EVT_STORE_SINCE,
            |settings| settings.set_store(STORE_OPEN),
            |_| {},
        );
        assert_eq!(client.stores, [(1, 1)]);
    }

    #[test]
    fn a_tray_is_told_when_the_store_opens() {
        let client = bound_at(
            super::deck_settings_v1::EVT_STORE_SINCE,
            |_| {},
            |settings| settings.set_store(STORE_OPEN),
        );
        assert_eq!(client.stores, [(0, 0), (1, 1)]);
    }

    #[test]
    fn an_unchanged_store_is_not_told_again() {
        let client = bound_at(
            super::deck_settings_v1::EVT_STORE_SINCE,
            |settings| settings.set_store(STORE_OPEN),
            |settings| settings.set_store(STORE_OPEN),
        );
        assert_eq!(client.stores, [(1, 1)]);
    }

    #[test]
    fn an_older_tray_is_not_told_the_store() {
        let client = bound_at(
            super::deck_settings_v1::EVT_STORE_SINCE - 1,
            |_| {},
            |settings| settings.set_store(STORE_OPEN),
        );
        assert!(client.stores.is_empty(), "{:?}", client.stores);
    }

    #[test]
    fn an_older_tray_is_not_told_a_join_failed() {
        let client = bound_at(
            super::deck_settings_v1::EVT_WIFI_JOIN_FAILED_SINCE - 1,
            |_| {},
            |settings| settings.wifi_join_failed("Office"),
        );
        assert!(
            client.join_failures.is_empty(),
            "{:?}",
            client.join_failures
        );
    }
}
