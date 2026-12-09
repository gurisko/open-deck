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

//! Text the host words and keeps current while the widget sleeps.

use crate::relative_time::{RelTimeClamp, RelTimeFormat};

/// A span's text the host words against its own clock,
/// rewording it as time passes without running the widget.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LiveText {
    /// `now - anchor`, worded as a relative time.
    RelTime {
        /// Unix seconds.
        anchor: i64,
        format: RelTimeFormat,
        clamp: RelTimeClamp,
    },
}

impl LiveText {
    pub(crate) const fn kind(self) -> LiveTextKind {
        match self {
            Self::RelTime { .. } => LiveTextKind::RelTime,
        }
    }
}

/// The wire byte naming a [`LiveText`]'s variant, ahead of its payload.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum LiveTextKind {
    RelTime = 0,
}

impl TryFrom<u8> for LiveTextKind {
    type Error = u8;

    fn try_from(value: u8) -> Result<Self, u8> {
        match value {
            0 => Ok(Self::RelTime),
            other => Err(other),
        }
    }
}
