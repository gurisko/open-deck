// Copyright (C) 2026  Braiins Forge s.r.o.

use bmc_net::NetworkManager;
use bmc_net::mock::MockNetworkManager;
use bmc_net_types::network::{BmcState, IfaceData, WifiData};
use bmc_net_types::wifi::{
    EncryptionType, WifiConfiguration, WifiLinkState, WifiMode, WifiStatus as RadioStatus,
};
use tokio::time::{Duration, Instant};

use super::{
    Inputs, RetryPlan, WifiActivity, connected_network, leave_hotspot, read_inputs, status,
};
use crate::compositor::{WifiState, WifiStatus};
use crate::initial_setup::JoinLock;

fn offline(state: BmcState) -> Inputs {
    Inputs {
        state,
        setup_ap: None,
        joining: None,
        looking: false,
        connected: None,
        retry: None,
    }
}

fn wifi_status(state: WifiState, ssid: &str, retry_in: Duration) -> WifiStatus {
    WifiStatus {
        state,
        ssid: ssid.to_owned(),
        retry_in,
    }
}

#[test]
fn a_station_with_an_address_is_connected() {
    let inputs = Inputs {
        connected: Some("Home".to_owned()),
        ..offline(BmcState::Operational)
    };

    let status = status(&inputs, Instant::now());

    assert_eq!(
        status,
        wifi_status(WifiState::Connected, "Home", Duration::ZERO)
    );
}

#[test]
fn a_station_with_an_address_is_connected_before_the_setup_finishes() {
    let inputs = Inputs {
        connected: Some("Home".to_owned()),
        ..offline(BmcState::SetupPending)
    };

    let status = status(&inputs, Instant::now());

    assert_eq!(status.state, WifiState::Connected);
}

/// A station configured for `configured`, the radio on `link`, with an address or not.
fn station(configured: &str, link: Option<&str>, address: bool) -> WifiData {
    WifiData {
        iface: IfaceData {
            ip: address.then(|| std::net::IpAddr::from([192, 168, 1, 42])),
            mac: None,
        },
        status: RadioStatus {
            enabled: true,
            configuration: Some(WifiConfiguration {
                mode: WifiMode::Station,
                ssid: configured.to_owned(),
                encryption_type: EncryptionType::Wpa2,
            }),
            sta_link_state: link.map(|ssid| WifiLinkState {
                ssid: ssid.to_owned(),
                signal_level: -50,
            }),
        },
    }
}

#[test]
fn the_connected_network_is_the_one_the_radio_is_on() {
    let data = station("Office", Some("Home"), true);

    assert_eq!(connected_network(data).as_deref(), Some("Home"));
}

#[test]
fn without_a_link_reading_the_configured_network_stands() {
    let data = station("Office", None, true);

    assert_eq!(connected_network(data).as_deref(), Some("Office"));
}

#[test]
fn a_station_without_an_address_is_on_no_network() {
    let data = station("Office", Some("Office"), false);

    assert_eq!(connected_network(data), None);
}

#[test]
fn a_join_in_progress_is_joining_that_network() {
    let inputs = Inputs {
        joining: Some("Office".to_owned()),
        connected: Some("Home".to_owned()),
        ..offline(BmcState::Operational)
    };

    let status = status(&inputs, Instant::now());

    assert_eq!(
        status,
        wifi_status(WifiState::Joining, "Office", Duration::ZERO)
    );
}

#[test]
fn the_setup_hotspot_names_itself() {
    let inputs = Inputs {
        setup_ap: Some("Deck-1234".to_owned()),
        ..offline(BmcState::WifiReconfiguration)
    };

    let status = status(&inputs, Instant::now());

    assert_eq!(
        status,
        wifi_status(WifiState::Hotspot, "Deck-1234", Duration::ZERO)
    );
}

#[test]
fn reconfiguration_with_the_hotspot_down_is_offline() {
    let status = status(&offline(BmcState::WifiReconfiguration), Instant::now());

    assert_eq!(status, wifi_status(WifiState::Offline, "", Duration::ZERO));
}

#[test]
fn a_pending_attempt_is_retrying_with_whole_seconds_rounded_up() {
    let now = Instant::now();
    let inputs = Inputs {
        retry: Some(RetryPlan {
            ssid: "Home".to_owned(),
            due: now + Duration::from_millis(12_300),
        }),
        ..offline(BmcState::Operational)
    };

    let status = status(&inputs, now);

    assert_eq!(
        status,
        wifi_status(WifiState::Retrying, "Home", Duration::from_secs(13))
    );
}

#[test]
fn an_attempt_past_due_counts_zero() {
    let now = Instant::now();
    let inputs = Inputs {
        retry: Some(RetryPlan {
            ssid: "Home".to_owned(),
            due: now,
        }),
        ..offline(BmcState::Operational)
    };

    let status = status(&inputs, now + Duration::from_secs(5));

    assert_eq!(status.retry_in, Duration::ZERO);
}

#[test]
fn a_round_asked_for_looking_for_its_networks_is_looking() {
    let inputs = Inputs {
        looking: true,
        retry: Some(RetryPlan {
            ssid: "Home".to_owned(),
            due: Instant::now(),
        }),
        ..offline(BmcState::Operational)
    };

    let status = status(&inputs, Instant::now());

    assert_eq!(status, wifi_status(WifiState::Looking, "", Duration::ZERO));
}

#[test]
fn a_round_asked_for_joining_a_network_it_found_is_joining() {
    let inputs = Inputs {
        looking: true,
        joining: Some("Home".to_owned()),
        ..offline(BmcState::Operational)
    };

    let status = status(&inputs, Instant::now());

    assert_eq!(status.state, WifiState::Joining);
}

#[test]
fn offline_with_no_attempt_planned_is_offline() {
    let status = status(&offline(BmcState::Operational), Instant::now());

    assert_eq!(status, wifi_status(WifiState::Offline, "", Duration::ZERO));
}

async fn in_hotspot(network: MockNetworkManager) -> MockNetworkManager {
    network
        .wifi()
        .expect("BUG: the mock has Wi-Fi")
        .enter_wifi_reconfiguration()
        .await
        .expect("BUG: the mock enters reconfiguration");
    network
}

#[tokio::test]
async fn leaving_the_hotspot_with_a_saved_network_leaves_it() {
    let network = in_hotspot(MockNetworkManager::default().with_saved_station("Home")).await;

    leave_hotspot(network.wifi().expect("BUG: the mock has Wi-Fi")).await;

    assert_eq!(
        network.provisioning().device_state().await,
        BmcState::Operational
    );
}

#[tokio::test]
async fn leaving_the_hotspot_without_a_saved_network_keeps_it() {
    let network = in_hotspot(MockNetworkManager::default()).await;

    leave_hotspot(network.wifi().expect("BUG: the mock has Wi-Fi")).await;

    assert_eq!(
        network.provisioning().device_state().await,
        BmcState::WifiReconfiguration
    );
}

#[tokio::test]
async fn a_retry_asked_for_before_anyone_waits_is_kept() {
    let activity = WifiActivity::default();

    activity.request_retry_now();

    tokio::time::timeout(Duration::from_secs(1), activity.retry_now_requested())
        .await
        .expect("the request should wake the next wait");
}

/// The state the tray is shown on `network`, with `activity` from auto-join and no join held.
async fn reported(network: &MockNetworkManager, activity: &WifiActivity) -> WifiStatus {
    let wifi = network.wifi().expect("BUG: the mock has Wi-Fi");
    let joins = JoinLock::new(std::sync::Arc::default());
    let inputs = read_inputs(network, wifi, activity, &joins).await;
    status(&inputs, Instant::now())
}

#[tokio::test]
async fn a_round_looking_for_its_network_reads_as_joining_it() {
    let network = MockNetworkManager::default().without_station_address();
    let activity = WifiActivity::default();
    activity.set_retry(Some(RetryPlan {
        ssid: "Home".to_owned(),
        due: Instant::now(),
    }));

    activity.set_attempting(Some("Home".to_owned()));

    assert_eq!(
        reported(&network, &activity).await,
        wifi_status(WifiState::Joining, "Home", Duration::ZERO)
    );
}

#[tokio::test]
async fn a_first_setup_on_the_list_without_its_hotspot_is_not_the_hotspot() {
    let network = MockNetworkManager::with_provisioning(true, true).without_station_address();
    network.provisioning().publish_setup_ap_active(false);

    let reported = reported(&network, &WifiActivity::default()).await;

    assert_eq!(reported.state, WifiState::Offline);
}

#[tokio::test]
async fn a_first_setup_with_its_hotspot_up_is_the_hotspot() {
    let network = MockNetworkManager::with_provisioning(true, true).without_station_address();
    network.provisioning().publish_setup_ap_active(true);

    let reported = reported(&network, &WifiActivity::default()).await;

    assert_eq!(reported.state, WifiState::Hotspot);
}

#[tokio::test]
async fn a_stopped_join_reads_as_joining_nothing_while_its_round_still_runs() {
    let network = MockNetworkManager::default().without_station_address();
    let wifi = network.wifi().expect("BUG: the mock has Wi-Fi");
    let activity = WifiActivity::default();
    activity.set_attempting(Some("Home".to_owned()));
    let joins = JoinLock::new(std::sync::Arc::default());
    let _held = joins.join_for("Home", crate::initial_setup::JoinSource::Autojoin);

    joins.stop();

    let inputs = read_inputs(&network, wifi, &activity, &joins).await;
    assert_ne!(status(&inputs, Instant::now()).state, WifiState::Joining);
}
