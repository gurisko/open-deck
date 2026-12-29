// Copyright (C) 2026  Braiins Systems s.r.o.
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

//! The network a scan's BSS entry describes, read as iwinfo reads it,
//! so a scan over nl80211 lists the same networks with the same security as `ubus call iwinfo scan`.
//! The 802.11 elements are read here rather than by wl-nl80211,
//! which drops the last key management suite of an RSN element that ends with it.

use bmc_net_types::wifi::{EncryptionType, WifiScanItem};
use log::warn;
use netlink_packet_core::NlasIterator;

use super::scanner::ScanEncryption;

const NL80211_BSS_CAPABILITY: u16 = 5;
const NL80211_BSS_INFORMATION_ELEMENTS: u16 = 6;
const NL80211_BSS_SIGNAL_MBM: u16 = 7;
const NL80211_BSS_BEACON_IES: u16 = 11;

const CAPABILITY_ESS: u16 = 1 << 0;
const CAPABILITY_PRIVACY: u16 = 1 << 4;

const ELEMENT_SSID: u8 = 0;
const ELEMENT_RSN: u8 = 48;
const ELEMENT_VENDOR: u8 = 221;

const MICROSOFT_OUI: [u8; 3] = [0x00, 0x50, 0xF2];
/// The type of the Microsoft vendor element that carries WPA1.
const VENDOR_TYPE_WPA: u8 = 1;

/// The level of a network whose entry carries no signal.
const UNKNOWN_SIGNAL_DBM: i32 = -100;

/// The network the BSS entry `bss`, its nested attributes, describes,
/// `None` for one that is no access point or whose security is not recognized.
pub(super) fn scan_item(bss: &[u8]) -> Option<WifiScanItem> {
    let mut capability = None;
    let mut signal_dbm = None;
    let mut elements = None;
    let mut beacon_elements = None;
    for nla in NlasIterator::new(bss).map_while(Result::ok) {
        let kind = nla.kind();
        let value_length = nla.value_length();
        let value = nla
            .into_inner()
            .get(4..4 + value_length)
            .unwrap_or_default();
        match kind {
            NL80211_BSS_CAPABILITY => {
                capability = value.first_chunk().copied().map(u16::from_ne_bytes);
            }
            NL80211_BSS_SIGNAL_MBM => {
                signal_dbm = value
                    .first_chunk()
                    .copied()
                    .map(|mbm| mbm_to_dbm(i32::from_ne_bytes(mbm)));
            }
            NL80211_BSS_INFORMATION_ELEMENTS => elements = Some(value),
            NL80211_BSS_BEACON_IES => beacon_elements = Some(value),
            _ => {}
        }
    }
    let capability = capability?;
    // iwinfo lists only infrastructure networks, its "Master" mode.
    if capability & CAPABILITY_ESS == 0 {
        return None;
    }
    let elements = elements.or(beacon_elements).unwrap_or_default();
    let ssid = elements_of(elements)
        .find(|&(id, _)| id == ELEMENT_SSID)
        .map(|(_, ssid)| String::from_utf8_lossy(ssid).into_owned())
        .unwrap_or_default();
    let encryption = encryption(capability & CAPABILITY_PRIVACY != 0, elements)
        .inspect_err(|e| warn!("skipping access point {ssid:?} in scan: {e}"))
        .ok()?;
    Some(WifiScanItem::new(
        ssid,
        signal_dbm.unwrap_or(UNKNOWN_SIGNAL_DBM),
        encryption,
    ))
}

#[expect(
    clippy::integer_division,
    reason = "whole dBm, truncated as iwinfo truncates them"
)]
fn mbm_to_dbm(mbm: i32) -> i32 {
    mbm / 100
}

/// The 802.11 elements in `bytes`, each its ID and its data; a truncated last one is left out.
fn elements_of(bytes: &[u8]) -> impl Iterator<Item = (u8, &[u8])> {
    let mut rest = bytes;
    std::iter::from_fn(move || {
        let (&[id, len], after) = rest.split_first_chunk::<2>()?;
        let (data, after) = after.split_at_checked(usize::from(len))?;
        rest = after;
        Some((id, data))
    })
}

/// The security iwinfo reports for a network:
/// encrypted by the privacy bit, the WPA versions from the RSN and WPA1 elements,
/// and WEP for an encrypted network with neither.
fn encryption(privacy: bool, elements: &[u8]) -> anyhow::Result<EncryptionType> {
    let mut wpa: Vec<i32> = elements_of(elements)
        .filter_map(|(id, data)| match id {
            ELEMENT_RSN => akm_suites(data),
            ELEMENT_VENDOR => data
                .strip_prefix(&MICROSOFT_OUI)?
                .split_first()
                .filter(|&(&kind, _)| kind == VENDOR_TYPE_WPA)
                .and_then(|(_, wpa)| akm_suites(wpa)),
            _ => None,
        })
        .flatten()
        .copied()
        .filter_map(akm_version)
        .collect();
    wpa.sort_unstable();
    wpa.dedup();
    let wep = if wpa.is_empty() {
        vec!["open".to_owned(), "shared".to_owned()]
    } else {
        Vec::new()
    };
    ScanEncryption {
        enabled: privacy,
        wep,
        wpa,
    }
    .try_into()
}

/// The key management suites of an RSN or WPA1 element's `data`:
/// a version, a group cipher, the counted pairwise ciphers, then the counted suites.
/// `None` where the suites are cut short, as iwinfo then counts none of them.
fn akm_suites(data: &[u8]) -> Option<&[[u8; 4]]> {
    let after_group = data.get(6..)?;
    let (pairwise_count, after_count) = after_group.split_first_chunk::<2>()?;
    let pairwise_len = 4 * usize::from(u16::from_le_bytes(*pairwise_count));
    let (_, after_pairwise) = after_count.split_at_checked(pairwise_len)?;
    let (akm_count, after_count) = after_pairwise.split_first_chunk::<2>()?;
    let akm_len = 4 * usize::from(u16::from_le_bytes(*akm_count));
    let (suites, _) = after_count.split_at_checked(akm_len)?;
    Some(suites.as_chunks::<4>().0)
}

/// The WPA version a key management suite counts for in iwinfo:
/// WPA1's 802.1X and PSK make WPA, RSN's make WPA2, and SAE, Suite B and OWE make WPA3.
fn akm_version(suite: [u8; 4]) -> Option<i32> {
    match suite {
        [0x00, 0x50, 0xF2, 1 | 2] => Some(1),
        [0x00, 0x0F, 0xAC, 1 | 2] => Some(2),
        [0x00, 0x0F, 0xAC, 8 | 11 | 12 | 13 | 18] => Some(3),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const IEEE_80211_OUI: [u8; 3] = [0x00, 0x0F, 0xAC];
    const AKM_8021X: [u8; 4] = [0x00, 0x0F, 0xAC, 1];
    const AKM_PSK: [u8; 4] = [0x00, 0x0F, 0xAC, 2];
    const AKM_PSK_SHA256: [u8; 4] = [0x00, 0x0F, 0xAC, 6];
    const AKM_SAE: [u8; 4] = [0x00, 0x0F, 0xAC, 8];
    const AKM_OWE: [u8; 4] = [0x00, 0x0F, 0xAC, 18];
    const WPA1_PSK: [u8; 4] = [0x00, 0x50, 0xF2, 2];

    fn element(id: u8, data: &[u8]) -> Vec<u8> {
        let mut bytes = vec![
            id,
            u8::try_from(data.len()).expect("BUG: test element too long"),
        ];
        bytes.extend_from_slice(data);
        bytes
    }

    /// An RSN or WPA1 element's data after its header: version 1, one CCMP group and pairwise cipher, then `akms`.
    fn suites_with(oui: [u8; 3], akms: &[[u8; 4]]) -> Vec<u8> {
        let cipher = [oui[0], oui[1], oui[2], 4];
        let mut data = vec![1, 0];
        data.extend_from_slice(&cipher);
        data.extend_from_slice(&1_u16.to_le_bytes());
        data.extend_from_slice(&cipher);
        let count = u16::try_from(akms.len()).expect("BUG: too many test suites");
        data.extend_from_slice(&count.to_le_bytes());
        for akm in akms {
            data.extend_from_slice(akm);
        }
        data
    }

    /// An RSN element ending right after its suites, with no capabilities field.
    fn rsn(akms: &[[u8; 4]]) -> Vec<u8> {
        element(ELEMENT_RSN, &suites_with(IEEE_80211_OUI, akms))
    }

    fn wpa1(akms: &[[u8; 4]]) -> Vec<u8> {
        let mut data = MICROSOFT_OUI.to_vec();
        data.push(VENDOR_TYPE_WPA);
        data.extend(suites_with(MICROSOFT_OUI, akms));
        element(ELEMENT_VENDOR, &data)
    }

    fn nla(kind: u16, value: &[u8]) -> Vec<u8> {
        let len = u16::try_from(4 + value.len()).expect("BUG: test attribute too long");
        let mut bytes = len.to_ne_bytes().to_vec();
        bytes.extend_from_slice(&kind.to_ne_bytes());
        bytes.extend_from_slice(value);
        bytes.resize(bytes.len().next_multiple_of(4), 0);
        bytes
    }

    fn bss(capability: u16, elements: &[u8]) -> Vec<u8> {
        let mut bytes = nla(NL80211_BSS_CAPABILITY, &capability.to_ne_bytes());
        bytes.extend(nla(NL80211_BSS_SIGNAL_MBM, &(-5_500_i32).to_ne_bytes()));
        bytes.extend(nla(NL80211_BSS_INFORMATION_ELEMENTS, elements));
        bytes
    }

    fn security(privacy: bool, extra: &[u8]) -> Option<EncryptionType> {
        let mut elements = element(ELEMENT_SSID, b"Home");
        elements.extend_from_slice(extra);
        let capability = if privacy {
            CAPABILITY_ESS | CAPABILITY_PRIVACY
        } else {
            CAPABILITY_ESS
        };
        scan_item(&bss(capability, &elements)).map(|item| item.encryption_type)
    }

    #[test]
    fn an_entry_gives_its_ssid_and_its_signal_in_dbm() {
        let entry = bss(CAPABILITY_ESS, &element(ELEMENT_SSID, b"Home"));
        let item = scan_item(&entry).expect("an open access point is listed");
        assert_eq!((item.ssid.as_str(), item.signal_level), ("Home", -55));
    }

    #[test]
    fn a_name_that_is_not_utf8_is_kept_lossily() {
        let entry = bss(CAPABILITY_ESS, &element(ELEMENT_SSID, b"Caf\xE9"));
        let item = scan_item(&entry).expect("a network with a Latin-1 name is still listed");
        assert_eq!(item.ssid, "Caf\u{FFFD}");
    }

    #[test]
    fn a_network_without_the_privacy_bit_is_open() {
        assert_eq!(security(false, &[]), Some(EncryptionType::None));
    }

    #[test]
    fn a_private_network_without_wpa_elements_is_wep() {
        assert_eq!(security(true, &[]), Some(EncryptionType::Wep));
    }

    #[test]
    fn rsn_ending_with_its_suites_is_wpa2() {
        assert_eq!(security(true, &rsn(&[AKM_PSK])), Some(EncryptionType::Wpa2));
    }

    #[test]
    fn rsn_with_capabilities_after_its_suites_is_wpa2() {
        let mut data = suites_with(IEEE_80211_OUI, &[AKM_PSK]);
        data.extend_from_slice(&[0x0C, 0x00]);
        assert_eq!(
            security(true, &element(ELEMENT_RSN, &data)),
            Some(EncryptionType::Wpa2)
        );
    }

    #[test]
    fn rsn_with_8021x_is_wpa2() {
        assert_eq!(
            security(true, &rsn(&[AKM_8021X])),
            Some(EncryptionType::Wpa2)
        );
    }

    #[test]
    fn rsn_with_sae_alone_is_wpa3() {
        assert_eq!(security(true, &rsn(&[AKM_SAE])), Some(EncryptionType::Wpa3));
    }

    #[test]
    fn rsn_with_psk_and_sae_is_wpa2_3() {
        assert_eq!(
            security(true, &rsn(&[AKM_PSK, AKM_SAE])),
            Some(EncryptionType::Wpa2_3)
        );
    }

    #[test]
    fn owe_counts_as_wpa3() {
        assert_eq!(security(true, &rsn(&[AKM_OWE])), Some(EncryptionType::Wpa3));
    }

    #[test]
    fn a_suite_iwinfo_does_not_count_adds_no_version() {
        assert_eq!(
            security(true, &rsn(&[AKM_PSK_SHA256])),
            Some(EncryptionType::Wep)
        );
    }

    #[test]
    fn a_wpa1_element_with_psk_is_wpa() {
        assert_eq!(
            security(true, &wpa1(&[WPA1_PSK])),
            Some(EncryptionType::Wpa)
        );
    }

    #[test]
    fn wpa1_beside_rsn_psk_is_wpa1_2() {
        let mut both = wpa1(&[WPA1_PSK]);
        both.extend(rsn(&[AKM_PSK]));
        assert_eq!(security(true, &both), Some(EncryptionType::Wpa1_2));
    }

    #[test]
    fn suites_cut_short_count_for_nothing() {
        let mut data = suites_with(IEEE_80211_OUI, &[AKM_PSK]);
        data.truncate(data.len() - 1);
        assert_eq!(
            security(true, &element(ELEMENT_RSN, &data)),
            Some(EncryptionType::Wep)
        );
    }

    #[test]
    fn a_truncated_last_element_leaves_the_others_read() {
        let mut extra = rsn(&[AKM_PSK]);
        extra.extend_from_slice(&[ELEMENT_VENDOR, 40, 0x00, 0x50]);
        assert_eq!(security(true, &extra), Some(EncryptionType::Wpa2));
    }

    #[test]
    fn another_vendor_element_adds_nothing() {
        let wps = element(ELEMENT_VENDOR, &[0x00, 0x50, 0xF2, 0x04, 0x10, 0x4A]);
        assert_eq!(security(false, &wps), Some(EncryptionType::None));
    }

    #[test]
    fn an_ad_hoc_network_is_not_listed() {
        let entry = bss(1 << 1, &element(ELEMENT_SSID, b"Peer"));
        assert!(scan_item(&entry).is_none());
    }

    #[test]
    fn beacon_elements_stand_in_for_missing_probe_response_ones() {
        let mut entry = nla(NL80211_BSS_CAPABILITY, &CAPABILITY_ESS.to_ne_bytes());
        entry.extend(nla(
            NL80211_BSS_BEACON_IES,
            &element(ELEMENT_SSID, b"Beacon"),
        ));
        let item = scan_item(&entry).expect("an access point heard only by beacon is listed");
        assert_eq!(
            (item.ssid.as_str(), item.signal_level),
            ("Beacon", UNKNOWN_SIGNAL_DBM)
        );
    }
}
