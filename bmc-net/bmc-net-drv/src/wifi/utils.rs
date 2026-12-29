// Copyright (C) 2025  Braiins Systems s.r.o.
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

use std::path::{Path, PathBuf};

use anyhow::{Error, Result, anyhow, bail};
use bmc_net_types::wifi::{EncryptionType, WifiScanItem};
use bstr::ByteSlice;
use log::debug;
use serde::Deserialize;
use strum::{Display, EnumString};
use tokio::process::Command;
use tokio::time::{self, Duration, Instant, MissedTickBehavior};

use crate::{NetworkInterface, WIRELESS_CONFIG_FILE_PATH};
pub(crate) use bmc_net_observe::parse_iw_link_ssid;

/// Polls netifd until `interface` (a `network` section name such as `wifi_ap`)
/// reports itself up with an IPv4 address, which is the condition dnsmasq's
/// `dhcp_add` needs before it serves the interface. `ifup` returns as soon as
/// the request is queued, so this is what turns "asked for" into "up".
pub(crate) async fn wait_for_interface_up(interface: &str, attempts: u8) -> Result<()> {
    #[derive(Deserialize)]
    struct InterfaceStatus {
        up: bool,
        #[serde(rename = "ipv4-address", default)]
        ipv4_address: Vec<serde_json::Value>,
    }

    let object = format!("network.interface.{interface}");
    let mut interval = time::interval(IP_CHECK_INTERVAL);
    interval.set_missed_tick_behavior(MissedTickBehavior::Skip);
    for i in 0..attempts {
        interval.tick().await;
        debug!("Waiting for {interface} to come up. Attempt {i}/{attempts}");
        match CommandUtils::call_ubus_cmd(&["call", &object, "status"]).await {
            Ok(output) => match serde_json::from_str::<InterfaceStatus>(&output) {
                Ok(status) if status.up && !status.ipv4_address.is_empty() => return Ok(()),
                Ok(_) => {}
                Err(e) => debug!("Unable to parse {object} status: {e}"),
            },
            Err(e) => debug!("Unable to query {object} status: {e}"),
        }
    }
    bail!("{interface} did not come up with an address")
}

/// How many times each phase of a join's wait polls before giving up.
pub(crate) const ATTEMPTS_TO_GET_IP: u8 = 30;
/// How many times the AP-activation waits poll before giving up.
pub(crate) const ATTEMPTS_TO_ACTIVATE_AP: u8 = 20;
/// Delay between IP-assignment polls.
const IP_CHECK_INTERVAL: Duration = Duration::from_secs(1);
/// Delay between wireless-config existence polls.
const WIRELESS_CONFIG_WAIT_INTERVAL: Duration = Duration::from_secs(1);
/// How many times [`wait_for_wireless_config`] polls before giving up.
const WIRELESS_CONFIG_GET_ATTEMPTS: u8 = 20;
/// The default OpenWRT `/etc/config/wireless` is always at least this large, so
/// a smaller file means the (asynchronous) write is still in progress.
const WIRELESS_CONFIG_MIN_SIZE: u64 = 300;

/// Whether `iw dev <device> station dump` reports the peer authorized:
/// the kernel sets the flag once the key handshake completes,
/// so a station that associated with a wrong passphrase never shows it.
pub(crate) fn parse_iw_station_authorized(output: &str) -> bool {
    output
        .lines()
        .filter_map(|line| line.trim().strip_prefix("authorized:"))
        .any(|value| value.trim() == "yes")
}

/// How long the peer in `iw dev <device> station dump` has been associated,
/// from its `connected time: N seconds` line.
pub(crate) fn parse_iw_station_connected_time(output: &str) -> Option<Duration> {
    output
        .lines()
        .find_map(|line| line.trim().strip_prefix("connected time:"))
        .and_then(|value| value.split_whitespace().next()?.parse().ok())
        .map(Duration::from_secs)
}

/// Whether the station dump shows an authorized session begun within `window`.
/// A reload that applies a new key re-associates, so a session older than the
/// reload is the one it replaces, still up because the reload is asynchronous.
fn fresh_authorized_session(output: &str, window: Duration) -> bool {
    parse_iw_station_authorized(output)
        && parse_iw_station_connected_time(output).is_some_and(|connected| connected <= window)
}

/// The station dump for `device`, or `None` unless its link names `ssid`.
pub(crate) async fn station_dump_on(device: &str, ssid: &str) -> Option<String> {
    match CommandUtils::call_iw_cmd(&["dev", device, "link"]).await {
        Ok(output)
            if parse_iw_link_ssid(&output).is_some_and(|joined| joined == ssid.as_bytes()) => {}
        Ok(_) => return None,
        Err(e) => {
            debug!("Unable to query the {device} link: {e}");
            return None;
        }
    }
    CommandUtils::call_iw_cmd(&["dev", device, "station", "dump"])
        .await
        .inspect_err(|e| debug!("Unable to query the {device} station: {e}"))
        .ok()
}

/// Whether `device` is authorized on `ssid` right now.
pub(crate) async fn station_authorized_on(device: &str, ssid: &str) -> bool {
    station_dump_on(device, ssid)
        .await
        .is_some_and(|dump| parse_iw_station_authorized(&dump))
}

/// Whether `device` holds an IPv4 address.
/// The `getifaddrs(3)` walk runs on the blocking pool:
/// it can stall for seconds while the kernel holds the rtnl lock.
pub(crate) async fn has_ipv4_address(device: String) -> bool {
    tokio::task::spawn_blocking(move || {
        NetworkInterface::get_by_substr(&device).and_then(|network| network.ipv4_address())
    })
    .await
    .inspect_err(|e| debug!("interface walk task panicked: {e}"))
    .ok()
    .flatten()
    .is_some()
}

/// Wait until the station is authorized on `ssid`, polling `dump` once per second.
/// `dump` reads the station dump on `ssid`, `None` while the station is elsewhere or has no netdev.
/// With `since`, only a session begun after it counts.
///
/// Neither an address nor the association proves a join. The previous lease
/// can still sit on the netdev, a wrong passphrase associates first
/// and only fails the key handshake afterwards, and joining the network
/// the station is already on finds the old session up until the reload lands.
pub(crate) async fn wait_for_station_authorized<P, Fut>(
    mut dump: P,
    ssid: &str,
    attempts: u8,
    since: Option<Instant>,
) -> Result<()>
where
    P: FnMut() -> Fut,
    Fut: Future<Output = Option<String>>,
{
    let mut interval = time::interval(IP_CHECK_INTERVAL);
    interval.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let mut associated = false;
    for i in 0..attempts {
        interval.tick().await;
        debug!("{i}/{attempts} attempt to see the station authorized on {ssid}");
        let Some(dump) = dump().await else {
            continue;
        };
        associated = true;
        let authorized = match since {
            Some(since) => fresh_authorized_session(&dump, since.elapsed()),
            None => parse_iw_station_authorized(&dump),
        };
        if authorized {
            debug!("The station is authorized on {ssid}");
            return Ok(());
        }
    }
    if associated {
        bail!("Could not connect to {ssid}. The password may be wrong.")
    }
    bail!("the station did not associate with {ssid}")
}

/// Wait until `has_address` holds, polling once per second.
pub(crate) async fn wait_for_address<A, Fut>(mut has_address: A, attempts: u8) -> Result<()>
where
    A: FnMut() -> Fut,
    Fut: Future<Output = bool>,
{
    let mut interval = time::interval(IP_CHECK_INTERVAL);
    interval.set_missed_tick_behavior(MissedTickBehavior::Skip);
    for i in 0..attempts {
        interval.tick().await;
        debug!("{i}/{attempts} attempt to see the station with an IP address");
        if has_address().await {
            return Ok(());
        }
    }
    Err(anyhow!("IP cannot be assigned. Failed to setup wifi"))
}

/// Wait until `/etc/config/wireless` exists and looks fully written.
///
/// Freshly flashed firmware writes the file asynchronously, so the size check
/// keeps callers from loading a half-written config.
pub(crate) async fn wait_for_wireless_config() -> Result<()> {
    let mut interval = time::interval(WIRELESS_CONFIG_WAIT_INTERVAL);
    interval.set_missed_tick_behavior(MissedTickBehavior::Skip);

    for i in 0..WIRELESS_CONFIG_GET_ATTEMPTS {
        interval.tick().await;
        debug!("Checking if wireless config exists. Attempt {i}/{WIRELESS_CONFIG_GET_ATTEMPTS}");
        if let Ok(metadata) = tokio::fs::metadata(WIRELESS_CONFIG_FILE_PATH).await
            && metadata.len() >= WIRELESS_CONFIG_MIN_SIZE
        {
            return Ok(());
        }
    }

    bail!("Wi-Fi config is not present")
}

/// Flags the scan item matching `connected_ssid` as the connected network.
pub(crate) fn mark_connected(items: &mut [WifiScanItem], connected_ssid: Option<String>) {
    if let Some(ssid) = connected_ssid {
        for item in items.iter_mut() {
            item.connected = item.ssid == ssid;
        }
    }
}

/// Deduplicate by SSID+encryption keeping the strongest signal, then order the
/// list strongest-first (ties broken alphabetically). Shared by every scanner.
pub(crate) fn filter_sort_by_strongest_signal(mut items: Vec<WifiScanItem>) -> Vec<WifiScanItem> {
    // Sort by SSID + encryption first so dedup keeps the strongest signal per
    // network. Matching SSIDs with different encryption types survive, since the
    // WPA3-only filter would otherwise drop the SSID entirely (BOS-2753).
    items.sort_by(|a, b| {
        b.ssid
            .cmp(&a.ssid)
            .then_with(|| b.encryption_type.cmp(&a.encryption_type))
            .then_with(|| b.signal_level.cmp(&a.signal_level))
    });
    items.dedup_by_key(|item| (item.ssid.clone(), item.encryption_type));
    // Present the strongest signal first, ties broken alphabetically by SSID.
    items.sort_by(|a, b| {
        b.signal_level
            .cmp(&a.signal_level)
            .then_with(|| a.ssid.cmp(&b.ssid))
    });
    items
}

/// Drops WPA3-only networks, which the station stack cannot yet join (BOS-2753).
pub(crate) fn filter_unsupported_enc(item: &WifiScanItem) -> bool {
    item.encryption_type != EncryptionType::Wpa3
}

/// Drops hidden networks whose SSID is empty.
pub(crate) fn filter_empty_ssid(item: &WifiScanItem) -> bool {
    !item.ssid.is_empty()
}

#[derive(Debug)]
pub struct WifiUtils;

impl WifiUtils {
    pub async fn get_device_by_syspath(syspath: &str) -> Result<String> {
        tokio::fs::read_dir(Path::new(syspath).join("net"))
            .await
            .map_err(|e| anyhow!("Could not access `net` under {syspath}: {e}"))?
            .next_entry()
            .await
            .map_err(|e| anyhow!("Could not access entries under {syspath}/net: {e}"))?
            .ok_or(anyhow!("No wifi device in specified syspath: {syspath}"))?
            .file_name()
            .into_string()
            .map_err(|e| Error::msg(format!("non-UTF-8 wifi device name: {}", e.display())))
    }

    pub async fn get_phy_path_by_syspath(syspath: &str) -> Result<PathBuf> {
        Ok(tokio::fs::read_dir(Path::new(syspath).join("ieee80211"))
            .await
            .map_err(|e| anyhow!("Could not access `ieee80211` under {syspath}: {e}"))?
            .next_entry()
            .await
            .map_err(|e| anyhow!("Could not access entries under {syspath}/ieee80211: {e}"))?
            .ok_or(anyhow!("No phy device in specified syspath: {syspath}"))?
            .path())
    }
}

/// Masks the value of every `"key"` field in a JSON-like string so WiFi
/// passwords never reach the logs. Handles both compact serde_json output
/// (`"key":"pass"`) and pretty-printed ubus output (`"key": "pass"`),
/// including escaped quotes inside the value.
#[expect(
    clippy::string_slice,
    reason = "every offset here comes from find(), char_indices() or a suffix of the               same &str, so all of them are char boundaries"
)]
pub(crate) fn redact_wifi_key(input: &str) -> String {
    const FIELD: &str = "\"key\"";

    let mut out = String::with_capacity(input.len());
    let mut rest = input;

    while let Some(pos) = rest.find(FIELD) {
        let field_end = pos + FIELD.len();
        out.push_str(&rest[..field_end]);
        rest = &rest[field_end..];

        let Some(value) = rest
            .trim_start()
            .strip_prefix(':')
            .map(str::trim_start)
            .and_then(|after_colon| after_colon.strip_prefix('"'))
        else {
            continue;
        };

        let Some(value_len) = json_string_value_len(value) else {
            continue;
        };

        // Emit everything up to and including the opening quote, then the
        // placeholder; leave the closing quote in `rest` for the next round.
        out.push_str(&rest[..rest.len() - value.len()]);
        out.push_str("<redacted>");
        rest = &value[value_len..];
    }

    out.push_str(rest);
    out
}

/// Length of a JSON string value up to (not including) its closing quote,
/// respecting backslash escapes; `None` if the string is unterminated.
fn json_string_value_len(s: &str) -> Option<usize> {
    let mut escaped = false;
    for (i, c) in s.char_indices() {
        if escaped {
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if c == '"' {
            return Some(i);
        }
    }
    None
}

#[derive(Debug)]
pub struct CommandUtils;

impl CommandUtils {
    const DEFAULT_DELAY: u64 = 20;

    async fn call_command_to_string(
        command_name: &str,
        args: &[&str],
        timeout: u64,
    ) -> Result<String> {
        let mut command = Command::new(command_name);
        for arg in args {
            command.arg(arg);
        }
        // On timeout the `output()` future is dropped; make that kill the
        // child instead of leaving it running in the background.
        command.kill_on_drop(true);

        tokio::time::timeout(tokio::time::Duration::from_secs(timeout), command.output())
            .await
            .map_err(|_| anyhow::anyhow!("Timeout waiting for {command_name} result!"))?
            .map(|res| {
                debug!(
                    "Command '{} {:?}' returned:{:?}\nstdout:\n{:?}\nstderr:\n{:?}\n",
                    command_name,
                    args.iter()
                        .map(|arg| redact_wifi_key(arg))
                        .collect::<Vec<_>>(),
                    res.status.code(),
                    res.stdout.to_str().map(redact_wifi_key),
                    res.stderr.to_str().map(redact_wifi_key)
                );

                res.status
                    .success()
                    .then(|| String::from_utf8_lossy(&res.stdout).to_string())
                    .ok_or_else(|| {
                        anyhow::anyhow!(
                            "Command {command_name} returned error {:?}",
                            res.status.code()
                        )
                    })
            })?
    }

    pub async fn call_iw_cmd(args: &[&str]) -> Result<String> {
        Self::call_command_to_string("/usr/sbin/iw", args, Self::DEFAULT_DELAY).await
    }

    pub async fn call_ifconfig_cmd(args: &[&str]) -> Result<String> {
        Self::call_command_to_string("/sbin/ifconfig", args, Self::DEFAULT_DELAY).await
    }

    /// `iwlist` scans can stall in the driver, so the caller picks the timeout.
    pub async fn call_iwlist_cmd(args: &[&str], timeout: u64) -> Result<String> {
        Self::call_command_to_string("/usr/sbin/iwlist", args, timeout).await
    }

    pub async fn call_ubus_cmd(args: &[&str]) -> Result<String> {
        Self::call_command_to_string("/bin/ubus", args, Self::DEFAULT_DELAY).await
    }

    pub async fn call_wifi_cmd(args: &[&str]) -> Result<String> {
        Self::call_command_to_string("/sbin/wifi", args, Self::DEFAULT_DELAY).await
    }
}

#[derive(Display, EnumString, Debug)]
pub enum WifiCommand {
    #[strum(serialize = "up")]
    Up,
    #[strum(serialize = "down")]
    Down,
    #[strum(serialize = "reload")]
    Reload,
    #[strum(serialize = "config")]
    Config,
}

impl WifiCommand {
    pub async fn restart() -> Result<()> {
        WifiCommand::down().await?;
        WifiCommand::up().await
    }

    pub async fn up() -> Result<()> {
        Self::run(Self::Up).await
    }

    pub async fn down() -> Result<()> {
        Self::run(Self::Down).await
    }

    pub async fn reload() -> Result<()> {
        Self::run(Self::Reload).await
    }

    pub async fn config() -> Result<()> {
        Self::run(Self::Config).await
    }

    async fn run(command: WifiCommand) -> Result<()> {
        _ = CommandUtils::call_wifi_cmd(&[&command.to_string()]).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{
        filter_sort_by_strongest_signal, fresh_authorized_session, mark_connected,
        parse_iw_link_ssid, parse_iw_station_authorized, parse_iw_station_connected_time,
        redact_wifi_key, wait_for_address, wait_for_station_authorized,
    };
    use bmc_net_observe::decode_printf;
    use bmc_net_types::wifi::{EncryptionType, WifiScanItem};
    use std::collections::VecDeque;
    use std::time::Duration;
    use tokio::time::Instant;

    #[test]
    fn dedups_matching_networks_keeping_strongest_signal() {
        let items = vec![
            WifiScanItem::new("test".into(), -80, EncryptionType::None),
            WifiScanItem::new("test".into(), -50, EncryptionType::None),
        ];
        let sorted = filter_sort_by_strongest_signal(items);
        assert_eq!(sorted.len(), 1);
        assert_eq!(sorted[0].signal_level, -50);
    }

    #[test]
    fn marks_only_the_connected_ssid() {
        let mut items = vec![
            WifiScanItem::new("home".into(), -50, EncryptionType::Wpa2),
            WifiScanItem::new("other".into(), -70, EncryptionType::Wpa2),
        ];
        mark_connected(&mut items, Some("home".into()));
        assert!(items[0].connected);
        assert!(!items[1].connected);
    }

    #[test]
    fn marks_nothing_when_not_connected() {
        let mut items = vec![WifiScanItem::new("home".into(), -50, EncryptionType::Wpa2)];
        mark_connected(&mut items, None);
        assert!(!items[0].connected);
    }

    #[test]
    fn parses_the_joined_ssid_from_iw_link() {
        let connected = "Connected to 11:22:33:44:55:66 (on wlan0)\n\tSSID: Home Net\n\tfreq: 2412\n\tsignal: -47 dBm\n";
        assert_eq!(
            parse_iw_link_ssid(connected).as_deref(),
            Some(b"Home Net".as_slice())
        );
        assert_eq!(parse_iw_link_ssid("Not connected.\n"), None);
        assert_eq!(
            parse_iw_link_ssid("Connected to 11:22:33:44:55:66 (on wlan0)\n\tSSID: \n"),
            None
        );
    }

    /// `iw dev wlan0 link` for a station associated with `ssid` as iw prints it.
    fn iw_link(ssid: &str) -> String {
        format!("Connected to 11:22:33:44:55:66 (on wlan0)\n\tSSID: {ssid}\n\tfreq: 2412\n")
    }

    #[test]
    fn decodes_the_hex_escapes_iw_puts_in_the_joined_ssid() {
        assert_eq!(
            parse_iw_link_ssid(&iw_link(r"Dom\xc5\xaf")).as_deref(),
            Some("Domů".as_bytes()),
            "iw escapes every non-printable byte, so a UTF-8 SSID never matches verbatim"
        );
        assert_eq!(
            parse_iw_link_ssid(&iw_link(r"\x20Home Net\x20")).as_deref(),
            Some(b" Home Net ".as_slice()),
            "a space at either end is escaped and must survive the trim"
        );
        assert_eq!(
            parse_iw_link_ssid(&iw_link(r"back\x5cslash")).as_deref(),
            Some(br"back\slash".as_slice())
        );
    }

    #[test]
    fn the_encoding_round_trips_the_control_characters() {
        assert_eq!(decode_printf(r"a\tb\nc\rd\ee"), b"a\tb\nc\rd\x1be");
        assert_eq!(decode_printf(r"tail\"), b"tail\\");
        assert_eq!(decode_printf(r"\xzz"), b"\\xzz");
    }

    /// `iw dev wlan0 station dump` for a station associated `connected` seconds ago.
    fn station_dump(authorized: &str, connected: u64) -> String {
        format!(
            "Station 11:22:33:44:55:66 (on wlan0)\n\tinactive time:\t30 ms\n\tsignal:  \t-47 dBm\n\tauthorized:\t{authorized}\n\tauthenticated:\tyes\n\tassociated:\tyes\n\tconnected time:\t{connected} seconds\n"
        )
    }

    #[test]
    fn reads_the_authorized_flag_from_iw_station_dump() {
        assert!(parse_iw_station_authorized(&station_dump("yes", 3)));
        assert!(
            !parse_iw_station_authorized(&station_dump("no", 3)),
            "associated and authenticated is not enough: the key handshake failed"
        );
    }

    #[test]
    fn a_station_dump_without_the_flag_is_not_authorized() {
        assert!(!parse_iw_station_authorized(""));
        assert!(!parse_iw_station_authorized(
            "Station 11:22:33:44:55:66 (on wlan0)\n\tsignal:  \t-47 dBm\n"
        ));
    }

    #[test]
    fn reads_the_association_age_from_iw_station_dump() {
        assert_eq!(
            parse_iw_station_connected_time(&station_dump("yes", 42)),
            Some(Duration::from_secs(42))
        );
        assert_eq!(parse_iw_station_connected_time(""), None);
    }

    #[test]
    fn only_a_session_begun_since_the_reload_counts() {
        let since_reload = Duration::from_secs(5);
        assert!(fresh_authorized_session(
            &station_dump("yes", 2),
            since_reload
        ));
        assert!(
            !fresh_authorized_session(&station_dump("yes", 3600), since_reload),
            "the session the reload replaces is still up"
        );
        assert!(!fresh_authorized_session(
            &station_dump("no", 2),
            since_reload
        ));
    }

    #[test]
    fn redacts_wifi_key_values() {
        assert_eq!(
            redact_wifi_key(r#"{"ssid":"net","key":"secret","disabled":"0"}"#),
            r#"{"ssid":"net","key":"<redacted>","disabled":"0"}"#
        );
        assert_eq!(
            redact_wifi_key("{\n\t\"key\": \"se\\\"cret\",\n\t\"mode\": \"ap\"\n}"),
            "{\n\t\"key\": \"<redacted>\",\n\t\"mode\": \"ap\"\n}"
        );
        assert_eq!(
            redact_wifi_key(r#"{"a":"1","b":"2"}"#),
            r#"{"a":"1","b":"2"}"#
        );
    }

    /// Hands out `reads` one per poll, then `None` for good.
    fn polls<T: Clone>(reads: &[T]) -> impl FnMut() -> Option<T> + use<T> {
        let mut reads: VecDeque<T> = reads.iter().cloned().collect();
        move || reads.pop_front()
    }

    #[tokio::test(start_paused = true)]
    async fn a_station_still_coming_back_is_waited_for() {
        let mut dumps = polls(&[None, None, Some(station_dump("yes", 0))]);

        let authorized =
            wait_for_station_authorized(|| std::future::ready(dumps().flatten()), "home", 5, None)
                .await;

        assert!(authorized.is_ok(), "{authorized:?}");
    }

    #[tokio::test(start_paused = true)]
    async fn a_station_that_never_comes_back_is_reported() {
        let authorized =
            wait_for_station_authorized(|| std::future::ready(None), "home", 5, None).await;

        assert!(
            authorized.is_err_and(|e| e.to_string().contains("did not associate")),
            "a station that never shows up on the network is not back"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn without_a_reload_to_outlast_an_older_session_counts() {
        let dump = station_dump("yes", 3600);

        let authorized =
            wait_for_station_authorized(|| std::future::ready(Some(dump.clone())), "home", 3, None)
                .await;

        assert!(authorized.is_ok(), "{authorized:?}");
    }

    #[tokio::test(start_paused = true)]
    async fn after_a_reload_the_session_it_replaces_does_not_count() {
        let dump = station_dump("yes", 3600);
        let reloaded_at = Instant::now();

        let authorized = wait_for_station_authorized(
            || std::future::ready(Some(dump.clone())),
            "home",
            3,
            Some(reloaded_at),
        )
        .await;

        assert!(authorized.is_err());
    }

    #[tokio::test(start_paused = true)]
    async fn an_address_that_arrives_late_is_waited_for() {
        let mut reads = polls(&[false, false, true]);

        let addressed = wait_for_address(|| std::future::ready(reads().unwrap_or(false)), 5).await;

        assert!(addressed.is_ok(), "{addressed:?}");
    }

    #[tokio::test(start_paused = true)]
    async fn an_address_that_never_arrives_is_reported() {
        let addressed = wait_for_address(|| std::future::ready(false), 5).await;

        assert!(addressed.is_err());
    }
}
