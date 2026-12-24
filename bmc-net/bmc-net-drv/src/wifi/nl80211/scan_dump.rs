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

//! The scan results the kernel holds, each BSS entry kept as its bytes.
//! wl-nl80211 decodes the elements in an entry, and one it cannot decode,
//! such as a network name that is not UTF-8, fails the whole dump: any access point in range could empty the list.

use anyhow::{Context, bail};
use futures::StreamExt;
use netlink_packet_core::{
    DecodeError, Emitable, NLM_F_DUMP, NLM_F_REQUEST, NetlinkMessage, NetlinkPayload, NlasIterator,
    ParseableParametrized,
};
use netlink_packet_generic::{GenlFamily, GenlHeader, GenlMessage};
use wl_nl80211::{Nl80211Command, Nl80211Handle};

const NL80211_ATTR_IFINDEX: u16 = 3;
const NL80211_ATTR_BSS: u16 = 47;

/// An nl80211 message whose attributes stay as their bytes.
#[derive(Debug)]
struct RawNl80211 {
    cmd: u8,
    attributes: Vec<u8>,
}

impl RawNl80211 {
    fn get_scan(if_index: u32) -> Self {
        let mut attributes = Vec::with_capacity(8);
        attributes.extend_from_slice(&8_u16.to_ne_bytes());
        attributes.extend_from_slice(&NL80211_ATTR_IFINDEX.to_ne_bytes());
        attributes.extend_from_slice(&if_index.to_ne_bytes());
        Self {
            cmd: Nl80211Command::GetScan.into(),
            attributes,
        }
    }
}

impl GenlFamily for RawNl80211 {
    fn family_name() -> &'static str {
        "nl80211"
    }

    fn version(&self) -> u8 {
        1
    }

    fn command(&self) -> u8 {
        self.cmd
    }
}

impl Emitable for RawNl80211 {
    fn buffer_len(&self) -> usize {
        self.attributes.len()
    }

    fn emit(&self, buffer: &mut [u8]) {
        buffer.copy_from_slice(&self.attributes);
    }
}

impl ParseableParametrized<[u8], GenlHeader> for RawNl80211 {
    fn parse_with_param(buffer: &[u8], header: GenlHeader) -> Result<Self, DecodeError> {
        Ok(Self {
            cmd: header.cmd,
            attributes: buffer.to_vec(),
        })
    }
}

/// The BSS entries of the last scan on the interface `if_index`, each the bytes of its nested attributes.
pub(super) async fn bss_entries(
    handle: &Nl80211Handle,
    if_index: u32,
) -> anyhow::Result<Vec<Vec<u8>>> {
    let mut request =
        NetlinkMessage::from(GenlMessage::from_payload(RawNl80211::get_scan(if_index)));
    request.header.flags = NLM_F_REQUEST | NLM_F_DUMP;
    let mut genetlink = handle.handle.clone();
    let mut responses = genetlink
        .request(request)
        .await
        .context("request the scan results")?;
    let mut entries = Vec::new();
    while let Some(response) = responses.next().await {
        let payload = response.context("read a scan result")?.payload;
        if let NetlinkPayload::Error(error) = &payload {
            bail!("the kernel refused the scan results: {}", error.to_io());
        }
        if let NetlinkPayload::InnerMessage(message) = payload {
            entries.extend(bss_attribute(&message.payload.attributes));
        }
    }
    Ok(entries)
}

/// The BSS attribute among a scan result's `attributes`.
fn bss_attribute(attributes: &[u8]) -> Option<Vec<u8>> {
    NlasIterator::new(attributes)
        .map_while(Result::ok)
        .find(|nla| nla.kind() == NL80211_ATTR_BSS)
        .map(|nla| nla.value().to_vec())
}
