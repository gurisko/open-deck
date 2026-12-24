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

use std::path::{Path, PathBuf};

use bmc_net::mock::MockNetworkManager;
use bmc_platform::BosPlatform;
use bmc_scheduler::JobScheduler;

use super::*;
use crate::compositor::testing::RecordingCompositor;
use crate::system_upgrade;
use crate::test_support::{
    StubFirmwareIndex, StubManager, StubPackageBackend, StubWidgetLifecycle,
};
use crate::wifi_autojoin::{JoinRound, Trigger};

/// A device at `state`'s step whose config holds settings no default would give.
struct Device {
    setup: InitialSetup<StubManager, StubFirmwareIndex>,
    config_path: PathBuf,
    _dir: tempfile::TempDir,
    _timezone: watch::Sender<Timezone>,
}

impl Device {
    async fn deck_at(state: BmcState) -> Self {
        Self::at(BosPlatform::Bmc1, state).await
    }

    async fn at(platform: BosPlatform, state: BmcState) -> Self {
        let (factory_default, setup_pending) = match state {
            BmcState::FactoryDefault => (true, true),
            BmcState::SetupPending => (false, true),
            BmcState::Operational => (false, false),
            BmcState::WifiReconfiguration | BmcState::Unsupported => {
                panic!("BUG: the mock provisioning starts at no {state} step")
            }
        };
        let manager = StubManager::with_network(MockNetworkManager::with_provisioning(
            factory_default,
            setup_pending,
        ));
        Self::with(manager, platform).await
    }

    async fn with(manager: StubManager, platform: BosPlatform) -> Self {
        let dir = tempfile::tempdir().expect("BUG: test tempdir creation must succeed");
        let config_path = dir.path().join("config.json");
        let (mut config, _accounts) = ConfigHandle::init(
            config_path.clone(),
            crate::config::ConfigDefaults::for_tests(platform.product()),
        )
        .await;
        config.set_time_system(TimeSystem::Hour12);
        config.set_temperature_unit(TemperatureUnit::Fahrenheit);
        config.set_unit_system(UnitSystem::Imperial);
        config
            .save()
            .await
            .expect("BUG: a config in a fresh tempdir saves");

        let manager = Arc::new(manager.on(platform));
        let (timezone, timezone_receiver) = watch::channel(Timezone::default());
        let upgrades = SystemUpgradeService::new(
            StubFirmwareIndex,
            &dir.path().join("upgrade.img"),
            Arc::clone(&manager),
            system_upgrade::StateService::new(),
            JobScheduler::init(timezone_receiver, None).await,
            tokio::time::Instant::now(),
            Arc::new(StubPackageBackend),
            Arc::new(StubWidgetLifecycle),
            dir.path().join("pending-install.json"),
        );
        let setup = InitialSetup::new(
            manager,
            Arc::new(AtomicBool::new(false)),
            Arc::new(RwLock::new(config)),
            upgrades,
        );
        Self {
            setup,
            config_path,
            _dir: dir,
            _timezone: timezone,
        }
    }

    async fn state(&self) -> BmcState {
        self.setup
            .manager
            .network_manager()
            .provisioning()
            .device_state()
            .await
    }

    async fn autoupgrade_enabled(&self) -> bool {
        self.setup.config_handle.read().await.autoupgrade().enabled
    }
}

/// The saved config apart from the automatic upgrades, the one setting finishing turns on.
fn saved_settings(path: &Path) -> serde_json::Value {
    let saved = std::fs::read(path).expect("BUG: the test saved the config first");
    let mut settings: serde_json::Value =
        serde_json::from_slice(&saved).expect("BUG: a saved config is JSON");
    settings
        .as_object_mut()
        .expect("BUG: a saved config is a JSON object")
        .remove("autoupgrade");
    settings
}

#[tokio::test]
async fn finishing_on_the_device_keeps_every_saved_setting() {
    let deck = Device::deck_at(BmcState::SetupPending).await;
    let before = saved_settings(&deck.config_path);

    deck.setup
        .finish_on_device()
        .await
        .expect("BUG: a Deck at the settings step finishes");

    assert_eq!(
        saved_settings(&deck.config_path),
        before,
        "the settings of the white-label build are the customer's defaults"
    );
}

#[tokio::test]
async fn finishing_on_the_device_turns_automatic_upgrades_on() {
    let deck = Device::deck_at(BmcState::SetupPending).await;

    deck.setup
        .finish_on_device()
        .await
        .expect("BUG: a Deck at the settings step finishes");

    assert!(
        deck.autoupgrade_enabled().await,
        "a Deck finished on itself is kept up to date as one finished in a browser"
    );
}

#[tokio::test]
async fn finishing_on_the_device_leaves_the_setup() {
    let deck = Device::deck_at(BmcState::SetupPending).await;
    let mut events = deck.setup.subscribe();

    deck.setup
        .finish_on_device()
        .await
        .expect("BUG: a Deck at the settings step finishes");

    assert_eq!(deck.state().await, BmcState::Operational);
    assert_eq!(
        *events.borrow_and_update(),
        Some(InitSetupState::DeviceSetupSuccess),
        "the setup screen shows the ready screen on this event"
    );
}

#[tokio::test]
async fn finishing_is_refused_once_the_setup_is_done() {
    let deck = Device::deck_at(BmcState::Operational).await;

    let refused = deck.setup.finish_on_device().await;

    assert!(
        matches!(
            refused,
            Err(FinishOnDeviceError::NotAtSettingsStep(
                BmcState::Operational
            ))
        ),
        "{refused:?}"
    );
    assert!(!deck.autoupgrade_enabled().await);
}

#[tokio::test]
async fn finishing_is_refused_before_the_wifi_is_joined() {
    let deck = Device::deck_at(BmcState::FactoryDefault).await;

    let refused = deck.setup.finish_on_device().await;

    assert!(
        matches!(
            refused,
            Err(FinishOnDeviceError::NotAtSettingsStep(
                BmcState::FactoryDefault
            ))
        ),
        "{refused:?}"
    );
    assert_eq!(deck.state().await, BmcState::FactoryDefault);
}

#[tokio::test]
async fn a_failed_save_leaves_the_deck_at_the_settings_step_to_try_again() {
    let deck = Device::deck_at(BmcState::SetupPending).await;
    // A full directory in the config's place refuses the file that would replace it.
    std::fs::remove_file(&deck.config_path).expect("BUG: the test saved the config first");
    std::fs::create_dir(&deck.config_path).expect("BUG: the test owns its tempdir");
    std::fs::write(deck.config_path.join("occupied"), "").expect("BUG: the test owns its tempdir");

    let failed = deck.setup.finish_on_device().await;

    assert!(
        matches!(
            failed,
            Err(FinishOnDeviceError::Setup(
                DeviceSetupError::SyncConfigData(_)
            ))
        ),
        "{failed:?}"
    );
    assert_eq!(deck.state().await, BmcState::SetupPending);
}

/// Serve one `finish_setup` from the overlay on `deck`.
async fn overlay_finishes(deck: &Device, compositor: &RecordingCompositor) {
    let (commands, received) = tokio::sync::mpsc::unbounded_channel();
    commands
        .send(DeviceInfoCommand::FinishSetup)
        .expect("BUG: the receiver is held below");
    drop(commands);
    serve_device_info(received, &deck.setup, compositor).await;
}

#[tokio::test]
async fn the_overlay_finishes_the_setup_and_hears_no_failure() {
    let deck = Device::deck_at(BmcState::SetupPending).await;
    let compositor = RecordingCompositor::default();

    overlay_finishes(&deck, &compositor).await;

    assert_eq!(deck.state().await, BmcState::Operational);
    assert_eq!(compositor.finish_setup_failed_broadcast_count(), 0);
}

#[tokio::test]
async fn a_refused_finish_is_answered_so_the_dialog_does_not_wait_forever() {
    let deck = Device::deck_at(BmcState::Operational).await;
    let compositor = RecordingCompositor::default();

    overlay_finishes(&deck, &compositor).await;

    assert_eq!(compositor.finish_setup_failed_broadcast_count(), 1);
}

/// What the mock station is on until a join moves it.
const MOCK_STATION: &str = "MockAP";

/// A set-up Deck on its network whose every join fails, as one with a wrong password does.
async fn deck_whose_joins_fail() -> Device {
    let manager = StubManager::with_network(
        MockNetworkManager::with_provisioning(false, false).with_failing_join(),
    );
    Device::with(manager, BosPlatform::Bmc1).await
}

fn home() -> WifiNetworkConfig {
    WifiNetworkConfig {
        ssid: "Home".to_owned(),
        password: Some("pass".to_owned()),
        encryption: bmc_net_types::wifi::EncryptionType::Wpa2,
    }
}

async fn open_on_screen_setup(device: &Device) {
    assert!(
        device.setup.start_on_screen_setup(true).await,
        "BUG: a connected Deck whose screen lists networks sets up on the screen"
    );
}

/// Joins `config` from the on-screen setup and waits for the outcome the screen is told.
async fn join_while_connected(device: &Device, config: WifiNetworkConfig) -> InitSetupState {
    let mut events = device.setup.subscribe();
    device
        .setup
        .connect_to_wifi(config, SetupJoin::WhileConnected, JoinSource::OnScreen)
        .expect("BUG: no other join holds the guard");
    let outcome = async {
        loop {
            events
                .changed()
                .await
                .expect("BUG: the setup holds the sender");
            let event = events.borrow_and_update().clone();
            if let Some(
                outcome @ (InitSetupState::WifiReconfigSuccess
                | InitSetupState::WifiConnectionFailed),
            ) = event
            {
                return outcome;
            }
        }
    };
    tokio::time::timeout(Duration::from_secs(5), outcome)
        .await
        .expect("BUG: a mock join ends at once")
}

#[tokio::test]
async fn reconfigure_on_a_connected_deck_stays_on_its_network() {
    let deck = Device::deck_at(BmcState::Operational).await;

    open_on_screen_setup(&deck).await;

    assert_eq!(
        deck.setup.on_screen_setup().staying_on(),
        Some(MOCK_STATION.to_owned())
    );
}

#[tokio::test]
async fn reconfigure_without_the_screen_list_takes_the_ap_path() {
    let deck = Device::deck_at(BmcState::Operational).await;

    assert!(!deck.setup.start_on_screen_setup(false).await);
}

#[tokio::test]
async fn a_second_reconfigure_keeps_the_on_screen_setup() {
    let deck = Device::deck_at(BmcState::Operational).await;
    open_on_screen_setup(&deck).await;
    let staying_on = deck.setup.on_screen_setup().subscribe();

    deck.setup.start_on_screen_setup(true).await;

    assert!(
        !staying_on
            .has_changed()
            .expect("BUG: the setup holds the sender"),
        "the setup already on the screen stays as it is"
    );
}

#[tokio::test]
async fn a_join_while_connected_ends_the_on_screen_setup() {
    let deck = Device::deck_at(BmcState::Operational).await;
    open_on_screen_setup(&deck).await;

    let outcome = join_while_connected(&deck, home()).await;

    assert_eq!(
        (outcome, deck.setup.on_screen_setup().is_open()),
        (InitSetupState::WifiReconfigSuccess, false)
    );
}

#[tokio::test]
async fn a_failed_join_keeps_the_on_screen_setup() {
    let deck = deck_whose_joins_fail().await;
    open_on_screen_setup(&deck).await;

    let outcome = join_while_connected(&deck, home()).await;

    assert_eq!(
        (outcome, deck.setup.on_screen_setup().is_open()),
        (InitSetupState::WifiConnectionFailed, true)
    );
}

#[tokio::test]
async fn a_failed_join_while_connected_raises_no_access_point() {
    let deck = deck_whose_joins_fail().await;
    open_on_screen_setup(&deck).await;

    join_while_connected(&deck, home()).await;

    assert_eq!(deck.state().await, BmcState::Operational);
}

#[tokio::test]
async fn start_access_point_leaves_for_the_ap_path() {
    let deck = Device::deck_at(BmcState::Operational).await;
    open_on_screen_setup(&deck).await;

    deck.setup.start_access_point().await;

    assert_eq!(
        (deck.state().await, deck.setup.on_screen_setup().is_open()),
        (BmcState::WifiReconfiguration, false)
    );
}

#[tokio::test]
async fn close_ends_the_on_screen_setup_without_touching_wifi() {
    let deck = Device::deck_at(BmcState::Operational).await;
    open_on_screen_setup(&deck).await;

    deck.setup.on_screen_setup().close();

    assert_eq!(
        (deck.state().await, deck.setup.on_screen_setup().is_open()),
        (BmcState::Operational, false)
    );
}

#[tokio::test]
async fn reconfigure_after_the_device_left_operational_takes_the_ap_path() {
    let deck = Device::deck_at(BmcState::Operational).await;
    open_on_screen_setup(&deck).await;
    deck.setup
        .manager
        .network_manager()
        .wifi()
        .expect("BUG: the mock Deck has Wi-Fi")
        .enter_wifi_reconfiguration()
        .await
        .expect("BUG: the mock enters the Wi-Fi setup");

    let on_screen = deck.setup.start_on_screen_setup(true).await;

    assert_eq!(
        (on_screen, deck.setup.on_screen_setup().is_open()),
        (false, false)
    );
}

#[tokio::test]
async fn start_access_point_outside_the_on_screen_setup_does_nothing() {
    let deck = Device::deck_at(BmcState::Operational).await;

    deck.setup.start_access_point().await;

    assert_eq!(deck.state().await, BmcState::Operational);
}

/// A set-up Deck on its network whose every join waits for `gate`, then fails.
async fn deck_whose_joins_wait_and_fail(gate: &Arc<tokio::sync::Notify>) -> Device {
    let manager = StubManager::with_network(
        MockNetworkManager::with_provisioning(false, false)
            .with_failing_join()
            .with_join_gate(gate.clone()),
    );
    Device::with(manager, BosPlatform::Bmc1).await
}

#[tokio::test]
async fn start_access_point_during_a_join_waits_for_it() {
    let gate = Arc::new(tokio::sync::Notify::new());
    let deck = deck_whose_joins_wait_and_fail(&gate).await;
    open_on_screen_setup(&deck).await;
    deck.setup
        .connect_to_wifi(home(), SetupJoin::WhileConnected, JoinSource::OnScreen)
        .expect("BUG: no other join holds the guard");
    let setup = deck.setup.clone();
    let starting = tokio::spawn(async move { setup.start_access_point().await });

    tokio::time::sleep(READINESS_POLL * 2).await;

    let state = deck.state().await;
    gate.notify_one();
    starting.await.expect("BUG: the start does not panic");
    assert_eq!(state, BmcState::Operational);
}

#[tokio::test]
async fn start_access_point_during_a_join_raises_it_once_the_join_failed() {
    let gate = Arc::new(tokio::sync::Notify::new());
    let deck = deck_whose_joins_wait_and_fail(&gate).await;
    open_on_screen_setup(&deck).await;
    deck.setup
        .connect_to_wifi(home(), SetupJoin::WhileConnected, JoinSource::OnScreen)
        .expect("BUG: no other join holds the guard");

    let (raised, ()) = tokio::join!(deck.setup.start_access_point(), async {
        tokio::task::yield_now().await;
        gate.notify_one();
    });

    assert_eq!(
        (raised, deck.state().await),
        (true, BmcState::WifiReconfiguration)
    );
}

#[tokio::test]
async fn start_access_point_after_a_join_that_ended_the_setup_raises_nothing() {
    let gate = Arc::new(tokio::sync::Notify::new());
    let deck = deck_whose_joins_wait(&gate).await;
    open_on_screen_setup(&deck).await;
    deck.setup
        .connect_to_wifi(home(), SetupJoin::WhileConnected, JoinSource::OnScreen)
        .expect("BUG: no other join holds the guard");

    tokio::join!(deck.setup.start_access_point(), async {
        tokio::task::yield_now().await;
        gate.notify_one();
    });

    assert_eq!(deck.state().await, BmcState::Operational);
}

/// A set-up Deck on no network.
async fn offline_deck() -> Device {
    let manager = StubManager::with_network(
        MockNetworkManager::with_provisioning(false, false).without_station_address(),
    );
    Device::with(manager, BosPlatform::Bmc1).await
}

/// A Deck at its first boot whose every join fails.
async fn first_boot_whose_joins_fail() -> Device {
    let manager = StubManager::with_network(
        MockNetworkManager::with_provisioning(true, true).with_failing_join(),
    );
    Device::with(manager, BosPlatform::Bmc1).await
}

impl Device {
    async fn setup_ap_up(&self) -> bool {
        self.setup
            .manager
            .network_manager()
            .wifi()
            .expect("BUG: the mock Deck has Wi-Fi")
            .setup_ap_up()
            .await
    }

    fn on_screen(&self) -> Option<OnScreen> {
        self.setup.on_screen_setup().subscribe().borrow().clone()
    }
}

#[tokio::test]
async fn reconfigure_on_an_offline_deck_opens_the_list() {
    let deck = offline_deck().await;

    deck.setup.reconfigure_wifi(true).await;

    assert_eq!(
        (deck.state().await, deck.on_screen()),
        (BmcState::Operational, Some(OnScreen::Offline))
    );
}

#[tokio::test]
async fn reconfigure_on_an_offline_deck_without_the_list_raises_the_access_point() {
    let deck = offline_deck().await;

    deck.setup.reconfigure_wifi(false).await;

    assert_eq!(deck.state().await, BmcState::WifiReconfiguration);
}

#[tokio::test]
async fn the_offline_fallback_opens_the_list() {
    let deck = offline_deck().await;

    deck.setup
        .open_wifi_setup(true)
        .await
        .expect("BUG: the mock opens the setup");

    assert_eq!(
        (deck.setup_ap_up().await, deck.on_screen()),
        (false, Some(OnScreen::Offline))
    );
}

#[tokio::test]
async fn start_access_point_from_the_offline_list_raises_the_access_point() {
    let deck = offline_deck().await;
    deck.setup.reconfigure_wifi(true).await;

    deck.setup.start_access_point().await;

    assert_eq!(
        (deck.state().await, deck.setup.on_screen_setup().is_open()),
        (BmcState::WifiReconfiguration, false)
    );
}

#[tokio::test]
async fn a_failed_join_from_the_offline_list_stays_on_the_list() {
    let manager = StubManager::with_network(
        MockNetworkManager::with_provisioning(false, false)
            .without_station_address()
            .with_failing_join(),
    );
    let deck = Device::with(manager, BosPlatform::Bmc1).await;
    deck.setup.reconfigure_wifi(true).await;

    let outcome = join_while_connected(&deck, home()).await;

    assert_eq!(
        (outcome, deck.setup_ap_up().await, deck.on_screen()),
        (
            InitSetupState::WifiConnectionFailed,
            false,
            Some(OnScreen::Offline)
        )
    );
}

#[tokio::test]
async fn a_quiet_join_closes_the_offline_list() {
    let deck = offline_deck().await;
    deck.setup.reconfigure_wifi(true).await;

    deck.setup
        .join_quietly(home())
        .await
        .expect("BUG: no other join holds the guard")
        .expect("BUG: the mock join succeeds");

    assert!(!deck.setup.on_screen_setup().is_open());
}

#[tokio::test]
async fn a_first_boot_opens_the_list_without_the_access_point() {
    let deck = Device::deck_at(BmcState::FactoryDefault).await;

    assert!(deck.setup.open_first_setup().await);

    assert_eq!(
        (deck.setup_ap_up().await, deck.on_screen()),
        (false, Some(OnScreen::Offline))
    );
}

#[tokio::test]
async fn start_access_point_from_the_first_setup_raises_the_access_point() {
    let deck = Device::deck_at(BmcState::FactoryDefault).await;
    deck.setup.open_first_setup().await;

    deck.setup.start_access_point().await;

    assert_eq!(
        (
            deck.setup_ap_up().await,
            deck.setup.on_screen_setup().is_open()
        ),
        (true, false)
    );
}

#[tokio::test]
async fn a_failed_first_join_from_the_list_raises_no_access_point() {
    let deck = first_boot_whose_joins_fail().await;
    deck.setup.open_first_setup().await;
    let mut events = deck.setup.subscribe();

    deck.setup
        .connect_to_wifi(home(), SetupJoin::First, JoinSource::OnScreen)
        .expect("BUG: no other join holds the guard");
    tokio::time::timeout(
        Duration::from_secs(5),
        events.wait_for(|event| *event == Some(InitSetupState::WifiConnectionFailed)),
    )
    .await
    .expect("BUG: a mock join ends at once")
    .expect("BUG: the setup holds the sender");
    // The guard clears right after the outcome, once the failure is handled.
    tokio::time::timeout(Duration::from_secs(5), async {
        while deck.setup.in_progress() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("BUG: the join lets go of its guard");

    assert_eq!(
        (deck.setup_ap_up().await, deck.on_screen()),
        (false, Some(OnScreen::Offline))
    );
}

/// How long the tests give a setup without a screen before the access point.
const TEST_GRACE: Duration = Duration::from_millis(50);
const TEST_POLL: Duration = Duration::from_millis(10);

#[tokio::test]
async fn a_first_setup_no_screen_lists_falls_back_to_the_access_point() {
    let deck = Device::deck_at(BmcState::FactoryDefault).await;
    deck.setup.open_first_setup().await;

    let keeper = tokio::spawn(keep_setup_reachable(
        deck.setup.clone(),
        || false,
        TEST_GRACE,
        TEST_POLL,
    ));
    let raised = tokio::time::timeout(Duration::from_secs(5), async {
        while !deck.setup_ap_up().await {
            tokio::time::sleep(TEST_POLL).await;
        }
    })
    .await;
    keeper.abort();

    assert!(raised.is_ok(), "the access point comes up past the grace");
}

#[tokio::test]
async fn a_first_setup_the_screen_lists_keeps_the_access_point_down() {
    let deck = Device::deck_at(BmcState::FactoryDefault).await;
    deck.setup.open_first_setup().await;

    let keeper = tokio::spawn(keep_setup_reachable(
        deck.setup.clone(),
        || true,
        TEST_GRACE,
        TEST_POLL,
    ));
    tokio::time::sleep(TEST_GRACE * 4).await;
    keeper.abort();

    assert!(!deck.setup_ap_up().await);
}

/// Runs [`keep_setup_reachable`] on `deck`, no screen listing networks, until `done` holds.
async fn keep_unlisted_until(deck: &Device, done: impl AsyncFn(&Device) -> bool) {
    let keeper = tokio::spawn(keep_setup_reachable(
        deck.setup.clone(),
        || false,
        TEST_GRACE,
        TEST_POLL,
    ));
    let finished = tokio::time::timeout(Duration::from_secs(5), async {
        while !done(deck).await {
            tokio::time::sleep(TEST_POLL).await;
        }
    })
    .await;
    keeper.abort();
    finished.expect("BUG: the keeper acts once the grace is over");
}

#[tokio::test]
async fn an_unlisted_setup_on_a_set_up_deck_closes_without_the_access_point() {
    let deck = offline_deck().await;
    deck.setup.reconfigure_wifi(true).await;

    keep_unlisted_until(&deck, async |deck| !deck.setup.on_screen_setup().is_open()).await;

    assert_eq!(
        (deck.setup_ap_up().await, deck.state().await),
        (false, BmcState::Operational)
    );
}

#[tokio::test(start_paused = true)]
async fn auto_join_offline_for_long_with_no_screen_listing_raises_no_access_point() {
    let tried = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let manager = StubManager::with_network(
        MockNetworkManager::with_provisioning(false, false)
            .without_station_address()
            .with_saved_station("Office")
            .with_failing_join()
            .counting_reconfigurations(Arc::clone(&tried)),
    );
    let deck = Device::with(manager, BosPlatform::Bmc1).await;
    crate::wifi_autojoin::spawn(Arc::clone(&deck.setup.manager), deck.setup.clone(), || {
        false
    });

    for _ in 0..Duration::from_mins(15).as_secs() {
        tokio::time::sleep(Duration::from_secs(1)).await;
    }

    assert_eq!(
        (tried.load(Ordering::Relaxed), deck.state().await),
        (0, BmcState::Operational),
        "no setup access point past the list's wait"
    );
    assert!(
        deck.setup.wifi_activity().retry().is_some(),
        "auto-join keeps planning its next attempt"
    );
}

#[tokio::test]
async fn an_unlisted_first_setup_whose_access_point_failed_waits_a_grace_to_try_again() {
    let tried = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let manager = StubManager::with_network(
        MockNetworkManager::with_provisioning(true, false)
            .with_failing_reconfiguration()
            .counting_reconfigurations(Arc::clone(&tried)),
    );
    let deck = Device::with(manager, BosPlatform::Bmc1).await;
    deck.setup.open_first_setup().await;
    let grace = Duration::from_millis(500);
    let keeper = tokio::spawn(keep_setup_reachable(
        deck.setup.clone(),
        || false,
        grace,
        TEST_POLL,
    ));
    tokio::time::timeout(Duration::from_secs(5), async {
        while tried.load(Ordering::Relaxed) == 0 {
            tokio::time::sleep(TEST_POLL).await;
        }
    })
    .await
    .expect("BUG: the keeper tries once the grace is over");

    tokio::time::sleep(grace / 4).await;

    let tries = tried.load(Ordering::Relaxed);
    keeper.abort();
    assert_eq!(tries, 1, "not again at the next poll");
}

/// A connected Deck whose on-screen setup still reads as opened offline,
/// as one does between the station getting its address back and anyone noticing.
async fn connected_deck_with_a_stale_offline_list() -> Device {
    let deck = Device::deck_at(BmcState::Operational).await;
    deck.setup.on_screen.open(OnScreen::Offline);
    deck
}

#[tokio::test]
async fn an_unlisted_setup_back_on_a_network_closes_without_the_access_point() {
    let deck = connected_deck_with_a_stale_offline_list().await;

    keep_unlisted_until(&deck, async |deck| !deck.setup.on_screen_setup().is_open()).await;

    assert!(!deck.setup_ap_up().await);
}

#[tokio::test]
async fn back_online_the_offline_list_closes() {
    let deck = connected_deck_with_a_stale_offline_list().await;

    deck.setup.station_online().await;

    assert!(!deck.setup.on_screen_setup().is_open());
}

#[tokio::test]
async fn a_join_asked_for_while_back_online_is_checked_is_refused() {
    let gate = Arc::new(tokio::sync::Notify::new());
    let manager = StubManager::with_network(
        MockNetworkManager::with_provisioning(false, false).with_status_gate(gate.clone()),
    );
    let deck = Device::with(manager, BosPlatform::Bmc1).await;
    deck.setup.on_screen.open(OnScreen::Offline);
    let setup = deck.setup.clone();
    let checking = tokio::spawn(async move { setup.station_online().await });
    tokio::time::sleep(Duration::from_millis(50)).await;

    let joined = deck.setup.wifi_joins().join(home(), JoinSource::Web);

    gate.notify_one();
    checking.await.expect("BUG: the check does not panic");
    assert!(
        joined.is_err(),
        "the check would close the list under the join"
    );
}

#[tokio::test]
async fn back_online_a_list_whose_station_lost_its_address_stays_on_its_network() {
    let deck = Device::deck_at(BmcState::Operational).await;
    open_on_screen_setup(&deck).await;
    deck.setup.station_lost_its_address();

    deck.setup.station_online().await;

    assert_eq!(
        deck.setup.on_screen_setup().staying_on().as_deref(),
        Some(MOCK_STATION)
    );
}

#[tokio::test]
async fn still_offline_the_offline_list_stays() {
    let deck = offline_deck().await;
    deck.setup.reconfigure_wifi(true).await;

    deck.setup.station_online().await;

    assert_eq!(deck.on_screen(), Some(OnScreen::Offline));
}

#[tokio::test]
async fn reconfigure_during_a_join_leaves_the_network_be() {
    let gate = Arc::new(tokio::sync::Notify::new());
    let manager = StubManager::with_network(
        MockNetworkManager::with_provisioning(false, false).with_join_gate(gate.clone()),
    );
    let deck = Device::with(manager, BosPlatform::Bmc1).await;
    let join = deck
        .setup
        .wifi_joins()
        .join(home(), JoinSource::Web)
        .expect("BUG: no other join holds the guard");

    deck.setup.reconfigure_wifi(false).await;

    let state = deck.state().await;
    gate.notify_one();
    join.await
        .expect("BUG: the join does not panic")
        .expect("BUG: the mock join succeeds");
    assert_eq!(state, BmcState::Operational);
}

/// Joins `config` as the web does, and waits for its outcome.
async fn join_from_the_web(device: &Device, config: WifiNetworkConfig) -> anyhow::Result<()> {
    device
        .setup
        .wifi_joins()
        .join(config, JoinSource::Web)
        .expect("BUG: no other join holds the guard")
        .await
        .expect("BUG: the join does not panic")
}

#[tokio::test]
async fn a_web_join_closes_the_on_screen_setup() {
    let deck = Device::deck_at(BmcState::Operational).await;
    open_on_screen_setup(&deck).await;

    join_from_the_web(&deck, home())
        .await
        .expect("BUG: the mock join succeeds");

    assert!(!deck.setup.on_screen_setup().is_open());
}

#[tokio::test]
async fn a_failed_web_join_keeps_the_on_screen_setup() {
    let deck = deck_whose_joins_fail().await;
    open_on_screen_setup(&deck).await;

    join_from_the_web(&deck, home())
        .await
        .expect_err("BUG: every mock join fails");

    assert!(deck.setup.on_screen_setup().is_open());
}

#[tokio::test]
async fn a_quiet_join_closes_the_on_screen_setup() {
    let deck = Device::deck_at(BmcState::Operational).await;
    open_on_screen_setup(&deck).await;
    deck.setup.manager.mock_network().lose_station_address();

    deck.setup
        .join_quietly(home())
        .await
        .expect("BUG: no other join holds the guard")
        .expect("BUG: the mock join succeeds");

    assert!(!deck.setup.on_screen_setup().is_open());
}

#[tokio::test]
async fn forgetting_the_current_network_closes_the_on_screen_setup() {
    let deck = Device::deck_at(BmcState::Operational).await;
    open_on_screen_setup(&deck).await;

    deck.setup
        .wifi_joins()
        .forget(MOCK_STATION.to_owned())
        .await
        .expect("BUG: the forget does not panic")
        .expect("BUG: the mock forgets");

    assert!(!deck.setup.on_screen_setup().is_open());
}

#[tokio::test]
async fn forgetting_another_network_keeps_the_on_screen_setup() {
    let deck = Device::deck_at(BmcState::Operational).await;
    open_on_screen_setup(&deck).await;

    deck.setup
        .wifi_joins()
        .forget("Office".to_owned())
        .await
        .expect("BUG: the forget does not panic")
        .expect("BUG: the mock forgets");

    assert!(deck.setup.on_screen_setup().is_open());
}

/// A set-up Deck on its network whose every join waits for `gate`.
async fn deck_whose_joins_wait(gate: &Arc<tokio::sync::Notify>) -> Device {
    let manager = StubManager::with_network(
        MockNetworkManager::with_provisioning(false, false)
            .with_saved_station("Office")
            .with_join_gate(gate.clone()),
    );
    Device::with(manager, BosPlatform::Bmc1).await
}

/// Waits until a join, or anything else, holds the join guard.
async fn until_guarded(device: &Device) {
    tokio::time::timeout(Duration::from_secs(5), async {
        while !device.setup.in_progress() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("BUG: the guard is taken at once");
}

fn connecting_to(ssid: &str) -> InitSetupState {
    InitSetupState::SwitchingUplink {
        uplink: Uplink::Wifi {
            ssid: ssid.to_owned(),
        },
    }
}

#[tokio::test]
async fn a_web_join_shows_itself_on_the_screen() {
    let gate = Arc::new(tokio::sync::Notify::new());
    let deck = deck_whose_joins_wait(&gate).await;
    let mut feed = deck.setup.subscribe();
    let running = deck
        .setup
        .wifi_joins()
        .join(home(), JoinSource::Web)
        .expect("BUG: no other join holds the guard");
    let shown = tokio::time::timeout(
        Duration::from_secs(5),
        feed.wait_for(|state| *state == Some(connecting_to("Home"))),
    )
    .await
    .is_ok();
    gate.notify_one();
    running.await.expect("BUG: the join does not panic").ok();
    assert!(shown, "the screen shows the web join under way");
}

#[tokio::test]
async fn a_web_join_shows_its_outcome_on_the_screen() {
    let deck = Device::deck_at(BmcState::Operational).await;
    let feed = deck.setup.subscribe();

    join_from_the_web(&deck, home())
        .await
        .expect("BUG: the mock join succeeds");

    assert_eq!(*feed.borrow(), Some(InitSetupState::WifiConnectionSuccess));
}

#[tokio::test]
async fn a_tray_join_shows_nothing_on_the_screen() {
    let deck = Device::deck_at(BmcState::Operational).await;
    let feed = deck.setup.subscribe();

    deck.setup
        .wifi_joins()
        .join(home(), JoinSource::Tray)
        .expect("BUG: no other join holds the guard")
        .await
        .expect("BUG: the join does not panic")
        .expect("BUG: the mock join succeeds");

    assert_eq!(*feed.borrow(), None);
}

#[tokio::test]
async fn an_autojoin_join_tells_the_screen_nothing() {
    let deck = Device::deck_at(BmcState::Operational).await;
    let feed = deck.setup.subscribe();

    deck.setup.join_quietly(home()).await;

    assert_eq!(*feed.borrow(), None);
}

#[tokio::test]
async fn forgetting_during_a_join_waits_for_it() {
    let gate = Arc::new(tokio::sync::Notify::new());
    let deck = deck_whose_joins_wait(&gate).await;
    let joins = deck.setup.wifi_joins();
    let running = joins
        .join(home(), JoinSource::Web)
        .expect("BUG: no other join holds the guard");
    let forgetting = joins.forget("Office".to_owned());
    tokio::time::sleep(Duration::from_millis(600)).await;
    let waited = !forgetting.is_finished();
    gate.notify_one();
    running.await.expect("BUG: the join does not panic").ok();
    forgetting.await.ok();
    assert!(waited, "a forget reloads the Wi-Fi under the join");
}

#[tokio::test]
async fn forgetting_during_a_join_forgets_once_it_ends() {
    let gate = Arc::new(tokio::sync::Notify::new());
    let deck = deck_whose_joins_wait(&gate).await;
    let joins = deck.setup.wifi_joins();
    let running = joins
        .join(home(), JoinSource::Web)
        .expect("BUG: no other join holds the guard");
    let forgetting = joins.forget("Office".to_owned());
    gate.notify_one();
    running.await.expect("BUG: the join does not panic").ok();

    forgetting
        .await
        .expect("BUG: the forget does not panic")
        .expect("BUG: the mock forgets");

    let wifi = deck
        .setup
        .manager
        .network_manager()
        .wifi()
        .expect("BUG: the mock Deck has Wi-Fi");
    assert!(
        wifi.saved_network_config("Office")
            .await
            .expect("BUG: the mock reads")
            .is_none()
    );
}

#[tokio::test]
async fn a_setup_access_point_that_fails_keeps_the_on_screen_setup() {
    let manager = StubManager::with_network(
        MockNetworkManager::with_provisioning(false, false).with_failing_reconfiguration(),
    );
    let deck = Device::with(manager, BosPlatform::Bmc1).await;
    open_on_screen_setup(&deck).await;

    deck.setup.start_access_point().await;

    assert!(deck.setup.on_screen_setup().is_open());
}

#[tokio::test]
async fn reconfigure_holds_the_join_guard_until_the_access_point_is_up() {
    let gate = Arc::new(tokio::sync::Notify::new());
    let manager = StubManager::with_network(
        MockNetworkManager::with_provisioning(false, false).with_reconfiguration_gate(gate.clone()),
    );
    let deck = Device::with(manager, BosPlatform::Bmc1).await;
    let setup = deck.setup.clone();
    let reconfiguring = tokio::spawn(async move { setup.reconfigure_wifi(false).await });
    until_guarded(&deck).await;

    let joined = deck.setup.wifi_joins().join(home(), JoinSource::Web);

    gate.notify_one();
    reconfiguring
        .await
        .expect("BUG: the reconfiguration does not panic");
    assert!(joined.is_err(), "a join over a rising setup AP is refused");
}

#[tokio::test]
async fn an_autojoin_join_to_the_network_stayed_on_keeps_the_on_screen_setup() {
    let deck = Device::deck_at(BmcState::Operational).await;
    open_on_screen_setup(&deck).await;
    deck.setup.manager.mock_network().lose_station_address();
    let stayed_on = WifiNetworkConfig {
        ssid: MOCK_STATION.to_owned(),
        ..home()
    };

    deck.setup
        .join_quietly(stayed_on)
        .await
        .expect("BUG: no other join holds the guard")
        .expect("BUG: the mock join succeeds");

    assert!(deck.setup.on_screen_setup().is_open());
}

#[tokio::test]
async fn a_station_without_an_address_keeps_the_on_screen_setup() {
    let deck = Device::deck_at(BmcState::Operational).await;
    open_on_screen_setup(&deck).await;

    deck.setup.station_lost_its_address();

    assert!(deck.setup.on_screen_setup().is_open());
}

#[tokio::test]
async fn a_station_without_an_address_stays_on_no_network() {
    let deck = Device::deck_at(BmcState::Operational).await;
    open_on_screen_setup(&deck).await;

    deck.setup.station_lost_its_address();

    assert_eq!(deck.setup.on_screen_setup().staying_on(), None);
}

#[tokio::test]
async fn a_join_after_the_station_lost_its_address_stays_on_the_joined_network() {
    let deck = Device::deck_at(BmcState::Operational).await;
    open_on_screen_setup(&deck).await;
    deck.setup.manager.mock_network().lose_station_address();
    deck.setup.station_lost_its_address();

    deck.setup
        .join_quietly(home())
        .await
        .expect("BUG: no other join holds the guard")
        .expect("BUG: the mock join succeeds");

    assert_eq!(
        deck.setup.on_screen_setup().staying_on().as_deref(),
        Some("Home")
    );
}

#[tokio::test]
async fn a_station_without_an_address_during_a_join_keeps_the_on_screen_setup() {
    let gate = Arc::new(tokio::sync::Notify::new());
    let deck = deck_whose_joins_wait(&gate).await;
    open_on_screen_setup(&deck).await;
    deck.setup
        .connect_to_wifi(home(), SetupJoin::WhileConnected, JoinSource::OnScreen)
        .expect("BUG: no other join holds the guard");

    deck.setup.station_lost_its_address();

    let staying_on = deck.setup.on_screen_setup().staying_on();
    gate.notify_one();
    assert_eq!(
        staying_on.as_deref(),
        Some(MOCK_STATION),
        "the join takes the station off its network on purpose"
    );
}

#[tokio::test]
async fn a_join_names_its_network_while_it_runs() {
    let gate = Arc::new(tokio::sync::Notify::new());
    let deck = deck_whose_joins_wait(&gate).await;
    deck.setup
        .connect_to_wifi(home(), SetupJoin::WhileConnected, JoinSource::OnScreen)
        .expect("BUG: no other join holds the guard");

    let joining = deck.setup.join_lock().joining();

    gate.notify_one();
    assert_eq!(joining.as_deref(), Some("Home"));
}

#[test]
fn a_join_that_ended_names_no_network() {
    let lock = JoinLock::new(Arc::default());
    let guard = lock.join("Home", JoinSource::Web);

    drop(guard);

    assert_eq!(lock.joining(), None);
}

#[test]
fn the_join_after_another_names_its_own_network() {
    let lock = JoinLock::new(Arc::default());
    drop(lock.join("Home", JoinSource::Web));

    let _next = lock.join("Office", JoinSource::Tray);

    assert_eq!(lock.joining().as_deref(), Some("Office"));
}

#[tokio::test]
async fn a_join_tells_whoever_watches_that_it_started() {
    let lock = JoinLock::new(Arc::default());

    let _guard = lock.join("Home", JoinSource::Web);

    tokio::time::timeout(Duration::from_secs(1), lock.changed())
        .await
        .expect("the start of a join should be told");
}

/// A set-up Deck with `Office` saved, its setup hotspot up.
async fn deck_in_its_hotspot(gate: &Arc<tokio::sync::Notify>) -> Device {
    let deck = deck_whose_joins_wait(gate).await;
    deck.setup
        .manager
        .network_manager()
        .wifi()
        .expect("BUG: the mock Deck has Wi-Fi")
        .enter_wifi_reconfiguration()
        .await
        .expect("BUG: the mock enters the Wi-Fi setup");
    deck
}

#[tokio::test]
async fn stopping_the_hotspot_leaves_it_for_the_saved_networks() {
    let gate = Arc::new(tokio::sync::Notify::new());
    let deck = deck_in_its_hotspot(&gate).await;

    deck.setup
        .stop_hotspot(true)
        .expect("BUG: no join holds the guard")
        .await
        .expect("BUG: the stop does not panic");

    assert_eq!(deck.state().await, BmcState::Operational);
}

#[tokio::test]
async fn stopping_the_hotspot_asks_auto_join_to_try_at_once() {
    let gate = Arc::new(tokio::sync::Notify::new());
    let deck = deck_in_its_hotspot(&gate).await;

    deck.setup
        .stop_hotspot(true)
        .expect("BUG: no join holds the guard")
        .await
        .expect("BUG: the stop does not panic");

    tokio::time::timeout(
        Duration::from_secs(1),
        deck.setup.wifi_activity().retry_now_requested(),
    )
    .await
    .expect("auto-join should have been asked to try now");
}

#[tokio::test]
async fn stopping_the_hotspot_during_a_join_keeps_it() {
    let gate = Arc::new(tokio::sync::Notify::new());
    let deck = deck_in_its_hotspot(&gate).await;
    deck.setup
        .connect_to_wifi(home(), SetupJoin::Reconfiguration, JoinSource::Autojoin)
        .expect("BUG: no other join holds the guard");

    if let Some(stopping) = deck.setup.stop_hotspot(true) {
        stopping.await.expect("BUG: the stop does not panic");
    }

    let state = deck.state().await;
    gate.notify_one();
    assert_eq!(state, BmcState::WifiReconfiguration);
}

/// A set-up Deck with `Office` saved, out of its range, its setup hotspot up.
async fn offline_deck_in_its_hotspot() -> Device {
    let manager = StubManager::with_network(
        MockNetworkManager::with_provisioning(false, false)
            .with_saved_station("Office")
            .without_station_address(),
    );
    let deck = Device::with(manager, BosPlatform::Bmc1).await;
    deck.setup
        .manager
        .network_manager()
        .wifi()
        .expect("BUG: the mock Deck has Wi-Fi")
        .enter_wifi_reconfiguration()
        .await
        .expect("BUG: the mock enters the Wi-Fi setup");
    deck
}

async fn stop_the_hotspot(deck: &Device, list_offered: bool) {
    deck.setup
        .stop_hotspot(list_offered)
        .expect("BUG: no join holds the guard")
        .await
        .expect("BUG: the stop does not panic");
}

#[tokio::test]
async fn stopping_the_hotspot_offline_goes_back_to_the_list() {
    let deck = offline_deck_in_its_hotspot().await;

    stop_the_hotspot(&deck, true).await;

    assert_eq!(deck.on_screen(), Some(OnScreen::Offline));
}

#[tokio::test]
async fn stopping_the_hotspot_offline_with_no_screen_listing_opens_no_list() {
    let deck = offline_deck_in_its_hotspot().await;

    stop_the_hotspot(&deck, false).await;

    assert_eq!(deck.on_screen(), None);
}

#[tokio::test]
async fn stopping_the_hotspot_back_on_a_network_opens_no_list() {
    let gate = Arc::new(tokio::sync::Notify::new());
    let deck = deck_in_its_hotspot(&gate).await;

    stop_the_hotspot(&deck, true).await;

    assert_eq!(deck.on_screen(), None);
}

async fn close_the_hotspot_setup(deck: &Device) {
    deck.setup
        .close_hotspot_setup()
        .expect("BUG: no join holds the guard")
        .await
        .expect("BUG: the close does not panic");
}

#[tokio::test]
async fn closing_the_setup_with_the_hotspot_up_leaves_the_hotspot() {
    let deck = offline_deck_in_its_hotspot().await;

    close_the_hotspot_setup(&deck).await;

    assert_eq!(deck.state().await, BmcState::Operational);
}

#[tokio::test]
async fn closing_the_setup_with_the_hotspot_up_offline_opens_no_list() {
    let deck = offline_deck_in_its_hotspot().await;

    close_the_hotspot_setup(&deck).await;

    assert_eq!(deck.on_screen(), None);
}

#[tokio::test]
async fn closing_the_setup_with_the_hotspot_up_asks_auto_join_to_try_at_once() {
    let deck = offline_deck_in_its_hotspot().await;

    close_the_hotspot_setup(&deck).await;

    tokio::time::timeout(
        Duration::from_secs(1),
        deck.setup.wifi_activity().retry_now_requested(),
    )
    .await
    .expect("auto-join should have been asked to try now");
}

#[tokio::test]
async fn closing_the_setup_with_the_hotspot_up_during_a_join_keeps_the_hotspot() {
    let gate = Arc::new(tokio::sync::Notify::new());
    let deck = deck_in_its_hotspot(&gate).await;
    deck.setup
        .connect_to_wifi(home(), SetupJoin::Reconfiguration, JoinSource::Autojoin)
        .expect("BUG: no other join holds the guard");

    if let Some(closing) = deck.setup.close_hotspot_setup() {
        closing.await.expect("BUG: the close does not panic");
    }

    let state = deck.state().await;
    gate.notify_one();
    assert_eq!(state, BmcState::WifiReconfiguration);
}

#[tokio::test]
async fn a_quiet_join_after_the_hotspot_stopped_closes_the_list() {
    let deck = offline_deck_in_its_hotspot().await;
    stop_the_hotspot(&deck, true).await;

    deck.setup
        .join_quietly(home())
        .await
        .expect("BUG: no other join holds the guard")
        .expect("BUG: the mock join succeeds");

    assert_eq!(deck.on_screen(), None);
}

#[tokio::test]
async fn an_auto_join_leaves_the_network_a_join_brought_back_while_it_scanned() {
    let manager = StubManager::with_network(
        MockNetworkManager::with_provisioning(false, false)
            .with_saved_station("Home")
            .without_station_address(),
    );
    let deck = Device::with(manager, BosPlatform::Bmc1).await;
    deck.setup
        .join_quietly(home())
        .await
        .expect("BUG: no other join holds the guard")
        .expect("BUG: the mock join succeeds");
    let cafe = WifiNetworkConfig {
        ssid: "Cafe".to_owned(),
        ..home()
    };

    let switched = deck.setup.join_quietly(cafe).await;

    assert!(
        switched.is_none(),
        "the station is online on Home, so auto-join must not leave it"
    );
}

#[tokio::test]
async fn an_auto_join_round_that_finds_no_network_names_none_it_attempts() {
    let manager = StubManager::with_network(
        MockNetworkManager::with_provisioning(false, false)
            .with_saved_station("Far Away")
            .without_station_address(),
    );
    let deck = Device::with(manager, BosPlatform::Bmc1).await;
    let activity = deck.setup.wifi_activity();
    let wifi = deck
        .setup
        .manager
        .network_manager()
        .wifi()
        .expect("BUG: the mock Deck has Wi-Fi");

    crate::wifi_autojoin::join_best(wifi, &deck.setup, &activity, &mut None, Trigger::Due).await;

    assert_eq!(activity.attempting(), None);
}

#[tokio::test]
async fn an_auto_join_round_whose_scan_fails_says_so() {
    let manager = StubManager::with_network(
        MockNetworkManager::with_provisioning(false, false)
            .with_saved_station("Home")
            .without_station_address()
            .with_failing_scans(1),
    );
    let deck = Device::with(manager, BosPlatform::Bmc1).await;
    let wifi = deck
        .setup
        .manager
        .network_manager()
        .wifi()
        .expect("BUG: the mock Deck has Wi-Fi");

    let round = crate::wifi_autojoin::join_best(
        wifi,
        &deck.setup,
        &deck.setup.wifi_activity(),
        &mut None,
        Trigger::Due,
    )
    .await;

    assert_eq!(round, JoinRound::ScanFailed);
}

/// A set-up, offline Deck with `Home` saved and in range, whose next `failing` scans fail.
async fn deck_whose_radio_comes_back_after(failing: usize) -> Device {
    let manager = StubManager::with_network(
        MockNetworkManager::with_provisioning(false, false)
            .with_saved_station("Home")
            .without_station_address()
            .with_failing_scans(failing),
    );
    Device::with(manager, BosPlatform::Bmc1).await
}

async fn asked_round(deck: &Device) -> JoinRound {
    let wifi = deck
        .setup
        .manager
        .network_manager()
        .wifi()
        .expect("BUG: the mock Deck has Wi-Fi");
    crate::wifi_autojoin::join_best(
        wifi,
        &deck.setup,
        &deck.setup.wifi_activity(),
        &mut None,
        Trigger::Asked,
    )
    .await
}

#[tokio::test(start_paused = true)]
async fn a_round_asked_for_joins_once_the_radio_can_scan() {
    let deck = deck_whose_radio_comes_back_after(3).await;

    let round = asked_round(&deck).await;

    assert_eq!(round, JoinRound::Joined);
}

#[tokio::test(start_paused = true)]
async fn a_round_asked_for_gives_up_on_a_radio_that_never_scans() {
    let deck = deck_whose_radio_comes_back_after(usize::MAX).await;

    let round = asked_round(&deck).await;

    assert_eq!(round, JoinRound::ScanFailed);
}

#[tokio::test(start_paused = true)]
async fn a_round_asked_for_shows_it_is_looking_while_the_radio_comes_back() {
    let deck = deck_whose_radio_comes_back_after(3).await;
    let round = asked_round(&deck);
    tokio::pin!(round);

    tokio::select! {
        _ = &mut round => panic!("the round should still wait for the radio"),
        () = tokio::time::sleep(Duration::from_secs(1)) => {}
    }

    assert!(deck.setup.wifi_activity().looking());
}

#[test]
fn a_join_from_the_tray_replaces_the_join_under_way() {
    let lock = JoinLock::new(Arc::default());
    let running = lock
        .join("Home", JoinSource::Web)
        .expect("BUG: nothing holds the guard");

    let replacing = lock.join_for("Office", JoinSource::Tray);

    assert!(replacing.is_some(), "the tray's join waits its turn");
    assert_eq!(running.cancel().stopped(), Some(JoinStop::Switch));
}

#[test]
fn a_join_replacing_another_names_its_own_network_at_once() {
    let lock = JoinLock::new(Arc::default());
    let _running = lock.join("Home", JoinSource::Web);

    let _replacing = lock.join_for("Office", JoinSource::OnScreen);

    assert_eq!(lock.joining().as_deref(), Some("Office"));
}

#[test]
fn a_join_from_the_web_waits_for_none_under_way() {
    let lock = JoinLock::new(Arc::default());
    let running = lock
        .join("Home", JoinSource::Tray)
        .expect("BUG: nothing holds the guard");

    let refused = lock.join_for("Office", JoinSource::Web);

    assert!(refused.is_none());
    assert_eq!(running.cancel().stopped(), None);
}

#[test]
fn auto_join_never_replaces_a_join() {
    let lock = JoinLock::new(Arc::default());
    let _running = lock.join("Home", JoinSource::Tray);

    assert!(lock.join_for("Office", JoinSource::Autojoin).is_none());
}

#[tokio::test]
async fn a_replacing_join_starts_only_once_the_one_it_replaces_lets_go() {
    let lock = JoinLock::new(Arc::default());
    let running = lock
        .join("Home", JoinSource::Web)
        .expect("BUG: nothing holds the guard");
    let replacing = lock
        .join_for("Office", JoinSource::Tray)
        .expect("BUG: a tray join replaces a running one");
    let guard = replacing.guard();
    tokio::pin!(guard);

    let early = tokio::time::timeout(Duration::from_millis(50), &mut guard).await;
    drop(running);
    let handed = guard.await;

    assert!(early.is_err(), "no guard before the replaced join let go");
    let handed = handed.expect("the guard passes to the replacing join");
    assert_eq!(
        handed.cancel().stopped(),
        None,
        "a fresh join, not cancelled"
    );
}

#[tokio::test]
async fn the_guard_stays_taken_through_a_handover() {
    let lock = JoinLock::new(Arc::default());
    let running = lock.join("Home", JoinSource::Web);
    let replacing = lock
        .join_for("Office", JoinSource::Tray)
        .expect("BUG: a tray join replaces a running one");

    drop(running);

    assert!(
        lock.join("Workshop", JoinSource::Autojoin).is_none(),
        "auto-join cannot slip in between"
    );
    drop(replacing);
}

#[tokio::test]
async fn only_the_latest_of_two_replacing_joins_runs() {
    let lock = JoinLock::new(Arc::default());
    let running = lock.join("Home", JoinSource::Web);
    let first = lock
        .join_for("Office", JoinSource::Tray)
        .expect("BUG: a tray join replaces a running one");
    let second = lock
        .join_for("Workshop", JoinSource::Tray)
        .expect("BUG: a tray join replaces a running one");
    drop(running);

    let first = first.guard().await;
    let _second = second.guard().await;

    assert!(first.is_none(), "replaced before it began");
    assert_eq!(lock.joining().as_deref(), Some("Workshop"));
}

#[test]
fn a_stop_cancels_the_join_and_names_no_network() {
    let lock = JoinLock::new(Arc::default());
    let running = lock
        .join("Home", JoinSource::Tray)
        .expect("BUG: nothing holds the guard");

    let stopped = lock.stop();

    assert_eq!(stopped.as_deref(), Some("Home"));
    assert_eq!(running.cancel().stopped(), Some(JoinStop::Stop));
    assert_eq!(lock.joining(), None);
}

#[tokio::test]
async fn a_stop_also_withdraws_the_join_waiting_to_replace() {
    let lock = JoinLock::new(Arc::default());
    let running = lock.join("Home", JoinSource::Web);
    let replacing = lock
        .join_for("Office", JoinSource::Tray)
        .expect("BUG: a tray join replaces a running one");

    let stopped = lock.stop();
    drop(running);

    assert_eq!(stopped.as_deref(), Some("Office"));
    assert!(replacing.guard().await.is_none());
    assert!(
        !lock.busy(),
        "the guard is free once the stopped join let go"
    );
}

#[test]
fn a_stop_with_no_join_under_way_does_nothing() {
    let lock = JoinLock::new(Arc::default());

    assert_eq!(lock.stop(), None);
    assert_eq!(lock.take_stopped(), None);
}

#[test]
fn the_network_stopped_is_told_once() {
    let lock = JoinLock::new(Arc::default());
    let _running = lock.join("Home", JoinSource::Tray);
    lock.stop();

    let told = [lock.take_stopped(), lock.take_stopped()];

    assert_eq!(told, [Some("Home".to_owned()), None]);
}

fn office() -> WifiNetworkConfig {
    WifiNetworkConfig {
        ssid: "Office".to_owned(),
        ..home()
    }
}

#[tokio::test]
async fn a_tray_join_during_another_joins_the_network_tapped_last() {
    let gate = Arc::new(tokio::sync::Notify::new());
    let deck = deck_whose_joins_wait(&gate).await;
    let joins = deck.setup.wifi_joins();
    let first = joins
        .join(home(), JoinSource::Tray)
        .expect("BUG: no other join holds the guard");
    until_guarded(&deck).await;

    let second = joins
        .join(office(), JoinSource::Tray)
        .expect("BUG: a tray join replaces a running one");
    let replaced = first.await.expect("BUG: the join does not panic");
    gate.notify_one();
    let joined = second.await.expect("BUG: the join does not panic");

    let replaced = replaced.expect_err("the first join was replaced");
    assert_eq!(JoinCancelled::of(&replaced), Some(JoinStop::Switch));
    assert!(joined.is_ok(), "{joined:?}");
    let on = deck
        .setup
        .manager
        .network_manager()
        .wifi()
        .expect("BUG: the mock Deck has Wi-Fi")
        .ssid()
        .await
        .expect("BUG: the mock names its network");
    assert_eq!(on, "Office");
}

#[tokio::test]
async fn a_stopped_tray_join_ends_stopped_and_remembers_nothing() {
    let gate = Arc::new(tokio::sync::Notify::new());
    let deck = deck_whose_joins_wait(&gate).await;
    let joins = deck.setup.wifi_joins();
    let running = joins
        .join(home(), JoinSource::Tray)
        .expect("BUG: no other join holds the guard");
    until_guarded(&deck).await;

    joins.stop();
    let ended = running.await.expect("BUG: the join does not panic");

    let ended = ended.expect_err("a stopped join is no success");
    assert_eq!(JoinCancelled::of(&ended), Some(JoinStop::Stop));
    let saved = deck
        .setup
        .manager
        .network_manager()
        .wifi()
        .expect("BUG: the mock Deck has Wi-Fi")
        .saved_network_config("Home")
        .await
        .expect("BUG: the mock reads its saved networks");
    assert!(saved.is_none(), "a stopped join keeps no password");
}

/// Waits until the screen's feed shows `step`.
async fn screen_shows(feed: &mut watch::Receiver<Option<InitSetupState>>, step: InitSetupState) {
    tokio::time::timeout(
        Duration::from_secs(5),
        feed.wait_for(|shown| shown.as_ref() == Some(&step)),
    )
    .await
    .expect("BUG: the step comes at once")
    .expect("BUG: the feed outlives the test");
}

#[tokio::test]
async fn a_stopped_on_screen_join_shows_no_failure() {
    let gate = Arc::new(tokio::sync::Notify::new());
    let deck = deck_whose_joins_wait(&gate).await;
    open_on_screen_setup(&deck).await;
    let mut feed = deck.setup.subscribe();
    deck.setup
        .connect_to_wifi(home(), SetupJoin::WhileConnected, JoinSource::OnScreen)
        .expect("BUG: no other join holds the guard");
    screen_shows(&mut feed, connecting_to("Home")).await;

    deck.setup.wifi_joins().stop();

    screen_shows(&mut feed, InitSetupState::JoinStopped).await;
    assert!(deck.setup.on_screen_setup().is_open(), "the list stays up");
}

#[tokio::test]
async fn an_on_screen_join_during_another_shows_only_the_new_one() {
    let gate = Arc::new(tokio::sync::Notify::new());
    let deck = deck_whose_joins_wait(&gate).await;
    open_on_screen_setup(&deck).await;
    let mut feed = deck.setup.subscribe();
    deck.setup
        .connect_to_wifi(home(), SetupJoin::WhileConnected, JoinSource::OnScreen)
        .expect("BUG: no other join holds the guard");
    screen_shows(&mut feed, connecting_to("Home")).await;
    feed.mark_unchanged();

    deck.setup
        .connect_to_wifi(office(), SetupJoin::WhileConnected, JoinSource::OnScreen)
        .expect("BUG: an on-screen join replaces a running one");
    feed.changed()
        .await
        .expect("BUG: the feed outlives the test");

    assert_eq!(*feed.borrow(), Some(connecting_to("Office")));
    gate.notify_one();
}

#[tokio::test]
async fn a_first_setup_join_stopped_on_the_screen_stays_on_the_list() {
    let gate = Arc::new(tokio::sync::Notify::new());
    let manager = StubManager::with_network(
        MockNetworkManager::with_provisioning(true, true).with_join_gate(gate.clone()),
    );
    let deck = Device::with(manager, BosPlatform::Bmc1).await;
    deck.setup.on_screen.open(OnScreen::Offline);
    let mut feed = deck.setup.subscribe();
    deck.setup
        .connect_to_wifi(home(), SetupJoin::First, JoinSource::OnScreen)
        .expect("BUG: no other join holds the guard");
    screen_shows(&mut feed, connecting_to("Home")).await;

    deck.setup.wifi_joins().stop();

    screen_shows(&mut feed, InitSetupState::JoinStopped).await;
    assert_eq!(deck.state().await, BmcState::FactoryDefault);
}

#[tokio::test]
async fn auto_join_gives_way_to_a_tray_join() {
    let gate = Arc::new(tokio::sync::Notify::new());
    let deck = deck_whose_joins_wait(&gate).await;
    deck.setup.manager.mock_network().lose_station_address();
    let setup = deck.setup.clone();
    let quiet = tokio::spawn(async move { setup.join_quietly(home()).await });
    until_guarded(&deck).await;

    let tray = deck
        .setup
        .wifi_joins()
        .join(office(), JoinSource::Tray)
        .expect("BUG: a tray join replaces auto-join's");
    let quiet = quiet.await.expect("BUG: the join does not panic");
    gate.notify_one();
    let tray = tray.await.expect("BUG: the join does not panic");

    let quiet = quiet
        .expect("BUG: auto-join held the guard")
        .expect_err("auto-join's join was replaced");
    assert_eq!(JoinCancelled::of(&quiet), Some(JoinStop::Switch));
    assert!(tray.is_ok(), "{tray:?}");
}

fn stop_a_tray_join_to(lock: &JoinLock, ssid: &str) {
    let running = lock.join(ssid, JoinSource::Tray);
    lock.stop();
    drop(running);
}

#[tokio::test]
async fn an_auto_join_round_passes_over_the_network_just_stopped() {
    let manager = StubManager::with_network(
        MockNetworkManager::with_provisioning(false, false)
            .with_saved_station("Home")
            .without_station_address(),
    );
    let deck = Device::with(manager, BosPlatform::Bmc1).await;
    stop_a_tray_join_to(&deck.setup.join_lock(), "Home");

    let round = asked_round(&deck).await;

    assert_eq!(round, JoinRound::NothingJoined);
}

#[tokio::test]
async fn the_round_after_passes_over_it_no_more() {
    let manager = StubManager::with_network(
        MockNetworkManager::with_provisioning(false, false)
            .with_saved_station("Home")
            .without_station_address(),
    );
    let deck = Device::with(manager, BosPlatform::Bmc1).await;
    stop_a_tray_join_to(&deck.setup.join_lock(), "Home");
    asked_round(&deck).await;

    let round = asked_round(&deck).await;

    assert_eq!(round, JoinRound::Joined);
}
