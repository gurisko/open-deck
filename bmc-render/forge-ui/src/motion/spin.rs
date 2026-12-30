//! The turn of a progress ring that has no share to show.

use std::time::Duration;

/// One turn of the ring, as the Wi-Fi setup's joining spinner turns.
const TURN: Duration = Duration::from_millis(1_200);

/// A ring turning steadily from `now`, for as long as it shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spin {
    since: Duration,
}

impl Spin {
    #[must_use]
    pub const fn new(now: Duration) -> Self {
        Self { since: now }
    }

    /// How far round the current turn is at `now`, from 0 to just under 1.
    #[must_use]
    pub fn turn(&self, now: Duration) -> f32 {
        now.saturating_sub(self.since)
            .div_duration_f32(TURN)
            .fract()
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{Spin, TURN};

    const START: Duration = Duration::from_secs(3_600);

    #[test]
    fn a_whole_turn_comes_back_to_the_start() {
        let spin = Spin::new(START);
        assert!(spin.turn(START + TURN * 3).abs() < 1e-4);
    }

    #[test]
    fn half_a_turn_is_halfway_round() {
        let spin = Spin::new(START);
        assert!((spin.turn(START + TURN / 2) - 0.5).abs() < 1e-4);
    }
}
