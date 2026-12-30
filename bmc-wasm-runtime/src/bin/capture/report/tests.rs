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

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::LazyLock;

use super::super::diff::Rendered;
use super::super::outcome::{
    Comparison, Counts, Drift, FrameResult, Outcome, PixelDiff, WidgetReport,
};
use super::{
    FrameView, ScenarioView, Shot, Tag, Tallies, WidgetView, comparison_href, data_uri,
    frame_number, render,
};

const PICTURE_SIZE: (u32, u32) = (4, 2);

/// For tests that do not look at the pictures.
static SOME_PICTURE: LazyLock<PathBuf> = LazyLock::new(|| {
    // Beside the test binary: a checkout with a target directory
    // of its own shares it with no other.
    let exe = std::env::current_exe().expect("the test binary has a path");
    let dir = exe.parent().expect("BUG: a file's path has a parent");
    let path = dir.join("some_picture.png");
    // Moved into place, as other tests may be reading it.
    let staging = tempfile::Builder::new()
        .suffix(".png")
        .tempfile_in(dir)
        .expect("the build directory is writable");
    save_picture(staging.path(), PICTURE_SIZE);
    staging
        .persist(&path)
        .expect("the build directory is writable");
    path
});

fn save_picture(path: &Path, (width, height): (u32, u32)) {
    image::RgbaImage::new(width, height)
        .save(path)
        .expect("a picture can be saved");
}

fn frame(rel: &str, outcome: Outcome) -> FrameResult {
    FrameResult {
        rel: rel.to_owned(),
        outcome,
    }
}

fn drift(percentage: f64) -> Drift {
    Drift {
        pixels: PixelDiff {
            count: 3,
            percentage,
        },
        baseline: SOME_PICTURE.clone(),
        current: SOME_PICTURE.clone(),
        diff: SOME_PICTURE.clone(),
    }
}

fn changed(percentage: f64) -> Outcome {
    Outcome::Changed(drift(percentage))
}

fn clock(frames: Vec<FrameResult>) -> WidgetReport {
    WidgetReport {
        workspace: Some("widgets".to_owned()),
        widget: "clock".to_owned(),
        comparison: Comparison::Frames(frames),
    }
}

fn view(frames: Vec<FrameResult>) -> WidgetView {
    WidgetView::new(&clock(frames), &[], Path::new("captures")).expect("its pictures can be read")
}

#[test]
fn a_tiny_difference_is_not_called_zero_percent() {
    let note = |percentage| {
        let rel = "bmc100/full/bmc100-full/frame_0000.png";
        let view = FrameView::new(&frame(rel, changed(percentage)));
        view.expect("its pictures can be read").note
    };
    assert_eq!(note(0.0), "3 px");
    assert_eq!(note(0.004), "3 px");
    assert_eq!(note(0.43), "3 px · 0.43 %");
}

#[test]
fn a_changed_frame_carries_its_three_pictures() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let picture = |name: &str, width| {
        let path = dir.path().join(name);
        save_picture(&path, (width, 1));
        path
    };
    let outcome = Outcome::Changed(Drift {
        baseline: picture("baseline.png", 1),
        current: picture("current.png", 2),
        diff: picture("diff.png", 3),
        ..drift(0.1)
    });
    let view = FrameView::new(&frame("frame_0000.png", outcome)).expect("its pictures exist");

    let images: Vec<_> = view
        .images
        .iter()
        .map(|image| (image.shot.to_string(), image.width, image.uri.clone()))
        .collect();
    let expected = [
        ("Baseline", 1, "baseline.png"),
        ("Current", 2, "current.png"),
        ("Diff", 3, "diff.png"),
    ]
    .map(|(shot, width, name)| {
        let png = std::fs::read(dir.path().join(name)).expect("it was written");
        (shot.to_owned(), width, data_uri("image/png", &png))
    });
    assert_eq!(images, expected);
}

#[test]
fn a_picture_that_cannot_be_read_is_an_error_naming_it() {
    let outcome = Outcome::New {
        current: PathBuf::from("/nonexistent/current.png"),
    };
    let error = FrameView::new(&frame("frame_0000.png", outcome))
        .err()
        .expect("there is no such file");
    assert!(error.to_string().contains("/nonexistent/current.png"));
}

/// A selector the script passes to `call`, and the tag it expects to find, if it says.
fn lookups<'a>(script: &'a str, call: &str) -> Vec<(&'a str, Option<String>)> {
    script
        .lines()
        .filter_map(|line| {
            let mut parts = line.split_once(call)?.1.split('\'').skip(1);
            let selector = parts.next()?;
            let tag = parts
                .next()
                .and_then(|rest| rest.split_once("HTML")?.1.split_once("Element"))
                .filter(|(kind, _)| !kind.is_empty())
                .map(|(kind, _)| match kind {
                    "Anchor" => "a".to_owned(),
                    _ => kind.to_lowercase(),
                });
            Some((selector, tag))
        })
        .collect()
}

/// Whether an element, written `tag attributes`, is one the selector finds.
/// It knows the kinds of selector the script uses, and panics at others.
fn is_found(element: &str, selector: &str) -> bool {
    let tag = element.split_whitespace().next();
    if let Some(class) = selector.strip_prefix('.') {
        let classes = element.split("class=\"").nth(1).unwrap_or_default();
        let classes = classes.split('"').next().unwrap_or_default();
        return classes.split_whitespace().any(|one| one == class);
    }
    if let Some(id) = selector.strip_prefix('#') {
        return element.contains(&format!("id=\"{id}\""));
    }
    if let Some((of, attribute)) = selector.split_once('[') {
        let attribute = attribute.replace("^=", "=");
        return tag == Some(of) && element.contains(attribute.trim_end_matches("\"]"));
    }
    assert!(
        selector.chars().all(char::is_alphanumeric),
        "this test cannot tell what {selector} finds"
    );
    tag == Some(selector)
}

/// One it lacks, or of another kind, throws as the page loads and leaves it dead.
#[test]
fn the_page_has_every_element_its_script_looks_up() {
    let script = include_str!("../../../../templates/report/page.js");
    let report = clock(vec![frame(
        "bmc100/full/qualifying/frame_0000.png",
        changed(0.1),
    )]);
    let html = render(
        &[report],
        &rendered_clock_media(),
        Path::new("captures"),
        None,
    )
    .expect("it renders");
    let (page, _) = html.split_once("<script>").expect("it has a script");
    let elements: Vec<_> = page
        .split('<')
        .filter_map(|rest| rest.split('>').next())
        .collect();

    for call in ["findIn(", "querySelectorAll(", "closest("] {
        let lookups = lookups(script, call);
        assert!(!lookups.is_empty(), "the script has no {call}");
        for (selector, tag) in lookups {
            let mut found = elements.iter().filter(|element| {
                is_found(element, selector) && tag.as_ref().is_none_or(|tag| is_found(element, tag))
            });
            assert!(
                found.next().is_some(),
                "the page has no {selector} that is a {tag:?}"
            );
        }
    }
    // Which the script tells in other places than it looks them up.
    for (selector, tag) in [
        (".comparison", "a"),
        (".frame", "button"),
        (".widget", "details"),
    ] {
        let mut found = elements
            .iter()
            .filter(|element| is_found(element, selector));
        assert!(
            found.all(|element| is_found(element, tag)),
            "a {selector} is no {tag}"
        );
    }
}

/// On what the report embeds, so it takes Node.
#[test]
fn the_script_passes_its_own_tests() {
    let output = Command::new("node")
        .arg("--test")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/templates/report/page.test.js"
        ))
        .output()
        .expect("Node runs");
    assert!(
        output.status.success(),
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
}

#[test]
fn matching_frames_are_no_filter_as_none_are_listed() {
    let tallies = Tallies::of_reports(&[clock(vec![
        frame("a/b/c/frame_0000.png", Outcome::Matching),
        frame("a/b/c/frame_0001.png", changed(0.1)),
    ])]);
    let filters: Vec<_> = tallies.filters().map(|tally| tally.tag.class()).collect();
    assert_eq!(filters, ["changed"]);
}

/// Without them, a link into the page lands short of its target.
#[test]
fn the_page_says_how_large_its_pictures_are() {
    let report = clock(vec![frame("a/b/c/frame_0000.png", changed(0.1))]);
    let html = render(&[report], &[], Path::new(""), None).expect("it renders");
    let (width, height) = PICTURE_SIZE;
    let size = format!("--width: {width}; --height: {height}");
    assert_eq!(html.matches(&size).count(), 3);
}

#[test]
fn the_script_knows_every_shot_and_tag() {
    let script = include_str!("../../../../templates/report/page.js");
    let (_, after) = script.split_once("const SHOTS").expect("it lists them");
    let shots = after.lines().next().unwrap_or_default();
    for (shot, _) in Shot::of(&changed(0.1)) {
        assert!(shots.contains(&format!("'{shot}'")), "{shot} in {shots}");
    }

    let (_, after) = script.split_once("const STATUSES").expect("it lists them");
    let statuses = after.lines().next().unwrap_or_default();
    let tags = Counts::default()
        .by_status()
        .map(|(status, _)| Tag::Frames(status))
        .into_iter()
        .chain([Tag::NoBaseline]);
    for class in tags.map(Tag::class) {
        assert!(
            statuses.contains(&format!("'{class}'")),
            "{class} in {statuses}"
        );
    }
}

#[test]
fn a_widget_diffed_outside_a_workspace_gets_no_empty_tooltip() {
    let standalone = WidgetReport {
        workspace: None,
        widget: "weather".to_owned(),
        comparison: Comparison::NoBaseline,
    };
    let html = render(&[standalone], &[], Path::new("captures"), None).expect("it renders");
    assert!(
        !html.contains("title=\"\""),
        "the minimap titles a standalone widget with an empty workspace"
    );
}

#[test]
fn a_widget_without_a_baseline_is_not_counted_as_a_frame() {
    let without = WidgetReport {
        workspace: None,
        widget: "weather".to_owned(),
        comparison: Comparison::NoBaseline,
    };
    let with = clock(vec![frame("a/b/c/frame_0000.png", Outcome::Matching)]);
    assert_eq!(Tallies::of_reports(&[with, without]).frames(), 1);
}

/// Both differ, by as much, so only the word tells which fails the run.
#[test]
fn a_frame_says_whether_its_difference_is_tolerated() {
    let report = clock(vec![
        frame("a/b/c/frame_0000.png", changed(0.1)),
        frame("a/b/c/frame_0001.png", Outcome::Tolerated(drift(0.1))),
    ]);
    let html = render(&[report], &[], Path::new(""), None).expect("it renders");
    let words: Vec<_> = html
        .split("<button type=\"button\" class=\"frame")
        .skip(1)
        .filter_map(|rest| rest.split("class=\"verdict\">").nth(1)?.split('<').next())
        .collect();
    assert_eq!(words, ["changed", "tolerated"]);
}

#[test]
fn failing_scenarios_come_before_passing_ones() {
    let widget = view(vec![
        frame("bfm100/full/night/frame_0000.png", Outcome::Matching),
        frame("bmc100/full/day/frame_0000.png", changed(0.1)),
    ]);
    let names: Vec<_> = widget.scenarios.iter().map(ScenarioView::name).collect();
    assert_eq!(names, ["bmc100 full day", "bfm100 full night"]);
}

#[test]
fn matching_frames_are_counted_and_not_listed() {
    let widget = view(vec![
        frame("bmc100/full/day/frame_0000.png", Outcome::Matching),
        frame("bmc100/full/day/frame_0001.png", changed(0.1)),
    ]);
    let [scenario] = widget.scenarios.as_slice() else {
        panic!("one dataset on one target is one scenario");
    };
    let listed: Vec<_> = scenario.frames.iter().map(|f| f.number.as_str()).collect();
    assert_eq!(listed, ["1"]);
    assert_eq!(scenario.tallies.summary(), "1/2");
}

/// The diff lists new frames after all the others.
#[test]
fn a_new_frame_takes_its_place_in_the_run() {
    let widget = view(vec![
        frame("bmc100/full/day/frame_0002.png", changed(0.1)),
        frame(
            "bmc100/full/day/frame_0001.png",
            Outcome::New {
                current: SOME_PICTURE.clone(),
            },
        ),
    ]);
    let frames = &widget.scenarios[0].frames;
    let numbers: Vec<_> = frames.iter().map(|f| f.number.as_str()).collect();
    assert_eq!(numbers, ["1", "2"]);
}

#[test]
fn a_dataset_named_after_its_target_is_not_repeated() {
    let rel = "bmc100/full/bmc100-full/frame_0.png";
    let widget = view(vec![frame(rel, Outcome::Matching)]);
    assert_eq!(widget.scenarios[0].name(), "bmc100 full");
}

#[test]
fn a_frame_of_another_name_keeps_it() {
    assert_eq!(frame_number("a/b/c/frame_0012.png"), "12");
    assert_eq!(frame_number("a/b/c/splash.png"), "splash");
}

#[test]
fn failing_widgets_come_first_and_a_missing_baseline_is_a_failure() {
    let rel = "bmc100/full/day/frame_0000.png";
    let passing = clock(vec![frame(rel, Outcome::Matching)]);
    let without = WidgetReport {
        workspace: None,
        widget: "weather".to_owned(),
        comparison: Comparison::NoBaseline,
    };
    let html = render(&[passing, without], &[], Path::new(""), None).expect("it renders");
    let place = |id: &str| html.find(&format!("id=\"{id}\"")).expect("it is listed");
    assert!(place("weather") < place("widgets.clock"));
    assert!(html.contains("<title>1 failed"));
}

fn rendered_clock_media() -> [Rendered; 1] {
    [Rendered {
        widget: "clock".to_owned(),
        group: PathBuf::from("bmc100/full/qualifying"),
        path: PathBuf::from("captures/clock/comparison/bmc100-full/qualifying.mp4"),
    }]
}

fn href(widget: &str, group: &str, report_dir: &str) -> Option<String> {
    let media = rendered_clock_media();
    comparison_href(&media, widget, Path::new(group), Path::new(report_dir))
}

#[test]
fn a_report_beside_the_captures_links_their_media() {
    assert_eq!(
        href("clock", "bmc100/full/qualifying", "captures").as_deref(),
        Some("clock/comparison/bmc100-full/qualifying.mp4"),
    );
}

#[test]
fn a_report_written_outside_the_captures_links_nothing() {
    assert_eq!(
        href("clock", "bmc100/full/qualifying", "/elsewhere"),
        None,
        "a link the reader cannot follow is worse than no link",
    );
}

#[test]
fn media_is_offered_only_where_it_was_rendered_from() {
    assert_eq!(href("calendar", "bmc100/full/qualifying", "captures"), None);
    assert_eq!(href("clock", "bmc100/full/practice", "captures"), None);
}
