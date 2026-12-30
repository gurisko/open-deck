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

//! The stale pill of [`bmc_ui`], in the device language.

use bmc_ui::{Node, Span, SystemTime, ViewportShape};

use crate::{Intl, format_message};

/// Warning tag reading "Last refresh N ago",
/// self-ticking against the host clock.
#[must_use]
pub fn stale_tag(anchor: SystemTime) -> Node {
    bmc_ui::stale_tag(stale_label(anchor))
}

/// Float a "Last refresh N ago" pill over `root`.
#[must_use]
pub fn with_stale_overlay(root: Node, anchor: SystemTime, shape: ViewportShape) -> Node {
    bmc_ui::with_stale_overlay(root, stale_label(anchor), shape)
}

fn stale_label(anchor: SystemTime) -> Vec<Span> {
    let ago = bmc_ui::stale_age(anchor);
    format_message!(
        Intl::of_the_sdk().prose(),
        default_message: "Last refresh {ago}",
        description: "Small pill over a widget whose data is out of date; ago is a relative time such as 7m ago",
        values: { ago: ago },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wasm_test;

    #[wasm_test]
    fn the_age_stays_live_in_the_sentence() {
        let anchor = SystemTime { unix_secs: 0 };
        let label = stale_label(anchor);
        assert!(label.contains(&bmc_ui::stale_age(anchor)), "{label:?}");
        assert!(label.len() > 1, "the sentence goes around it: {label:?}");
    }
}
