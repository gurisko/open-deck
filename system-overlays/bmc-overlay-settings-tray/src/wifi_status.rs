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

//! What bmc last said of the Wi-Fi, with the retry countdown running on between its reports.

use std::time::{Duration, Instant};

use bmc_system_overlay::{WifiState, WifiStatus};

use crate::ui::settings::NetworkStatus;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WifiReport {
    status: WifiStatus,
    received: Instant,
}

impl WifiReport {
    pub(crate) fn new(status: WifiStatus, received: Instant) -> Self {
        Self { status, received }
    }

    pub(crate) fn state(&self) -> WifiState {
        self.status.state
    }

    /// The network bmc is joining, if it is.
    pub(crate) fn joining(&self) -> Option<&str> {
        (self.status.state == WifiState::Joining).then_some(self.status.ssid.as_str())
    }

    /// The whole seconds left before the next try at `now`, rounded up, while bmc waits to retry.
    pub(crate) fn retry_seconds(&self, now: Instant) -> Option<u64> {
        (self.status.state == WifiState::Retrying).then(|| {
            let left = self.due().saturating_duration_since(now);
            left.as_secs() + u64::from(left.subsec_nanos() > 0)
        })
    }

    /// When the countdown next shows another second, while it still counts down.
    pub(crate) fn next_second(&self, now: Instant) -> Option<Instant> {
        let seconds = self.retry_seconds(now).filter(|&seconds| seconds > 0)?;
        self.due().checked_sub(Duration::from_secs(seconds - 1))
    }

    pub(crate) fn status(&self, now: Instant) -> NetworkStatus {
        let ssid = self.status.ssid.clone();
        match self.status.state {
            WifiState::Connected => NetworkStatus::Connected(ssid),
            WifiState::Joining => NetworkStatus::Joining(ssid),
            WifiState::Retrying => NetworkStatus::Retrying {
                ssid,
                seconds: self.retry_seconds(now).unwrap_or_default(),
                wait: self.wait_seconds(),
            },
            WifiState::Offline => NetworkStatus::Offline,
            WifiState::Hotspot => NetworkStatus::Hotspot(ssid),
            WifiState::Looking => NetworkStatus::Looking,
        }
    }

    fn due(&self) -> Instant {
        self.received + self.status.retry_in
    }

    fn wait_seconds(&self) -> u64 {
        let wait = self.status.retry_in;
        wait.as_secs() + u64::from(wait.subsec_nanos() > 0)
    }
}
