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

use std::io::ErrorKind;
use std::time::Duration;

use anyhow::{Context, anyhow, bail};
use bmc_net_types::wifi::{EncryptionType, WifiScanItem};
use futures::{StreamExt, TryStreamExt};
use log::{debug, warn};
use netlink_packet_core::NetlinkPayload;
use netlink_sys::AsyncSocket;
use serde::{self, Deserialize};
use serde_json::json;
use wl_nl80211::{Nl80211Command, Nl80211Error, Nl80211Handle, Nl80211Message, Nl80211Scan};

use super::bss::scan_item;
use super::scan_dump::bss_entries;
use crate::wifi::utils::{CommandUtils, filter_sort_by_strongest_signal};

/// How long a scan of every channel may take: this USB radio takes up to 25 s.
const SCAN_TIMEOUT: Duration = Duration::from_secs(40);

/// A network's security as iwinfo reports it.
#[derive(Deserialize, Debug, Clone, Default)]
pub(super) struct ScanEncryption {
    pub(super) enabled: bool,
    #[serde(default)]
    pub(super) wep: Vec<String>,
    #[serde(default)]
    pub(super) wpa: Vec<i32>,
}

#[derive(Deserialize, Clone)]
struct WifiScanResultJson {
    #[serde(default)]
    ssid: String,
    #[serde(default)]
    mode: String,
    #[serde(default)]
    signal: i32,
    #[serde(default)]
    encryption: ScanEncryption,
}

#[derive(Deserialize, Clone)]
struct WifiScanResultJsonContainer {
    results: Vec<WifiScanResultJson>,
}

pub struct WifiScanner;

impl WifiScanner {
    /// Scans over nl80211 itself, and through iwinfo where the radio refuses that,
    /// as an interface in AP mode may: iwinfo scans through a station interface of its own there.
    /// rpcd answers `ubus call iwinfo scan` and every `ubus call uci` one at a time,
    /// so a scan through it holds up each read of the Wi-Fi configuration for as long as the radio scans.
    pub(crate) async fn wifi_scan(
        handle: &Nl80211Handle,
        device: &str,
    ) -> Result<Vec<WifiScanItem>, anyhow::Error> {
        // Ensure that interface is up (Later we should ensure that uci wireless config has SSIDs disabled but radio enabled and use wifi up instead)
        if let Err(e) = CommandUtils::call_ifconfig_cmd(&[device, "up"]).await {
            warn!("Cannot put {device} interface up: {e}");
        }

        let items = match scan_over_nl80211(handle, device).await? {
            Some(items) => items,
            None => scan_through_iwinfo(device).await?,
        };
        Ok(filter_sort_by_strongest_signal(items))
    }
}

/// The networks a scan over nl80211 finds, `None` where the radio would not start one.
async fn scan_over_nl80211(
    handle: &Nl80211Handle,
    device: &str,
) -> anyhow::Result<Option<Vec<WifiScanItem>>> {
    let if_index = match interface_index(device).await {
        Ok(index) => index,
        Err(e) => {
            debug!("Cannot scan {device} over nl80211: {e:#}");
            return Ok(None);
        }
    };
    let family = handle
        .handle
        .resolve_family::<Nl80211Message>()
        .await
        .context("resolve the nl80211 family")?;
    let scan_group = *family
        .multicast_groups
        .get("scan")
        .context("nl80211 offers no scan multicast group")?;
    // A connection of its own hears the scan end: the shared one keeps answering reads meanwhile.
    let (mut connection, _, mut events) =
        wl_nl80211::new_connection().context("open a netlink connection for scan events")?;
    let socket = connection.socket_mut().socket_mut();
    // The kernel delivers no multicast to an unbound socket: it holds port 0, the kernel's own.
    socket
        .bind_auto()
        .context("bind the netlink socket for scan events")?;
    socket
        .add_membership(scan_group)
        .context("join the nl80211 scan group")?;
    let listener = AbortOnDrop(tokio::spawn(connection));

    let trigger = Nl80211Scan::new(if_index).build();
    match handle
        .scan()
        .trigger(trigger)
        .execute()
        .await
        .try_collect::<Vec<_>>()
        .await
    {
        Ok(_) => {}
        Err(Nl80211Error::NetlinkError(e)) if e.to_io().kind() == ErrorKind::ResourceBusy => {
            debug!("A scan already runs on {device}; reading its results");
        }
        Err(e) => {
            debug!("{device} refused a scan over nl80211: {e}");
            return Ok(None);
        }
    }

    let ended = async {
        while let Some((message, _)) = events.next().await {
            let NetlinkPayload::InnerMessage(event) = message.payload else {
                continue;
            };
            if event.header.cmd == u8::from(Nl80211Command::NewScanResults) {
                return Ok(());
            }
            if event.header.cmd == u8::from(Nl80211Command::ScanAborted) {
                bail!("the scan on {device} was aborted");
            }
        }
        bail!("the scan events stopped before the scan on {device} ended")
    };
    tokio::time::timeout(SCAN_TIMEOUT, ended)
        .await
        .map_err(|_| anyhow!("the scan on {device} did not end within {SCAN_TIMEOUT:?}"))??;
    drop(listener);

    let items = bss_entries(handle, if_index)
        .await?
        .iter()
        .filter_map(|bss| scan_item(bss))
        .collect();
    Ok(Some(items))
}

async fn interface_index(device: &str) -> anyhow::Result<u32> {
    let path = format!("/sys/class/net/{device}/ifindex");
    let index = tokio::fs::read_to_string(&path)
        .await
        .with_context(|| format!("read {path}"))?;
    index
        .trim()
        .parse()
        .with_context(|| format!("parse {path}: {index:?}"))
}

/// Ends the scan event listener with the scan, however the scan ends.
struct AbortOnDrop(tokio::task::JoinHandle<()>);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

async fn scan_through_iwinfo(device: &str) -> anyhow::Result<Vec<WifiScanItem>> {
    let device_ubus_param = json!({"device": device}).to_string();
    let scan_result =
        CommandUtils::call_ubus_cmd(&["call", "iwinfo", "scan", &device_ubus_param]).await?;
    Ok(process_json_entry(parse_scan_result(&scan_result)?))
}

fn parse_scan_result(scan_result: &str) -> anyhow::Result<WifiScanResultJsonContainer> {
    serde_json::from_str::<WifiScanResultJsonContainer>(scan_result)
        .map_err(|e| anyhow::anyhow!("{e}"))
}

/// Converts the scanned access points, skipping (with a warning) any single
/// entry that fails to convert rather than failing the whole scan. This keeps
/// one exotic neighbouring AP (e.g. an unrecognized encryption combination)
/// from blanking the entire network list.
fn process_json_entry(container: WifiScanResultJsonContainer) -> Vec<WifiScanItem> {
    container
        .results
        .into_iter()
        .filter(|item| item.mode == "Master")
        .filter_map(|item| {
            let ssid = item.ssid.clone();
            WifiScanItem::try_from(item)
                .inspect_err(|e| warn!("skipping access point {ssid:?} in scan: {e}"))
                .ok()
        })
        .collect()
}

impl TryFrom<WifiScanResultJson> for WifiScanItem {
    type Error = anyhow::Error;

    fn try_from(item: WifiScanResultJson) -> Result<Self, Self::Error> {
        Ok(WifiScanItem::new(
            item.ssid,
            item.signal,
            item.encryption.try_into()?,
        ))
    }
}

impl TryFrom<ScanEncryption> for EncryptionType {
    type Error = anyhow::Error;

    fn try_from(mut item: ScanEncryption) -> Result<Self, Self::Error> {
        if !item.enabled {
            return Ok(Self::None);
        }

        if !item.wep.is_empty() {
            match item.wep[0].as_str() {
                "shared" => Ok(Self::WepShared),
                "open" => Ok(Self::Wep),
                _ => {
                    let msg = format!("WEP encryption not recognized: {item:?}");
                    warn!("{msg}");
                    bail!(msg)
                }
            }
        } else if !item.wpa.is_empty() {
            item.wpa.sort_unstable();
            match item.wpa.as_slice() {
                [1] => Ok(Self::Wpa),
                [2] => Ok(Self::Wpa2),
                [3] | [1, 2, 3] => Ok(Self::Wpa3),
                [1, 2] => Ok(Self::Wpa1_2),
                [2, 3] => Ok(Self::Wpa2_3),
                _ => {
                    let msg = format!("WPA encryption not recognized: {item:?}");
                    warn!("{msg}");
                    bail!(msg)
                }
            }
        } else {
            let msg = format!("Encryption not recognized: {item:?}");
            warn!("{msg}");
            bail!(msg)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wifi::utils::{filter_empty_ssid, filter_unsupported_enc};
    use anyhow::Result;
    use bmc_net_types::wifi::SignalStrength;

    #[test]
    fn test_filter_with_empty_ssid() {
        let entries: Result<Vec<WifiScanItem>> = vec![
            WifiScanResultJson {
                mode: "Master".to_owned(),
                signal: -80,
                encryption: ScanEncryption {
                    enabled: true,
                    wep: Vec::new(),
                    wpa: vec![2],
                },
                ssid: "test".to_owned(),
            },
            WifiScanResultJson {
                mode: "Master".to_owned(),
                signal: -50,
                encryption: ScanEncryption {
                    enabled: true,
                    wep: Vec::new(),
                    wpa: vec![2],
                },
                ssid: String::new(),
            },
        ]
        .into_iter()
        .map(WifiScanItem::try_from)
        .collect();

        let entries: Vec<WifiScanItem> = entries
            .expect("BUG: Error in struct conversion")
            .into_iter()
            .filter(filter_empty_ssid)
            .collect();

        assert_eq!(1, entries.len());
    }

    #[test]
    fn test_filter_unsupported_enc() {
        let entries: Result<Vec<WifiScanItem>> = vec![
            WifiScanResultJson {
                mode: "Master".to_owned(),
                signal: -80,
                encryption: ScanEncryption {
                    enabled: true,
                    wep: Vec::new(),
                    wpa: vec![2],
                },
                ssid: "test".to_owned(),
            },
            WifiScanResultJson {
                mode: "Master".to_owned(),
                signal: -50,
                encryption: ScanEncryption {
                    enabled: true,
                    wep: Vec::new(),
                    wpa: vec![3],
                },
                ssid: "test2".to_owned(),
            },
            WifiScanResultJson {
                mode: "Master".to_owned(),
                signal: -50,
                encryption: ScanEncryption {
                    enabled: true,
                    wep: Vec::new(),
                    wpa: vec![1, 2, 3],
                },
                ssid: "test3".to_owned(),
            },
        ]
        .into_iter()
        .map(WifiScanItem::try_from)
        .collect();

        let entries: Vec<WifiScanItem> = entries
            .expect("BUG: Error in struct conversion")
            .into_iter()
            .filter(filter_unsupported_enc)
            .collect();

        assert_eq!(1, entries.len());
    }

    #[test]
    fn test_filter_sort_by_strongest_signal() {
        let entries: Result<Vec<WifiScanItem>> = vec![
            WifiScanResultJson {
                mode: "Master".to_owned(),
                signal: -80,
                encryption: ScanEncryption {
                    enabled: true,
                    wep: Vec::new(),
                    wpa: vec![2],
                },
                ssid: "test".to_owned(),
            },
            WifiScanResultJson {
                mode: "Master".to_owned(),
                signal: -50,
                encryption: ScanEncryption {
                    enabled: true,
                    wep: Vec::new(),
                    wpa: vec![2],
                },
                ssid: "test".to_owned(),
            },
        ]
        .into_iter()
        .map(WifiScanItem::try_from)
        .collect();

        let entries = entries.expect("BUG: Error in struct conversion");

        assert_eq!(
            -50,
            filter_sort_by_strongest_signal(entries)[0].signal_level
        );
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "the body is one captured ubus JSON payload, not branching logic"
    )]
    fn test_parse_scanner_output() {
        let output = r#"{
                    "results": [
                        {
                            "ssid": "ubnt-ms",
                            "bssid": "80:2A:A8:5A:05:36",
                            "mode": "Master",
                            "channel": 11,
                            "signal": -73,
                            "quality": 37,
                            "quality_max": 70,
                            "encryption": {
                                "enabled": true,
                                "wpa": [
                                    1
                                ],
                                "authentication": [
                                    "psk"
                                ],
                                "ciphers": [
                                    "ccmp"
                                ]
                            }
                        },
                        {
                            "ssid": "braiins_service",
                            "bssid": "36:55:49:1F:A8:DF",
                            "mode": "Master",
                            "channel": 7,
                            "signal": -37,
                            "quality": 70,
                            "quality_max": 70,
                            "encryption": {
                                "enabled": true,
                                "wpa": [
                                    2,
                                    3
                                ],
                                "authentication": [
                                    "psk",
                                    "sae"
                                ],
                                "ciphers": [
                                    "ccmp"
                                ]
                            }
                        },
                        {
                            "ssid": "Vodafone-2EB2",
                            "bssid": "34:2C:C4:49:54:61",
                            "mode": "Master",
                            "channel": 1,
                            "signal": -84,
                            "quality": 26,
                            "quality_max": 70,
                            "encryption": {
                                "enabled": true,
                                "wpa": [
                                    3,
                                    2
                                ],
                                "authentication": [
                                    "psk"
                                ],
                                "ciphers": [
                                    "ccmp"
                                ]
                            }
                        },
                        {
                            "ssid": "braiins_servicexxx",
                            "bssid": "2A:9E:EA:66:09:9F",
                            "mode": "Master",
                            "channel": 11,
                            "signal": -33,
                            "quality": 70,
                            "quality_max": 70,
                            "encryption": {
                                "enabled": false
                            }
                        },
                        {
                            "ssid": "TestWEP",
                            "bssid": "DC:41:A9:36:E9:8A",
                            "mode": "Master",
                            "channel": 6,
                            "signal": -35,
                            "quality": 70,
                            "quality_max": 70,
                            "encryption": {
                                "enabled": true,
                                "wep": [
                                    "open",
                                    "shared"
                                ],
                                "ciphers": [
                                    "wep-40",
                                    "wep-104"
                                ]
                            }
                        },
                        {
                            "bssid": "DC:41:A9:36:E9:8A",
                            "mode": "Master",
                            "channel": 6,
                            "signal": 0,
                            "quality": 70,
                            "quality_max": 70,
                            "encryption": {
                                "enabled": true,
                                "wep": [
                                    "open",
                                    "shared"
                                ],
                                "ciphers": [
                                    "wep-40",
                                    "wep-104"
                                ]
                            }
                        }
                    ]
                }"#;

        let scan_parsed: WifiScanResultJsonContainer =
            serde_json::from_str(output).expect("BUG: Test failed!");

        assert!(scan_parsed.results.iter().any(|e| {
            e.ssid == "braiins_service"
                && EncryptionType::try_from(e.encryption.clone()).expect("BUG: Error")
                    == EncryptionType::Wpa2_3
        }));

        let cell = scan_parsed
            .clone()
            .results
            .into_iter()
            .find(|e| e.ssid == "ubnt-ms")
            .and_then(|e| WifiScanItem::try_from(e).ok())
            .expect("BUG: Failed to parse cell");
        assert_eq!(cell.ssid, "ubnt-ms");
        assert_eq!(cell.encryption_type, EncryptionType::Wpa);
        assert_eq!(cell.signal_strength(), SignalStrength::Fair);

        let cell = scan_parsed
            .clone()
            .results
            .into_iter()
            .find(|e| e.ssid == "Vodafone-2EB2")
            .and_then(|e| WifiScanItem::try_from(e).ok())
            .expect("BUG: Failed to parse cell");
        assert_eq!(cell.ssid, "Vodafone-2EB2");
        assert_eq!(cell.encryption_type, EncryptionType::Wpa2_3);
        assert_eq!(cell.signal_strength(), SignalStrength::Low);

        let cell = scan_parsed
            .clone()
            .results
            .into_iter()
            .find(|e| e.ssid == "braiins_service")
            .and_then(|e| WifiScanItem::try_from(e).ok())
            .expect("BUG: Failed to parse cell");
        assert_eq!(cell.ssid, "braiins_service");
        assert_eq!(cell.encryption_type, EncryptionType::Wpa2_3);
        assert_eq!(cell.signal_strength(), SignalStrength::Excellent);

        let cell = scan_parsed
            .clone()
            .results
            .into_iter()
            .find(|e| e.ssid == "TestWEP")
            .and_then(|e| WifiScanItem::try_from(e).ok())
            .expect("BUG: Failed to parse cell");
        assert_eq!(cell.ssid, "TestWEP");
        assert_eq!(cell.encryption_type, EncryptionType::Wep);
        assert_eq!(cell.signal_strength(), SignalStrength::Excellent);

        let cell = scan_parsed
            .clone()
            .results
            .into_iter()
            .find(|e| e.ssid.is_empty())
            .and_then(|e| WifiScanItem::try_from(e).ok())
            .expect("BUG: Failed to parse cell");
        assert_eq!(cell.ssid, ""); // Intentionally empty SSID
        assert_eq!(cell.encryption_type, EncryptionType::Wep);
        assert_eq!(cell.signal_strength(), SignalStrength::Offline);

        let res = filter_sort_by_strongest_signal(
            scan_parsed
                .clone()
                .results
                .into_iter()
                .filter_map(|e| WifiScanItem::try_from(e).ok())
                .collect::<Vec<WifiScanItem>>(),
        );
        assert_eq!(res.len(), 6);
        assert_eq!(res[0].signal_level, 0);
        assert_eq!(res[0].ssid, ""); // Intentionally empty SSID
        assert_eq!(res[1].signal_level, -33);
        assert_eq!(res[1].ssid, "braiins_servicexxx");
        assert_eq!(res[3].signal_level, -37);
    }
}
