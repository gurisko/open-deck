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

//! The panic hook is process-wide and `caught` wraps it once,
//! so this binary holds a single test that installs its hook first.

use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::{AtomicUsize, Ordering};

use bmc_intl_pattern::caught;

static HOOK_RAN: AtomicUsize = AtomicUsize::new(0);

#[test]
fn a_caught_panic_does_not_reach_the_hook_and_one_outside_does() {
    let default = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        HOOK_RAN.fetch_add(1, Ordering::SeqCst);
        default(info);
    }));

    let nested = caught(|| {
        let inner = caught(|| panic!("inner probe"));
        assert!(inner.is_err(), "the inner panic is caught");
        panic!("outer probe after a nested call")
    });
    let panic = nested.expect_err("the outer panic is caught");
    assert_eq!(panic.said, "outer probe after a nested call");
    assert!(
        panic
            .at
            .as_deref()
            .is_some_and(|at| at.contains("tests/caught.rs")),
        "the location the silenced hook saw is kept: {panic:?}"
    );
    assert_eq!(
        HOOK_RAN.load(Ordering::SeqCst),
        0,
        "neither panic inside caught reaches the hook"
    );

    let outside = panic::catch_unwind(AssertUnwindSafe(|| panic!("outside probe")));
    assert!(outside.is_err());
    assert_eq!(
        HOOK_RAN.load(Ordering::SeqCst),
        1,
        "a panic outside caught still reaches the hook"
    );
}
