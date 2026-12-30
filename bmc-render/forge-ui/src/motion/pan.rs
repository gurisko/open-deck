//! A finger on a scrolling area, told apart as a tap or a drag along one axis.

/// How far a finger may move and still tap, as the keyboard's field and Android's touch slop allow.
pub const TAP_SLOP: f32 = 8.0;

/// The axis a drag moves along.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    Horizontal,
    Vertical,
}

/// What one frame's finger did.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PanEvent {
    /// No finger, and none lifted.
    Idle,
    /// A finger came down here.
    Down { at: (f32, f32) },
    /// The finger is still within the tap slop, or held still.
    Resting,
    /// The finger moved this far along `axis` since the last frame.
    /// The frame that first leaves the slop carries all the way from where it came down.
    Drag { axis: Axis, by: f32 },
    /// The finger lifted within the slop of where it came down.
    Tap { at: (f32, f32) },
    /// The finger lifted after dragging along `axis`.
    Lift { axis: Axis },
}

/// A finger on one touch area that lies over a whole scrolling area,
/// which the caller reads each frame and hands over as where the finger is, or `None`.
///
/// The area lies over its content rather than under it, so it keeps taking the finger
/// while the content moves; a tap is the caller's to place by its position.
/// The first move past [`TAP_SLOP`] decides the axis, and it holds until the lift,
/// so a sideways shelf and the upright list it sits in each take only their own drags.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pan {
    finger: Option<Finger>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Finger {
    down: (f32, f32),
    last: (f32, f32),
    axis: Option<Axis>,
}

impl Pan {
    /// Where the finger came down, while it is down.
    #[must_use]
    pub fn down_at(&self) -> Option<(f32, f32)> {
        self.finger.map(|finger| finger.down)
    }

    /// Takes where the finger is this frame, `None` once it lifted.
    pub fn frame(&mut self, finger: Option<(f32, f32)>) -> PanEvent {
        match (self.finger, finger) {
            (None, None) => PanEvent::Idle,
            (None, Some(at)) => {
                self.finger = Some(Finger {
                    down: at,
                    last: at,
                    axis: None,
                });
                PanEvent::Down { at }
            }
            (Some(held), None) => {
                self.finger = None;
                match held.axis {
                    Some(axis) => PanEvent::Lift { axis },
                    None => PanEvent::Tap { at: held.down },
                }
            }
            (Some(held), Some(at)) => {
                let (event, axis) = held.moved_to(at);
                self.finger = Some(Finger {
                    last: at,
                    axis,
                    ..held
                });
                event
            }
        }
    }
}

impl Finger {
    fn moved_to(self, at: (f32, f32)) -> (PanEvent, Option<Axis>) {
        let along = |axis, (x, y): (f32, f32)| match axis {
            Axis::Horizontal => x,
            Axis::Vertical => y,
        };
        if let Some(axis) = self.axis {
            let by = along(axis, at) - along(axis, self.last);
            return (Self::drag(axis, by), Some(axis));
        }
        let (dx, dy) = (at.0 - self.down.0, at.1 - self.down.1);
        if dx.hypot(dy) <= TAP_SLOP {
            return (PanEvent::Resting, None);
        }
        let axis = if dx.abs() >= dy.abs() {
            Axis::Horizontal
        } else {
            Axis::Vertical
        };
        let by = along(axis, at) - along(axis, self.down);
        (PanEvent::Drag { axis, by }, Some(axis))
    }

    fn drag(axis: Axis, by: f32) -> PanEvent {
        if by == 0.0 {
            PanEvent::Resting
        } else {
            PanEvent::Drag { axis, by }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Axis, Pan, PanEvent, TAP_SLOP};

    fn run(path: &[Option<(f32, f32)>]) -> Vec<PanEvent> {
        let mut pan = Pan::default();
        path.iter().map(|&finger| pan.frame(finger)).collect()
    }

    #[test]
    fn a_lift_within_the_slop_taps_where_the_finger_came_down() {
        let events = run(&[Some((100.0, 50.0)), Some((103.0, 52.0)), None]);
        assert_eq!(events.last(), Some(&PanEvent::Tap { at: (100.0, 50.0) }));
    }

    #[test]
    fn a_move_within_the_slop_drags_nothing() {
        let events = run(&[Some((100.0, 50.0)), Some((100.0 + TAP_SLOP, 50.0))]);
        assert_eq!(events.last(), Some(&PanEvent::Resting));
    }

    #[test]
    fn leaving_the_slop_drags_all_the_way_from_the_touch() {
        let events = run(&[Some((100.0, 50.0)), Some((70.0, 55.0))]);
        assert_eq!(
            events.last(),
            Some(&PanEvent::Drag {
                axis: Axis::Horizontal,
                by: -30.0
            })
        );
    }

    #[test]
    fn a_mostly_upright_move_drags_upright() {
        let events = run(&[Some((100.0, 50.0)), Some((105.0, 90.0))]);
        assert!(matches!(
            events.last(),
            Some(PanEvent::Drag {
                axis: Axis::Vertical,
                ..
            })
        ));
    }

    #[test]
    fn the_axis_holds_until_the_lift() {
        let events = run(&[Some((100.0, 50.0)), Some((70.0, 50.0)), Some((70.0, 150.0))]);
        assert_eq!(events.last(), Some(&PanEvent::Resting));
    }

    #[test]
    fn a_lift_after_a_drag_never_taps() {
        let events = run(&[
            Some((100.0, 50.0)),
            Some((70.0, 50.0)),
            Some((100.0, 50.0)),
            None,
        ]);
        assert_eq!(
            events.last(),
            Some(&PanEvent::Lift {
                axis: Axis::Horizontal
            })
        );
    }
}
