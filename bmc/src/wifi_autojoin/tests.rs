// Copyright (C) 2026  Braiins Forge s.r.o.

use bmc_net_types::network::BmcState;
use bmc_net_types::wifi::{EncryptionType, WifiConfiguration, WifiMode, WifiScanItem, WifiStatus};
use tokio::time::{Duration, Instant};

use super::{
    AddressLoss, HOTSPOT_RETRY, LIST_AFTER, OFFLINE_GRACE, Policy, RETRY_BACKOFF, SCAN_RETRY, Step,
    Uplink, candidates, retry_target,
};

fn secs(n: u64) -> Duration {
    Duration::from_secs(n)
}

/// Steps `policy` through an operational board offline from `start` for `offline`.
fn offline_for(policy: &mut Policy, start: Instant, offline: Duration) -> Step {
    policy.step(BmcState::Operational, Uplink::Offline, start);
    policy.step(BmcState::Operational, Uplink::Offline, start + offline)
}

fn saved(ssid: &str, enabled: bool) -> WifiStatus {
    WifiStatus {
        enabled,
        configuration: Some(WifiConfiguration {
            mode: WifiMode::Station,
            ssid: ssid.to_owned(),
            encryption_type: EncryptionType::Wpa2,
        }),
        sta_link_state: None,
    }
}

fn visible(ssid: &str, signal_level: i32) -> WifiScanItem {
    WifiScanItem::new(ssid.to_owned(), signal_level, EncryptionType::Wpa2)
}

#[test]
fn an_online_board_waits() {
    let mut policy = Policy::default();

    let step = policy.step(BmcState::Operational, Uplink::Online, Instant::now());

    assert_eq!(step, Step::Wait);
}

#[test]
fn a_short_drop_is_waited_out() {
    let mut policy = Policy::default();

    let step = offline_for(
        &mut policy,
        Instant::now(),
        OFFLINE_GRACE.saturating_sub(secs(1)),
    );

    assert_eq!(step, Step::Wait);
}

#[test]
fn a_board_offline_past_the_grace_looks_for_a_network() {
    let mut policy = Policy::default();

    let step = offline_for(&mut policy, Instant::now(), OFFLINE_GRACE);

    assert_eq!(step, Step::Join);
}

#[test]
fn a_round_that_joined_nothing_puts_off_the_next() {
    let mut policy = Policy::default();
    let start = Instant::now();
    offline_for(&mut policy, start, OFFLINE_GRACE);
    policy.join_failed(start + OFFLINE_GRACE);

    let soon = policy.step(
        BmcState::Operational,
        Uplink::Offline,
        start + OFFLINE_GRACE + secs(10),
    );
    let later = policy.step(
        BmcState::Operational,
        Uplink::Offline,
        start + OFFLINE_GRACE + secs(30),
    );

    assert_eq!((soon, later), (Step::Wait, Step::Join));
}

#[test]
fn a_round_whose_scan_failed_is_tried_again_soon() {
    let mut policy = Policy::default();
    let start = Instant::now();
    offline_for(&mut policy, start, OFFLINE_GRACE);

    policy.scan_failed(start + OFFLINE_GRACE);

    assert_eq!(
        policy.next_attempt(),
        Some(start + OFFLINE_GRACE + SCAN_RETRY)
    );
}

#[test]
fn a_round_whose_scan_failed_leaves_the_backoff_where_it_was() {
    let mut policy = Policy::default();
    let start = Instant::now();
    offline_for(&mut policy, start, OFFLINE_GRACE);
    policy.join_failed(start + OFFLINE_GRACE);
    let scanned = start + OFFLINE_GRACE + RETRY_BACKOFF[0];
    policy.scan_failed(scanned);
    let failed = scanned + SCAN_RETRY;

    policy.join_failed(failed);

    assert_eq!(policy.next_join, Some(failed + RETRY_BACKOFF[1]));
}

#[test]
fn scans_that_keep_failing_still_open_the_setup() {
    let mut policy = Policy::default();
    let start = Instant::now();
    let mut now = start + OFFLINE_GRACE;
    let mut step = offline_for(&mut policy, start, OFFLINE_GRACE);
    while step == Step::Join {
        policy.scan_failed(now);
        now += SCAN_RETRY;
        step = policy.step(BmcState::Operational, Uplink::Offline, now);
    }

    assert_eq!((step, now), (Step::OpenList, start + LIST_AFTER));
}

#[test]
fn a_board_offline_for_minutes_opens_the_list() {
    let mut policy = Policy::default();

    let step = offline_for(&mut policy, Instant::now(), LIST_AFTER);

    assert_eq!(step, Step::OpenList);
}

#[test]
fn a_list_no_screen_showed_keeps_the_board_joining() {
    let mut policy = Policy::default();
    let start = Instant::now();
    offline_for(&mut policy, start, LIST_AFTER);
    policy.setup_closed(start + LIST_AFTER);

    let step = policy.step(
        BmcState::Operational,
        Uplink::Offline,
        start + LIST_AFTER + OFFLINE_GRACE,
    );

    assert_eq!(step, Step::Join);
}

#[test]
fn the_board_joins_on_once_the_setup_is_open() {
    let mut policy = Policy::default();
    let start = Instant::now();
    offline_for(&mut policy, start, LIST_AFTER);

    let step = policy.step(
        BmcState::Operational,
        Uplink::Offline,
        start + LIST_AFTER + secs(10),
    );

    assert_eq!(step, Step::Join, "the list keeps the board operational");
}

#[test]
fn a_list_the_owner_closed_opens_again_after_another_wait() {
    let mut policy = Policy::default();
    let start = Instant::now();
    offline_for(&mut policy, start, LIST_AFTER);
    let closed = start + LIST_AFTER + secs(10);
    policy.setup_closed(closed);

    let step = policy.step(BmcState::Operational, Uplink::Offline, closed + LIST_AFTER);

    assert_eq!(step, Step::OpenList);
}

#[test]
fn a_list_the_owner_closed_stays_closed_for_a_while() {
    let mut policy = Policy::default();
    let start = Instant::now();
    offline_for(&mut policy, start, LIST_AFTER);
    let closed = start + LIST_AFTER + secs(10);
    policy.setup_closed(closed);

    let step = policy.step(
        BmcState::Operational,
        Uplink::Offline,
        closed + LIST_AFTER - secs(1),
    );

    assert_ne!(step, Step::OpenList);
}

#[test]
fn coming_back_online_starts_the_wait_over() {
    let mut policy = Policy::default();
    let start = Instant::now();
    offline_for(&mut policy, start, LIST_AFTER.saturating_sub(secs(10)));
    policy.step(
        BmcState::Operational,
        Uplink::Online,
        start + LIST_AFTER.saturating_sub(secs(5)),
    );

    let step = policy.step(BmcState::Operational, Uplink::Offline, start + LIST_AFTER);

    assert_eq!(step, Step::Wait, "a new drop gets its own grace");
}

#[test]
fn a_hotspot_someone_opened_leaves_them_ten_minutes() {
    let mut policy = Policy::default();
    let opened = Instant::now();
    policy.step(BmcState::WifiReconfiguration, Uplink::Offline, opened);

    let early = policy.step(
        BmcState::WifiReconfiguration,
        Uplink::Offline,
        opened + secs(590),
    );
    let due = policy.step(
        BmcState::WifiReconfiguration,
        Uplink::Offline,
        opened + secs(600),
    );

    assert_eq!((early, due), (Step::Wait, Step::Rejoin));
}

#[test]
fn a_hotspot_the_owner_raised_at_once_from_the_list_auto_join_opened_waits_for_them() {
    let mut policy = Policy::default();
    let start = Instant::now();
    offline_for(&mut policy, start, LIST_AFTER);
    let opened = start + LIST_AFTER + secs(5);
    policy.step(BmcState::WifiReconfiguration, Uplink::Offline, opened);

    let step = policy.step(
        BmcState::WifiReconfiguration,
        Uplink::Offline,
        opened + HOTSPOT_RETRY,
    );

    assert_eq!(step, Step::Wait);
}

/// Steps `policy` from the offline list auto-join opened to a hotspot raised from it,
/// and returns when that hotspot came up.
fn hotspot_from_the_offline_list(policy: &mut Policy, start: Instant) -> Instant {
    offline_for(policy, start, LIST_AFTER);
    policy.step(
        BmcState::Operational,
        Uplink::Offline,
        start + LIST_AFTER + secs(10),
    );
    start + LIST_AFTER + secs(20)
}

#[test]
fn a_hotspot_the_owner_raised_from_the_offline_list_waits_for_them() {
    let mut policy = Policy::default();
    let opened = hotspot_from_the_offline_list(&mut policy, Instant::now());
    policy.step(BmcState::WifiReconfiguration, Uplink::Offline, opened);

    let step = policy.step(
        BmcState::WifiReconfiguration,
        Uplink::Offline,
        opened + HOTSPOT_RETRY,
    );

    assert_eq!(step, Step::Wait);
}

#[test]
fn the_first_setup_is_left_alone() {
    let mut policy = Policy::default();
    let start = Instant::now();
    policy.step(BmcState::FactoryDefault, Uplink::Offline, start);

    let step = policy.step(
        BmcState::FactoryDefault,
        Uplink::Offline,
        start + secs(3600),
    );

    assert_eq!(step, Step::Wait);
}

#[test]
fn the_last_network_joined_comes_first_when_in_range() {
    let saved = [saved("Office", false), saved("Home", true)];
    let in_range = [visible("Office", -40), visible("Home", -70)];

    assert_eq!(candidates(&saved, &in_range), ["Home", "Office"]);
}

#[test]
fn the_others_go_by_signal() {
    let saved = [saved("Weak", false), saved("Strong", false)];
    let in_range = [visible("Weak", -80), visible("Strong", -50)];

    assert_eq!(candidates(&saved, &in_range), ["Strong", "Weak"]);
}

#[test]
fn a_network_out_of_range_is_left_out() {
    let saved = [saved("Home", true), saved("Office", false)];
    let in_range = [visible("Office", -60), visible("Neighbour", -30)];

    assert_eq!(candidates(&saved, &in_range), ["Office"]);
}

#[test]
fn a_name_on_two_bands_counts_once_at_its_best_signal() {
    let saved = [saved("Home", false), saved("Office", false)];
    let in_range = [
        visible("Home", -85),
        visible("Office", -60),
        visible("Home", -45),
    ];

    assert_eq!(candidates(&saved, &in_range), ["Home", "Office"]);
}

#[test]
fn a_network_saved_twice_counts_once() {
    let saved = [
        saved("Home", true),
        saved("Office", false),
        saved("Home", false),
    ];
    let in_range = [visible("Home", -70), visible("Office", -50)];

    assert_eq!(candidates(&saved, &in_range), ["Home", "Office"]);
}

#[test]
fn a_retry_asked_for_joins_during_the_grace() {
    let mut policy = Policy::default();
    let start = Instant::now();
    policy.step(BmcState::Operational, Uplink::Offline, start);
    policy.retry_now();

    let step = policy.step(BmcState::Operational, Uplink::Offline, start + secs(1));

    assert_eq!(step, Step::Join);
}

#[test]
fn a_retry_asked_for_joins_once() {
    let mut policy = Policy::default();
    let start = Instant::now();
    policy.step(BmcState::Operational, Uplink::Offline, start);
    policy.retry_now();
    policy.step(BmcState::Operational, Uplink::Offline, start + secs(1));

    let step = policy.step(BmcState::Operational, Uplink::Offline, start + secs(2));

    assert_eq!(step, Step::Wait);
}

#[test]
fn the_first_attempt_is_due_when_the_grace_ends() {
    let mut policy = Policy::default();
    let start = Instant::now();
    policy.step(BmcState::Operational, Uplink::Offline, start);

    assert_eq!(policy.next_attempt(), Some(start + OFFLINE_GRACE));
}

#[test]
fn a_failed_round_puts_the_next_attempt_off() {
    let mut policy = Policy::default();
    let start = Instant::now();
    offline_for(&mut policy, start, OFFLINE_GRACE);
    policy.join_failed(start + OFFLINE_GRACE);

    assert_eq!(
        policy.next_attempt(),
        Some(start + OFFLINE_GRACE + RETRY_BACKOFF[0])
    );
}

#[test]
fn an_online_board_has_no_attempt_due() {
    let mut policy = Policy::default();
    policy.step(BmcState::Operational, Uplink::Online, Instant::now());

    assert_eq!(policy.next_attempt(), None);
}

#[test]
fn the_retry_targets_the_network_last_joined() {
    let saved = [saved("Office", false), saved("Home", true)];

    assert_eq!(
        retry_target(&saved, Some("Office")).as_deref(),
        Some("Home")
    );
}

#[test]
fn without_a_last_joined_the_retry_targets_the_last_tried() {
    let saved = [saved("Office", false), saved("Home", false)];

    assert_eq!(
        retry_target(&saved, Some("Office")).as_deref(),
        Some("Office")
    );
}

#[test]
fn a_last_tried_network_since_forgotten_is_no_target() {
    let saved = [saved("Home", false)];

    assert_eq!(retry_target(&saved, Some("Office")), None);
}

#[test]
fn an_attempt_past_the_lists_wait_is_still_planned() {
    let mut policy = Policy::default();
    let start = Instant::now();
    offline_for(&mut policy, start, OFFLINE_GRACE);
    let mut now = start + OFFLINE_GRACE;
    while now < start + LIST_AFTER {
        policy.join_failed(now);
        now = policy
            .next_join
            .expect("BUG: a failed round plans the next");
    }

    assert_eq!(policy.next_attempt(), Some(now));
}

#[test]
fn an_attempt_after_the_list_opened_is_planned() {
    let mut policy = Policy::default();
    let start = Instant::now();
    offline_for(&mut policy, start, LIST_AFTER);
    let failed = start + LIST_AFTER + secs(10);

    policy.join_failed(failed);

    assert!(policy.next_attempt().is_some());
}

#[test]
fn leaving_the_hotspot_starts_the_backoff_over() {
    let mut policy = Policy::default();
    let start = Instant::now();
    offline_for(&mut policy, start, OFFLINE_GRACE);
    for _ in 0..RETRY_BACKOFF.len() {
        policy.join_failed(start + OFFLINE_GRACE);
    }
    policy.step(
        BmcState::WifiReconfiguration,
        Uplink::Offline,
        start + LIST_AFTER,
    );
    let back = start + LIST_AFTER + secs(10);
    policy.step(BmcState::Operational, Uplink::Offline, back);

    policy.join_failed(back);

    assert_eq!(policy.next_join, Some(back + RETRY_BACKOFF[0]));
}

#[test]
fn a_round_that_joined_plans_no_attempt() {
    let mut policy = Policy::default();
    let start = Instant::now();
    offline_for(&mut policy, start, OFFLINE_GRACE);

    policy.joined();

    assert_eq!(policy.next_attempt(), None);
}

#[test]
fn the_board_wakes_when_the_attempt_is_due() {
    let mut policy = Policy::default();
    let start = Instant::now();
    policy.step(BmcState::Operational, Uplink::Offline, start);

    assert_eq!(policy.wake_at(start), Some(start + OFFLINE_GRACE));
}

#[test]
fn an_attempt_already_due_waits_for_the_tick() {
    let mut policy = Policy::default();
    let start = Instant::now();
    policy.step(BmcState::Operational, Uplink::Offline, start);

    assert_eq!(policy.wake_at(start + OFFLINE_GRACE), None);
}

#[test]
fn one_reading_without_an_address_is_no_loss() {
    let mut loss = AddressLoss::default();

    assert!(!loss.read(&Ok(None)));
}

#[test]
fn two_readings_without_an_address_are_a_loss() {
    let mut loss = AddressLoss::default();
    loss.read(&Ok(None));

    assert!(loss.read(&Ok(None)));
}

#[test]
fn a_failed_reading_is_no_reading_without_an_address() {
    let mut loss = AddressLoss::default();
    loss.read(&Ok(None));
    loss.read(&Err(anyhow::anyhow!("no status")));

    assert!(!loss.read(&Ok(None)));
}
