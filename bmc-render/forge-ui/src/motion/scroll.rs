//! A list's position along one axis, as a finger drags it and as it settles after the lift.

use std::time::Duration;

use super::{ease_out_cubic, progress};

/// How long the list takes to settle after the lift, ease-out cubic, as the ripple finishes.
const SETTLE: Duration = Duration::from_millis(350);
/// How far ahead the finger's last speed carries the list once it lifts:
/// the settle aims at where that speed would take it in this long.
const FLING_AHEAD: Duration = Duration::from_millis(200);
/// A finger resting this long before the lift has stopped, and flings nothing.
const REST: Duration = Duration::from_millis(100);
/// How much the newest step weighs in the finger's speed, smoothing out uneven frames.
const SPEED_WEIGHT: f32 = 0.6;

/// Where a list may come to rest.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stops {
    /// Anywhere between its ends.
    Free,
    /// Only on a multiple of this step, such as the start of a card, or at its far end.
    Every(f32),
}

/// How far a list is scrolled along one axis, from 0 at its start to `max` at its end.
///
/// It follows the finger one to one while held, never past either end,
/// and after the lift settles where the finger's speed carried it, onto a stop.
/// Sampled at the caller's `now`, as the other motions are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scroll {
    max: f32,
    stops: Stops,
    phase: Phase,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    Resting {
        at: f32,
    },
    Held {
        at: f32,
        speed: f32,
        moved_at: Duration,
    },
    Settling {
        from: f32,
        to: f32,
        since: Duration,
    },
}

impl Scroll {
    /// Creates a `Scroll` at its start, that scrolls up to `max` and rests on `stops`.
    #[must_use]
    pub fn new(max: f32, stops: Stops) -> Self {
        Self {
            max: max.max(0.0),
            stops,
            phase: Phase::Resting { at: 0.0 },
        }
    }

    /// The far end changed, as the list's content did: a list past it comes back to it at once.
    pub fn set_max(&mut self, max: f32, now: Duration) {
        self.max = max.max(0.0);
        let at = self.offset(now).min(self.max);
        self.phase = match self.phase {
            Phase::Held {
                speed, moved_at, ..
            } => Phase::Held {
                at,
                speed,
                moved_at,
            },
            Phase::Resting { .. } => Phase::Resting { at },
            Phase::Settling { to, .. } => Phase::Settling {
                from: at,
                to: self.stop_near(to),
                since: now,
            },
        };
    }

    #[must_use]
    pub fn max(&self) -> f32 {
        self.max
    }

    /// A finger came down at `now`: a settling list stops where it is.
    pub fn press(&mut self, now: Duration) {
        self.phase = Phase::Held {
            at: self.offset(now),
            speed: 0.0,
            moved_at: now,
        };
    }

    /// The finger moved `by` along the axis at `now`;
    /// the list moves with it, so a finger moving towards the start scrolls towards the end.
    pub fn drag(&mut self, by: f32, now: Duration) {
        let Phase::Held {
            at,
            speed,
            moved_at,
        } = self.phase
        else {
            return;
        };
        let to = (at - by).clamp(0.0, self.max);
        let step = now.saturating_sub(moved_at).as_secs_f32();
        let speed = if step > 0.0 {
            let step_speed = (to - at) / step;
            SPEED_WEIGHT * step_speed + (1.0 - SPEED_WEIGHT) * speed
        } else {
            speed
        };
        self.phase = Phase::Held {
            at: to,
            speed,
            moved_at: now,
        };
    }

    /// The finger lifted at `now`: the list settles onto the stop its speed carries it nearest to.
    pub fn release(&mut self, now: Duration) {
        let Phase::Held {
            at,
            speed,
            moved_at,
        } = self.phase
        else {
            return;
        };
        let speed = if now.saturating_sub(moved_at) >= REST {
            0.0
        } else {
            speed
        };
        let aim = at + speed * FLING_AHEAD.as_secs_f32();
        self.settle(at, self.stop_near(aim), now);
    }

    /// Settle onto the stop nearest `offset` from wherever the list is at `now`,
    /// as a tap on an arrow or a page number asks.
    pub fn scroll_to(&mut self, offset: f32, now: Duration) {
        let from = self.offset(now);
        self.settle(from, self.stop_near(offset), now);
    }

    /// How far the list is scrolled at `now`.
    #[must_use]
    pub fn offset(&self, now: Duration) -> f32 {
        match self.phase {
            Phase::Resting { at } | Phase::Held { at, .. } => at,
            Phase::Settling { from, to, since } => {
                from + (to - from) * ease_out_cubic(progress(since, now, SETTLE))
            }
        }
    }

    /// Whether a finger is on it.
    #[must_use]
    pub fn held(&self) -> bool {
        matches!(self.phase, Phase::Held { .. })
    }

    /// Whether a frame later than `now` would find it elsewhere without a finger moving it.
    #[must_use]
    pub fn moving(&self, now: Duration) -> bool {
        match self.phase {
            Phase::Resting { .. } | Phase::Held { .. } => false,
            Phase::Settling { since, .. } => now.saturating_sub(since) < SETTLE,
        }
    }

    fn settle(&mut self, from: f32, to: f32, now: Duration) {
        self.phase = if (to - from).abs() < f32::EPSILON {
            Phase::Resting { at: to }
        } else {
            Phase::Settling {
                from,
                to,
                since: now,
            }
        };
    }

    /// The stop nearest `aim`: the list's far end is always one,
    /// so a list whose length is no multiple of the step still shows its last card whole.
    fn stop_near(&self, aim: f32) -> f32 {
        let aim = aim.clamp(0.0, self.max);
        match self.stops {
            Stops::Every(step) if step > 0.0 => {
                let stepped = ((aim / step).round() * step).min(self.max);
                if (self.max - aim).abs() < (stepped - aim).abs() {
                    self.max
                } else {
                    stepped
                }
            }
            Stops::Free | Stops::Every(_) => aim,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{REST, SETTLE, Scroll, Stops};

    const CARD: f32 = 336.0;
    /// Four cards and a bit: no multiple of the card.
    const MAX: f32 = 4.0 * CARD + 100.0;
    const FRAME: Duration = Duration::from_millis(33);
    /// When the finger came down: far from zero, so a sample that ignores the start shows.
    const DOWN: Duration = Duration::from_secs(3_600);

    fn shelf() -> Scroll {
        Scroll::new(MAX, Stops::Every(CARD))
    }

    /// `scroll` dragged by `steps`, a frame apart, from `DOWN`; returns when the last step landed.
    fn dragged(scroll: &mut Scroll, steps: &[f32]) -> Duration {
        scroll.press(DOWN);
        let mut now = DOWN;
        for &step in steps {
            now += FRAME;
            scroll.drag(step, now);
        }
        now
    }

    fn settled(scroll: &Scroll, released: Duration) -> f32 {
        scroll.offset(released + SETTLE)
    }

    #[test]
    fn a_held_list_follows_the_finger_one_to_one() {
        let mut scroll = shelf();
        let now = dragged(&mut scroll, &[-40.0, -60.0]);
        assert!((scroll.offset(now) - 100.0).abs() < f32::EPSILON);
    }

    #[test]
    fn a_list_never_scrolls_before_its_start() {
        let mut scroll = shelf();
        let now = dragged(&mut scroll, &[200.0]);
        assert!(scroll.offset(now).abs() < f32::EPSILON);
    }

    #[test]
    fn a_list_never_scrolls_past_its_end() {
        let mut scroll = shelf();
        let now = dragged(&mut scroll, &[-10_000.0]);
        assert!((scroll.offset(now) - MAX).abs() < f32::EPSILON);
    }

    #[test]
    fn a_slow_lift_settles_on_the_nearest_card() {
        let mut scroll = shelf();
        let moved = dragged(&mut scroll, &[-0.6 * CARD]);
        let lifted = moved + REST;
        scroll.release(lifted);
        assert!((settled(&scroll, lifted) - CARD).abs() < f32::EPSILON);
    }

    #[test]
    fn a_short_slow_drag_settles_back() {
        let mut scroll = shelf();
        let moved = dragged(&mut scroll, &[-0.3 * CARD]);
        let lifted = moved + REST;
        scroll.release(lifted);
        assert!(settled(&scroll, lifted).abs() < f32::EPSILON);
    }

    #[test]
    fn a_flick_carries_on_to_the_next_card() {
        let mut scroll = shelf();
        // 60 px a frame is about 1800 px/s: a flick, though it covers well under half a card.
        let lifted = dragged(&mut scroll, &[-60.0, -60.0]);
        scroll.release(lifted);
        assert!((settled(&scroll, lifted) - CARD).abs() < f32::EPSILON);
    }

    #[test]
    fn a_finger_that_stopped_before_the_lift_flings_nothing() {
        let mut scroll = shelf();
        let moved = dragged(&mut scroll, &[-60.0, -60.0]);
        scroll.release(moved + REST);
        assert!(settled(&scroll, moved + REST).abs() < f32::EPSILON);
    }

    #[test]
    fn the_far_end_is_a_stop_though_no_card_starts_there() {
        let mut scroll = shelf();
        let moved = dragged(&mut scroll, &[-(MAX - 20.0)]);
        scroll.release(moved + REST);
        assert!((settled(&scroll, moved + REST) - MAX).abs() < f32::EPSILON);
    }

    #[test]
    fn a_settle_moves_until_it_lands() {
        let mut scroll = shelf();
        let moved = dragged(&mut scroll, &[-0.6 * CARD]);
        scroll.release(moved);
        assert!(scroll.moving(moved + SETTLE / 2));
        assert!(!scroll.moving(moved + SETTLE));
    }

    #[test]
    fn a_press_catches_a_settling_list_where_it_is() {
        let mut scroll = shelf();
        let moved = dragged(&mut scroll, &[-0.6 * CARD]);
        let lifted = moved + REST;
        scroll.release(lifted);
        let caught = lifted + SETTLE / 3;
        let there = scroll.offset(caught);
        scroll.press(caught);
        assert!((scroll.offset(caught + SETTLE) - there).abs() < f32::EPSILON);
    }

    #[test]
    fn a_free_list_rests_where_the_finger_left_it() {
        let mut scroll = Scroll::new(1_000.0, Stops::Free);
        let moved = dragged(&mut scroll, &[-123.0]);
        scroll.release(moved + REST);
        assert!((scroll.offset(moved + REST) - 123.0).abs() < f32::EPSILON);
        assert!(!scroll.moving(moved + REST));
    }

    #[test]
    fn a_free_list_flung_coasts_on_but_stops_at_its_end() {
        let mut scroll = Scroll::new(500.0, Stops::Free);
        let lifted = dragged(&mut scroll, &[-100.0, -100.0, -100.0]);
        scroll.release(lifted);
        assert!((settled(&scroll, lifted) - 500.0).abs() < f32::EPSILON);
    }

    #[test]
    fn a_shorter_list_brings_a_list_past_its_new_end_back() {
        let mut scroll = shelf();
        scroll.scroll_to(MAX, DOWN);
        scroll.set_max(CARD, DOWN + SETTLE);
        assert!((scroll.offset(DOWN + SETTLE) - CARD).abs() < f32::EPSILON);
    }

    #[test]
    fn a_new_end_during_a_settle_leaves_the_list_where_it_is() {
        let mut scroll = shelf();
        scroll.scroll_to(3.0 * CARD, DOWN);
        let halfway = DOWN + SETTLE / 2;
        let there = scroll.offset(halfway);
        scroll.set_max(MAX + CARD, halfway);
        assert!(
            (scroll.offset(halfway) - there).abs() < 0.5,
            "the list must not jump: it was at {there}, then at {}",
            scroll.offset(halfway)
        );
    }

    #[test]
    fn scrolling_to_an_offset_settles_on_the_card_nearest_it() {
        let mut scroll = shelf();
        scroll.scroll_to(2.2 * CARD, DOWN);
        assert!((settled(&scroll, DOWN) - 2.0 * CARD).abs() < f32::EPSILON);
    }
}
