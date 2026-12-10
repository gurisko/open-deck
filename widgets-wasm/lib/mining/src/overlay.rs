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

//! Shared mining overlays: the auth-error banner and the stale-data pill,
//! floated over a view's root via the SDK status overlay.

use bmc_wasm_sdk::{
    Intl, Message, Node, SystemTime, ViewportShape, format_lazy, message_descriptor,
    with_error_overlay, with_stale_overlay,
};

use crate::bos::AuthMode;

pub const AUTH_ERROR_TEXT: Message = message_descriptor!(
    default_message: "Cannot authenticate",
    description: "Small error pill over a widget reading a Bitcoin miner, which refused the account's token or password",
);
pub const UNBOUND_TEXT: Message = message_descriptor!(
    default_message: "Bind a BOS account",
    description: "Small error pill over a widget reading a Bitcoin miner, when none of its accounts is picked in its settings; BOS is Braiins OS, the miner's firmware",
);
pub const AMBIGUOUS_TEXT: Message = message_descriptor!(
    default_message: "Bind one BOS account, not both",
    description: "Small error pill over a widget reading a Bitcoin miner, when both of its accounts are picked in its settings; BOS is Braiins OS, the miner's firmware",
);

/// Which mining overlay to show: auth-error banner, stale pill,
/// a "failed to load" banner for a source that never loaded and is now failing,
/// or a binding prompt when the account slots are not usable.
#[derive(Clone, Debug)]
pub enum OverlayKind {
    Auth,
    Stale(SystemTime),
    Failed(String),
    Unbound,
    Ambiguous,
}

/// The overlay a binding state earns before any data is consulted.
#[must_use]
pub fn binding_overlay(mode: &AuthMode) -> Option<OverlayKind> {
    match mode {
        AuthMode::Unbound => Some(OverlayKind::Unbound),
        AuthMode::Ambiguous => Some(OverlayKind::Ambiguous),
        AuthMode::Local { .. } | AuthMode::Remote { .. } => None,
    }
}

/// Float the chosen overlay over a view's root, placed per viewport shape.
#[must_use]
pub fn apply_overlay(
    intl: &Intl,
    root: Node,
    kind: Option<OverlayKind>,
    shape: ViewportShape,
) -> Node {
    let reason = match kind {
        None => return root,
        Some(OverlayKind::Stale(anchor)) => return with_stale_overlay(root, anchor, shape),
        Some(OverlayKind::Failed(reason)) => reason,
        Some(OverlayKind::Auth) => format_lazy(intl, &AUTH_ERROR_TEXT),
        Some(OverlayKind::Unbound) => format_lazy(intl, &UNBOUND_TEXT),
        Some(OverlayKind::Ambiguous) => format_lazy(intl, &AMBIGUOUS_TEXT),
    };
    with_error_overlay(root, &reason, shape)
}

#[cfg(test)]
mod tests {
    use bmc_wasm_sdk::wasm_test;

    use super::{OverlayKind, binding_overlay};
    use crate::bos::{AuthMode, Placeholders};

    const PLACEHOLDERS: Placeholders = Placeholders {
        token: "t",
        username: "u",
        password: "p",
    };

    #[wasm_test]
    fn only_a_missing_or_double_binding_yields_an_overlay() {
        let derive =
            |local, remote| AuthMode::derive(local, remote, "http://m/api/v1", PLACEHOLDERS);
        assert!(matches!(
            binding_overlay(&derive(false, false)),
            Some(OverlayKind::Unbound)
        ));
        assert!(matches!(
            binding_overlay(&derive(true, true)),
            Some(OverlayKind::Ambiguous)
        ));
        assert!(binding_overlay(&derive(true, false)).is_none());
        assert!(binding_overlay(&derive(false, true)).is_none());
    }
}
