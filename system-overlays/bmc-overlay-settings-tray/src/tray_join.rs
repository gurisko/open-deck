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

//! A saved network's join the tray asked for, as the Network page shows it
//! before bmc's Wi-Fi status takes over, and after bmc says it failed.

use std::time::{Duration, Instant};

use crate::ui::settings::NetworkStatus;

/// How long a join asked for reads as joining with no word from bmc.
/// bmc reports its join at once, so this only ends one a compositor dropped.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(10);

/// How long a failed join shows: a join takes a while, and the user may have looked away.
const FAILURE_SHOWS: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TrayJoin {
    /// Asked for at `since`, and bmc has not said it joins yet.
    Asked { ssid: String, since: Instant },
    /// bmc said at `since` that the join failed or did not start.
    Failed { ssid: String, since: Instant },
}

impl TrayJoin {
    /// What the Network page shows of it, in place of bmc's Wi-Fi status.
    pub(crate) fn status(&self) -> NetworkStatus {
        match self {
            Self::Asked { ssid, .. } => NetworkStatus::Joining(ssid.clone()),
            Self::Failed { ssid, .. } => NetworkStatus::JoinFailed(ssid.clone()),
        }
    }

    pub(crate) fn asked(&self) -> bool {
        matches!(self, Self::Asked { .. })
    }

    /// When it stops showing.
    pub(crate) fn ends(&self) -> Instant {
        match self {
            Self::Asked { since, .. } => *since + ANSWER_TIMEOUT,
            Self::Failed { since, .. } => *since + FAILURE_SHOWS,
        }
    }
}
