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

//! Stopping a station join before it ends: the drivers race the wait for the
//! network against a [`JoinCancel`], and undo a cancelled join like a failed one.

use std::future::Future;

use anyhow::Result;
pub use bmc_net_types::wifi::JoinStop;
use tokio::sync::watch;

/// The join cancelled before it ended, as [`JoinStop`] says.
/// The error a driver returns for it, told apart from a failure by downcasting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JoinCancelled(pub JoinStop);

impl std::fmt::Display for JoinCancelled {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.0 {
            JoinStop::Stop => f.write_str("the join was stopped"),
            JoinStop::Switch => f.write_str("the join was replaced by another"),
        }
    }
}

impl std::error::Error for JoinCancelled {}

impl JoinCancelled {
    /// How `err` was cancelled, `None` for a join that failed.
    #[must_use]
    pub fn of(err: &anyhow::Error) -> Option<JoinStop> {
        err.downcast_ref::<Self>().map(|cancelled| cancelled.0)
    }
}

/// What a join watches for being cancelled.
#[derive(Debug, Clone)]
pub struct JoinCancel(Option<watch::Receiver<Option<JoinStop>>>);

/// Cancels the join holding its [`JoinCancel`].
#[derive(Debug)]
pub struct JoinCanceller(watch::Sender<Option<JoinStop>>);

impl JoinCancel {
    /// A join nothing cancels.
    #[must_use]
    pub fn never() -> Self {
        Self(None)
    }

    #[must_use]
    pub fn new() -> (JoinCanceller, Self) {
        let (sender, receiver) = watch::channel(None);
        (JoinCanceller(sender), Self(Some(receiver)))
    }

    /// How the join is cancelled so far.
    #[must_use]
    pub fn stopped(&self) -> Option<JoinStop> {
        *self.0.as_ref()?.borrow()
    }

    /// Resolves once the join is cancelled; never for one nothing can cancel any more.
    pub async fn cancelled(&self) -> JoinStop {
        self.first(|stop| stop.is_some())
            .await
            .expect("BUG: waited for a cancel, got none")
    }

    /// Resolves once another join replaces this one.
    pub async fn switched(&self) {
        self.first(|stop| stop == Some(JoinStop::Switch)).await;
    }

    async fn first(&self, wanted: impl Fn(Option<JoinStop>) -> bool) -> Option<JoinStop> {
        let Some(receiver) = self.0.as_ref() else {
            return std::future::pending().await;
        };
        let mut receiver = receiver.clone();
        let came = receiver
            .wait_for(|stop| wanted(*stop))
            .await
            .map(|stop| *stop);
        match came {
            Ok(stop) => stop,
            Err(_) => std::future::pending().await,
        }
    }
}

impl JoinCanceller {
    /// The latest cancel decides: a Stop after a Switch whose successor went away brings the station back.
    pub fn cancel(&self, how: JoinStop) {
        self.0.send_replace(Some(how));
    }
}

/// How the wait for a joined network ended.
#[derive(Debug)]
pub(crate) enum Waited {
    Joined,
    Failed(anyhow::Error),
    Cancelled(JoinStop),
}

/// Waits for `joined`, unless the join is cancelled first.
/// A cancel that comes as the network does still wins: the user asked for it last.
pub(crate) async fn wait_or_cancel(
    joined: impl Future<Output = Result<()>>,
    cancel: &JoinCancel,
) -> Waited {
    tokio::select! {
        biased;
        how = cancel.cancelled() => Waited::Cancelled(how),
        joined = joined => match joined {
            Ok(()) => Waited::Joined,
            Err(e) => Waited::Failed(e),
        },
    }
}

/// What undoes a join that did not end on its network.
pub(crate) trait Rollback {
    /// Puts the attempted network's saved section back as it was before the join,
    /// so a wrong password is not remembered.
    async fn put_back(&self);
    /// Saves the station from before the join back as the enabled one,
    /// and with `bring_up` brings it back on the air and waits for it.
    async fn restore(&self, bring_up: bool);
}

/// Undoes what `waited` calls for, and says how the join ended.
pub(crate) async fn settle(waited: Waited, rollback: &impl Rollback) -> Result<()> {
    match waited {
        Waited::Joined => Ok(()),
        Waited::Failed(e) => {
            rollback.put_back().await;
            rollback.restore(true).await;
            Err(e)
        }
        Waited::Cancelled(how) => {
            rollback.put_back().await;
            rollback.restore(how == JoinStop::Stop).await;
            Err(JoinCancelled(how).into())
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::time::Duration;

    use super::*;

    /// The rollback steps a join took, in order.
    #[derive(Default)]
    struct Recorded(Mutex<Vec<&'static str>>);

    impl Rollback for Recorded {
        async fn put_back(&self) {
            self.steps().push("put back");
        }

        async fn restore(&self, bring_up: bool) {
            self.steps().push(if bring_up {
                "restore and bring up"
            } else {
                "restore saved"
            });
        }
    }

    impl Recorded {
        fn steps(&self) -> std::sync::MutexGuard<'_, Vec<&'static str>> {
            self.0
                .lock()
                .expect("BUG: no test panics holding the steps")
        }
    }

    async fn settled(waited: Waited) -> (Result<()>, Vec<&'static str>) {
        let rollback = Recorded::default();
        let outcome = settle(waited, &rollback).await;
        let steps = rollback.steps().clone();
        (outcome, steps)
    }

    #[tokio::test]
    async fn a_stopped_join_puts_back_and_brings_the_previous_station_up() {
        let (outcome, steps) = settled(Waited::Cancelled(JoinStop::Stop)).await;
        assert_eq!(steps, ["put back", "restore and bring up"]);
        let err = outcome.expect_err("a stopped join is no success");
        assert_eq!(JoinCancelled::of(&err), Some(JoinStop::Stop));
    }

    #[tokio::test]
    async fn a_switched_join_puts_back_and_leaves_the_radio_to_the_next_join() {
        let (outcome, steps) = settled(Waited::Cancelled(JoinStop::Switch)).await;
        assert_eq!(steps, ["put back", "restore saved"]);
        let err = outcome.expect_err("a replaced join is no success");
        assert_eq!(JoinCancelled::of(&err), Some(JoinStop::Switch));
    }

    #[tokio::test]
    async fn a_failed_join_is_not_reported_as_cancelled() {
        let (outcome, steps) = settled(Waited::Failed(anyhow::anyhow!("wrong password"))).await;
        assert_eq!(steps, ["put back", "restore and bring up"]);
        let err = outcome.expect_err("a failed join is no success");
        assert_eq!(JoinCancelled::of(&err), None);
    }

    #[tokio::test]
    async fn a_joined_network_undoes_nothing() {
        let (outcome, steps) = settled(Waited::Joined).await;
        assert!(outcome.is_ok());
        assert!(steps.is_empty(), "{steps:?}");
    }

    #[tokio::test(start_paused = true)]
    async fn a_cancel_ends_the_wait_for_the_network() {
        let (canceller, cancel) = JoinCancel::new();
        let never_joins = std::future::pending::<Result<()>>();
        let waiting = wait_or_cancel(never_joins, &cancel);
        let cancelling = async {
            tokio::time::sleep(Duration::from_secs(1)).await;
            canceller.cancel(JoinStop::Stop);
        };
        let (waited, ()) = tokio::join!(waiting, cancelling);
        assert!(
            matches!(waited, Waited::Cancelled(JoinStop::Stop)),
            "{waited:?}"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_join_nothing_cancels_waits_for_its_network() {
        let waited = wait_or_cancel(async { Ok(()) }, &JoinCancel::never()).await;
        assert!(matches!(waited, Waited::Joined), "{waited:?}");
    }

    #[tokio::test(start_paused = true)]
    async fn a_cancel_that_can_no_longer_come_leaves_the_wait_alone() {
        let (canceller, cancel) = JoinCancel::new();
        drop(canceller);
        let joins_later = async {
            tokio::time::sleep(Duration::from_secs(5)).await;
            Ok(())
        };
        let waited = wait_or_cancel(joins_later, &cancel).await;
        assert!(matches!(waited, Waited::Joined), "{waited:?}");
    }

    #[test]
    fn the_latest_cancel_decides() {
        let (canceller, cancel) = JoinCancel::new();
        canceller.cancel(JoinStop::Switch);
        canceller.cancel(JoinStop::Stop);
        assert_eq!(cancel.stopped(), Some(JoinStop::Stop));
    }
}
