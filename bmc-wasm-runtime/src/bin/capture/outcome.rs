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

//! What comparing captures against their baselines came to.

use std::fmt;
use std::path::PathBuf;

/// How much of a frame changed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PixelDiff {
    pub count: usize,
    pub percentage: f64,
}

/// A frame that differs from its baseline.
pub struct Drift {
    pub pixels: PixelDiff,
    pub baseline: PathBuf,
    pub current: PathBuf,
    pub diff: PathBuf,
}

/// What one frame came to.
pub enum Outcome {
    Changed(Drift),
    Missing {
        baseline: PathBuf,
    },
    New {
        current: PathBuf,
    },
    /// Differs, but by no more pixels than the budget.
    Tolerated(Drift),
    Matching,
}

impl Outcome {
    pub fn status(&self) -> Status {
        match self {
            Self::Changed(_) => Status::Changed,
            Self::Missing { .. } => Status::Missing,
            Self::New { .. } => Status::New,
            Self::Tolerated(_) => Status::Tolerated,
            Self::Matching => Status::Matching,
        }
    }

    pub fn drift(&self) -> Option<&Drift> {
        match self {
            Self::Changed(drift) | Self::Tolerated(drift) => Some(drift),
            Self::Missing { .. } | Self::New { .. } | Self::Matching => None,
        }
    }
}

/// An [`Outcome`] without what it carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Changed,
    Missing,
    New,
    Tolerated,
    Matching,
}

impl Status {
    pub fn is_failure(self) -> bool {
        match self {
            Self::Changed | Self::Missing | Self::New => true,
            Self::Tolerated | Self::Matching => false,
        }
    }
}

impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Changed => "changed",
            Self::Missing => "missing",
            Self::New => "new",
            Self::Tolerated => "tolerated",
            Self::Matching => "matching",
        })
    }
}

pub struct FrameResult {
    /// The frame's path among the captures.
    pub rel: String,
    pub outcome: Outcome,
}

/// How many frames have each [`Status`].
#[derive(Clone, Copy, Default)]
pub struct Counts {
    changed: usize,
    missing: usize,
    new: usize,
    tolerated: usize,
    matching: usize,
}

impl Counts {
    pub fn of(self, status: Status) -> usize {
        match status {
            Status::Changed => self.changed,
            Status::Missing => self.missing,
            Status::New => self.new,
            Status::Tolerated => self.tolerated,
            Status::Matching => self.matching,
        }
    }

    fn count_mut(&mut self, status: Status) -> &mut usize {
        match status {
            Status::Changed => &mut self.changed,
            Status::Missing => &mut self.missing,
            Status::New => &mut self.new,
            Status::Tolerated => &mut self.tolerated,
            Status::Matching => &mut self.matching,
        }
    }

    /// Every status with its count, the gravest first.
    /// Destructured rather than listed by hand, so a status
    /// left out fails to compile instead of going uncounted.
    pub fn by_status(self) -> [(Status, usize); 5] {
        let Self {
            changed,
            missing,
            new,
            tolerated,
            matching,
        } = self;
        [
            (Status::Changed, changed),
            (Status::Missing, missing),
            (Status::New, new),
            (Status::Tolerated, tolerated),
            (Status::Matching, matching),
        ]
    }

    /// The statuses some frame has, the gravest first.
    pub fn present(self) -> impl Iterator<Item = (Status, usize)> {
        self.by_status().into_iter().filter(|(_, count)| *count > 0)
    }

    pub fn total(self) -> usize {
        self.by_status().iter().map(|(_, count)| count).sum()
    }

    pub fn failures(self) -> usize {
        self.present()
            .filter(|(status, _)| status.is_failure())
            .map(|(_, count)| count)
            .sum()
    }
}

impl<'a> FromIterator<&'a FrameResult> for Counts {
    fn from_iter<I: IntoIterator<Item = &'a FrameResult>>(frames: I) -> Self {
        let mut counts = Self::default();
        for frame in frames {
            *counts.count_mut(frame.outcome.status()) += 1;
        }
        counts
    }
}

pub enum Comparison {
    NoBaseline,
    Frames(Vec<FrameResult>),
}

pub struct WidgetReport {
    /// Last path component of the widget's workspace dir, e.g. `examples`,
    /// `widgets-wasm`. `None` when produced by a standalone `diff` invocation
    /// that has no workspace context.
    pub workspace: Option<String>,
    pub widget: String,
    pub comparison: Comparison,
}

impl WidgetReport {
    pub fn frames(&self) -> &[FrameResult] {
        match &self.comparison {
            Comparison::NoBaseline => &[],
            Comparison::Frames(frames) => frames,
        }
    }

    pub fn counts(&self) -> Counts {
        self.frames().iter().collect()
    }

    pub fn has_failures(&self) -> bool {
        match self.comparison {
            Comparison::NoBaseline => true,
            Comparison::Frames(_) => self.counts().failures() > 0,
        }
    }
}
