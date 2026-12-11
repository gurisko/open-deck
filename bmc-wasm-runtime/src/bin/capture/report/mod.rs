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

//! The HTML report of a `verify` run:
//! one self-contained page, worst results first.

#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;
use std::slice;

use anyhow::{Context as _, Result};
use askama::Template;
use base64::Engine;

use super::diff::{Rendered, frame_group};
use super::outcome::{Comparison, Counts, Drift, FrameResult, Outcome, Status, WidgetReport};

// ── View models ─────────────────────────────────────────────────────

#[derive(Template)]
#[template(path = "report/page.html")]
struct Page<'a> {
    styles: &'static str,
    script: &'static str,
    headline: String,
    favicon: String,
    tallies: Tallies,
    widgets: Vec<WidgetView>,
    /// Absent when no capture ran in this process.
    renderer: Option<&'a str>,
}

#[derive(Template)]
#[template(path = "report/favicon.svg")]
struct Favicon {
    failed: bool,
}

impl Favicon {
    fn data_uri(failed: bool) -> Result<String> {
        let svg = Self { failed }
            .render()
            .context("failed to render the report's icon")?;
        Ok(data_uri("image/svg+xml", svg.as_bytes()))
    }
}

struct WidgetView {
    id: String,
    workspace: Option<String>,
    name: String,
    no_baseline: bool,
    tallies: Tallies,
    /// The failing ones first.
    scenarios: Vec<ScenarioView>,
}

impl WidgetView {
    fn new(report: &WidgetReport, rendered: &[Rendered], report_dir: &Path) -> Result<Self> {
        let id = match &report.workspace {
            Some(workspace) => format!("{workspace}.{}", report.widget),
            None => report.widget.clone(),
        };

        let mut groups: BTreeMap<&Path, Vec<&FrameResult>> = BTreeMap::new();
        for frame in report.frames() {
            let group = frame_group(&frame.rel).unwrap_or(Path::new(""));
            groups.entry(group).or_default().push(frame);
        }
        let mut scenarios: Vec<ScenarioView> = groups
            .into_iter()
            .map(|(group, frames)| {
                let comparison = comparison_href(rendered, &report.widget, group, report_dir);
                ScenarioView::new(&id, group, frames, comparison)
            })
            .collect::<Result<_>>()?;
        scenarios.sort_by_key(|scenario| !scenario.tallies.any_failed());

        Ok(Self {
            id,
            workspace: report.workspace.clone(),
            name: report.widget.clone(),
            no_baseline: matches!(report.comparison, Comparison::NoBaseline),
            tallies: Tallies::of_reports(slice::from_ref(report)),
            scenarios,
        })
    }
}

/// One dataset on one target.
struct ScenarioView {
    id: String,
    target: String,
    /// Absent when it says no more
    /// than the target does.
    dataset: Option<String>,
    tallies: Tallies,
    comparison: Option<String>,
    /// Those that do not match,
    /// in the order they were captured.
    frames: Vec<FrameView>,
}

impl ScenarioView {
    fn new(
        widget_id: &str,
        group: &Path,
        mut frames: Vec<&FrameResult>,
        comparison: Option<String>,
    ) -> Result<Self> {
        frames.sort_by_key(|frame| &frame.rel);
        let path = group.to_string_lossy();
        let (target, dataset) = match path.split('/').collect::<Vec<_>>().as_slice() {
            [platform, viewport, dataset] => (
                format!("{platform} {viewport}"),
                (*dataset != format!("{platform}-{viewport}")).then(|| (*dataset).to_owned()),
            ),
            _ => (path.clone().into_owned(), None),
        };
        Ok(Self {
            id: format!("{widget_id}.{}", path.replace('/', ".")),
            target,
            dataset,
            tallies: Tallies::of_frames(frames.iter().copied().collect()),
            comparison,
            frames: frames
                .into_iter()
                .filter(|frame| frame.outcome.status() != Status::Matching)
                .map(FrameView::new)
                .collect::<Result<_>>()?,
        })
    }

    fn name(&self) -> String {
        match &self.dataset {
            Some(dataset) => format!("{} {dataset}", self.target),
            None => self.target.clone(),
        }
    }
}

struct FrameView {
    rel: String,
    number: String,
    status: Status,
    /// How much of it changed, if it did.
    note: String,
    images: Vec<ImageView>,
}

impl FrameView {
    fn new(frame: &FrameResult) -> Result<Self> {
        let note = match frame.outcome.drift() {
            Some(Drift { pixels, .. }) if pixels.percentage >= 0.01 => {
                format!("{} px · {:.2} %", pixels.count, pixels.percentage)
            }
            Some(Drift { pixels, .. }) => format!("{} px", pixels.count),
            None => String::new(),
        };
        Ok(Self {
            rel: frame.rel.clone(),
            number: frame_number(&frame.rel),
            status: frame.outcome.status(),
            note,
            images: Shot::of(&frame.outcome)
                .into_iter()
                .map(|(shot, file)| ImageView::read(shot, file))
                .collect::<Result<_>>()?,
        })
    }
}

struct ImageView {
    shot: Shot,
    uri: String,
    width: u32,
    height: u32,
}

impl ImageView {
    fn read(shot: Shot, file: &Path) -> Result<Self> {
        let failure = || format!("failed to read the picture {}", file.display());
        let png = std::fs::read(file).with_context(failure)?;
        let (width, height) = image::image_dimensions(file).with_context(failure)?;
        Ok(Self {
            shot,
            uri: data_uri("image/png", &png),
            width,
            height,
        })
    }
}

/// Which picture of a frame.
#[derive(Clone, Copy)]
enum Shot {
    Baseline,
    Current,
    Diff,
}

impl Shot {
    fn of(outcome: &Outcome) -> Vec<(Self, &Path)> {
        match outcome {
            Outcome::Changed(drift) | Outcome::Tolerated(drift) => vec![
                (Self::Baseline, drift.baseline.as_path()),
                (Self::Current, drift.current.as_path()),
                (Self::Diff, drift.diff.as_path()),
            ],
            Outcome::Missing { baseline } => vec![(Self::Baseline, baseline.as_path())],
            Outcome::New { current } => vec![(Self::Current, current.as_path())],
            Outcome::Matching => Vec::new(),
        }
    }
}

impl fmt::Display for Shot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Baseline => "Baseline",
            Self::Current => "Current",
            Self::Diff => "Diff",
        })
    }
}

/// `5` for `…/frame_0005.png`, and the whole stem of a name of another shape.
fn frame_number(rel: &str) -> String {
    let stem = Path::new(rel)
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy();
    stem.strip_prefix("frame_")
        .and_then(|digits| digits.parse::<usize>().ok())
        .map_or_else(|| stem.into_owned(), |number| number.to_string())
}

fn data_uri(mime: &str, data: &[u8]) -> String {
    let b64 = base64::engine::general_purpose::STANDARD.encode(data);
    format!("data:{mime};base64,{b64}")
}

/// The media rendered of a scenario, if a report
/// at `report_dir` can reach it by relative path.
///
/// A report written outside the capture tree can reach
/// none of it, and says nothing rather than point
/// at files the reader does not have.
fn comparison_href(
    rendered: &[Rendered],
    widget: &str,
    group: &Path,
    report_dir: &Path,
) -> Option<String> {
    let media = rendered
        .iter()
        .find(|media| media.widget == widget && media.group == group)?;
    let href = media.path.strip_prefix(report_dir).ok()?;
    Some(href.to_string_lossy().into_owned())
}

// ── Tallies ─────────────────────────────────────────────────────────

/// What can be counted, coloured and filtered by.
#[derive(Clone, Copy)]
enum Tag {
    NoBaseline,
    Frames(Status),
}

impl Tag {
    fn is_failure(self) -> bool {
        match self {
            Self::NoBaseline => true,
            Self::Frames(status) => status.is_failure(),
        }
    }

    fn class(self) -> String {
        self.to_string().replace(' ', "-")
    }
}

impl fmt::Display for Tag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoBaseline => f.write_str("no baseline"),
            Self::Frames(status) => status.fmt(f),
        }
    }
}

struct Tally {
    tag: Tag,
    count: usize,
}

impl fmt::Display for Tally {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.tag {
            Tag::NoBaseline => self.tag.fmt(f),
            Tag::Frames(status) => write!(f, "{} {status}", self.count),
        }
    }
}

/// Only what there is any of, the gravest first.
struct Tallies(Vec<Tally>);

impl Tallies {
    fn of_frames(counts: Counts) -> Self {
        let tallies = counts.present().map(|(status, count)| Tally {
            tag: Tag::Frames(status),
            count,
        });
        Self(tallies.collect())
    }

    fn of_reports(reports: &[WidgetReport]) -> Self {
        let frames = reports.iter().flat_map(WidgetReport::frames);
        let mut tallies = Self::of_frames(frames.collect());
        let no_baseline = reports
            .iter()
            .filter(|report| matches!(report.comparison, Comparison::NoBaseline))
            .count();
        if no_baseline > 0 {
            let tally = Tally {
                tag: Tag::NoBaseline,
                count: no_baseline,
            };
            tallies.0.insert(0, tally);
        }
        tallies
    }

    fn iter(&self) -> slice::Iter<'_, Tally> {
        self.0.iter()
    }

    /// Those that filtering by shows anything of:
    /// the frames that match are not listed.
    fn filters(&self) -> impl Iterator<Item = &Tally> {
        self.iter()
            .filter(|tally| !matches!(tally.tag, Tag::Frames(Status::Matching)))
    }

    fn frames(&self) -> usize {
        self.iter()
            .filter(|tally| matches!(tally.tag, Tag::Frames(_)))
            .map(|tally| tally.count)
            .sum()
    }

    fn failures(&self) -> usize {
        self.iter()
            .filter(|tally| tally.tag.is_failure())
            .map(|tally| tally.count)
            .sum()
    }

    fn any_failed(&self) -> bool {
        self.failures() > 0
    }

    fn classes(&self) -> String {
        let classes: Vec<_> = self.iter().map(|tally| tally.tag.class()).collect();
        classes.join(" ")
    }

    /// `78/104` failed, or the `104` that all pass.
    fn summary(&self) -> String {
        match self.failures() {
            0 => self.frames().to_string(),
            failures => format!("{failures}/{}", self.frames()),
        }
    }
}

// ── Rendering ───────────────────────────────────────────────────────

fn render(
    reports: &[WidgetReport],
    rendered: &[Rendered],
    report_dir: &Path,
    renderer: Option<&str>,
) -> Result<String> {
    let mut widgets: Vec<WidgetView> = reports
        .iter()
        .map(|report| WidgetView::new(report, rendered, report_dir))
        .collect::<Result<_>>()?;
    widgets.sort_by_key(|widget| !widget.tallies.any_failed());

    let tallies = Tallies::of_reports(reports);
    let page = Page {
        styles: include_str!("../../../../templates/report/page.css"),
        script: include_str!("../../../../templates/report/page.js"),
        headline: match tallies.failures() {
            0 => "All match".to_owned(),
            failures => format!("{failures} failed"),
        },
        favicon: Favicon::data_uri(tallies.any_failed())?,
        tallies,
        widgets,
        renderer,
    };
    page.render().context("failed to render HTML report")
}

pub fn generate_html_report(
    reports: &[WidgetReport],
    rendered: &[Rendered],
    output: &Path,
) -> Result<()> {
    let report_dir = output.parent().unwrap_or(Path::new(""));
    let html = render(reports, rendered, report_dir, super::run::renderer())?;

    std::fs::create_dir_all(report_dir)?;
    // Write through a sibling and rename: the report's existence is taken as proof
    // that a verdict was reached, so one truncated by a full disk would be read
    // as a visual regression rather than the failure it is.
    let staging = output.with_extension("html.part");
    std::fs::write(&staging, html)
        .with_context(|| format!("failed to write report to {}", staging.display()))?;
    std::fs::rename(&staging, output)
        .with_context(|| format!("failed to move report into {}", output.display()))?;

    let abs_path = std::fs::canonicalize(output).unwrap_or_else(|_| output.to_owned());
    eprintln!("\nHTML report: {}", abs_path.display());
    Ok(())
}
