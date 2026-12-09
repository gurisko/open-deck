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

//! The Big Chart screen: one thin layout per design size.
//! The Deck's chart canvas bleeds to the frame edges — its gutters
//! carry the margins — while the header lines sit in a padded block above it;
//! BMM101's sits inside the padding.

use bmc_wasm_sdk::figure::Affixed;
use bmc_wasm_sdk::types::SiPrefix;
use bmc_wasm_sdk::*;

use crate::model::{PayoutKind, PoolData, SizeBucket};
use crate::screens::parts::{self, TitleSize, color, font, space};
use crate::screens::plot::{self, ChartSpec, DECK_TICKS, TickSpec};

/// Everything the Big Chart screen shows.
#[derive(Clone, Debug)]
pub struct BigChartViewData {
    pub bucket: SizeBucket,
    /// The viewport in pixels; the chart fills it minus header and padding.
    pub width: f32,
    pub height: f32,
    pub account: Option<String>,
    /// Where the placeholder state sends the operator to bind an account.
    pub bind_hint: parts::BindHint,
    pub worker_states: bool,
    pub data: PoolData,
}

/// The header line's height in every frame's vertical budget.
const HEADER_H: f32 = 40.0;

/// The Fullscreen frame's x-label band and payout icon size.
const FULL_X_BAND: f32 = 40.0;
const FULL_MARKER: f32 = 36.0;

/// BMM101's hero-line box: Figma's line box for its text.
const BMM101_HERO_H: f32 = 26.0;

/// Glyph counts the loading bars stand in for, one per line's own strings.
mod chars {
    /// "5m HR: 349,8 PH/s"
    pub const HERO_PAIR: f32 = 17.0;
    /// "Active Workers: 2 495"
    pub const WORKERS_PAIR: f32 = 21.0;
    /// "500,0 PH/s"
    pub const COMPACT_HERO: f32 = 10.0;
    /// "500,0 PH/s · 2 495 Workers"
    pub const COMPACT_FULL: f32 = 26.0;
}

/// The Big Chart screen for one widget viewport.
#[must_use]
pub fn big_chart_view(intl: &Intl, view: &BigChartViewData) -> Node {
    if view.account.is_none() {
        return state_frame(
            intl,
            view.bucket,
            None,
            parts::unbound_body(intl, view.bucket, view.width, &view.bind_hint),
        );
    }
    if view.data.access_denied {
        // The account joins the header where the normal layouts show it.
        let account = match view.bucket {
            SizeBucket::Small | SizeBucket::Medium => None,
            SizeBucket::Large | SizeBucket::Full | SizeBucket::Bmm101 => view.account.as_deref(),
        };
        return state_frame(
            intl,
            view.bucket,
            account,
            parts::denied_body(intl, view.bucket, view.width),
        );
    }
    match view.bucket {
        SizeBucket::Small => small(intl, view),
        SizeBucket::Medium => medium(intl, view),
        SizeBucket::Large => large(intl, view),
        SizeBucket::Full => full(intl, view),
        SizeBucket::Bmm101 => bmm101(intl, view),
    }
}

fn header(intl: &Intl, account: Option<&str>) -> Node {
    row(
        props!(height: HEADER_H, cross_align: CrossAlign::Center),
        [parts::header_left(intl, account, TitleSize::DECK)],
    )
}

/// A state's body under its frame's header.
fn state_frame(intl: &Intl, bucket: SizeBucket, account: Option<&str>, body: Node) -> Node {
    if bucket == SizeBucket::Bmm101 {
        return parts::bmm101_frame(intl, account, body);
    }
    col(
        props!(padding: space::PADDING, gap: space::GAP, background: color::BG, flex: 1.0),
        [header(intl, account), body],
    )
}

/// Title line, the hashrate hero, and a full-bleed label-less chart.
fn small(intl: &Intl, view: &BigChartViewData) -> Node {
    // The padded header block: padding above and below, header, gap, hero line.
    let header_block = 2.0 * space::PADDING + HEADER_H + space::GAP + 24.0;
    let chart_h = view.height - header_block - space::PADDING;
    let spec = ChartSpec {
        width: view.width,
        height: chart_h,
        left_gutter: 0.0,
        right_gutter: 0.0,
        hashrate_ticks: false,
        workers_ticks: false,
        x_band: None,
        solid_baseline: false,
        grid_steps: 2,
        ticks: DECK_TICKS,
        marker_size: None,
    };
    col(
        props!(background: color::BG, flex: 1.0),
        [
            col(
                props!(padding: space::PADDING, gap: space::GAP),
                [
                    header(intl, None),
                    hashrate_hero(intl, &view.data, font::BODY),
                ],
            ),
            chart(intl, view, &spec, font::BODY),
        ],
    )
}

/// Compact one-line header — title left, `X PH/s · N Workers` right.
fn medium(intl: &Intl, view: &BigChartViewData) -> Node {
    let header_block = HEADER_H + 2.0 * space::PADDING;
    let chart_h = view.height - header_block - space::GAP;
    let spec = ChartSpec {
        width: view.width,
        height: chart_h,
        left_gutter: 64.0,
        right_gutter: 68.0,
        hashrate_ticks: true,
        workers_ticks: workers_line_on(view),
        x_band: None,
        solid_baseline: true,
        grid_steps: 3,
        ticks: DECK_TICKS,
        marker_size: None,
    };
    col(
        props!(background: color::BG, flex: 1.0),
        [
            row(
                props!(padding: space::PADDING, height: HEADER_H + 2.0 * space::PADDING, cross_align: CrossAlign::Center, gap: space::GAP),
                [
                    parts::header_left(intl, None, TitleSize::DECK),
                    spacer(1.0),
                    compact_hero(intl, view),
                ],
            ),
            chart(intl, view, &spec, font::BODY),
        ],
    )
}

/// Two header lines — title + account, then the legend — over the chart.
fn large(intl: &Intl, view: &BigChartViewData) -> Node {
    let header_block = 2.0 * space::PADDING + HEADER_H + space::GAP + 24.0;
    let chart_h = view.height - header_block - space::PADDING;
    let spec = ChartSpec {
        width: view.width,
        height: chart_h,
        left_gutter: 64.0,
        right_gutter: 68.0,
        hashrate_ticks: true,
        workers_ticks: workers_line_on(view),
        x_band: None,
        solid_baseline: true,
        grid_steps: 3,
        ticks: DECK_TICKS,
        marker_size: None,
    };
    col(
        props!(background: color::BG, flex: 1.0),
        [
            col(
                props!(padding: space::PADDING, gap: space::GAP),
                [header(intl, view.account.as_deref()), legend(intl, view)],
            ),
            chart(intl, view, &spec, font::BODY),
        ],
    )
}

/// One header line with the legend inline, x-time labels, payout markers.
fn full(intl: &Intl, view: &BigChartViewData) -> Node {
    // The x-label band inside the canvas carries the bottom margin.
    let chart_h = view.height - HEADER_H - 2.0 * space::PADDING;
    let spec = ChartSpec {
        width: view.width,
        height: chart_h,
        left_gutter: 80.0,
        right_gutter: 72.0,
        hashrate_ticks: true,
        workers_ticks: workers_line_on(view),
        x_band: Some(FULL_X_BAND),
        solid_baseline: true,
        grid_steps: 3,
        ticks: DECK_TICKS,
        marker_size: Some(FULL_MARKER),
    };
    col(
        props!(background: color::BG, flex: 1.0),
        [
            row(
                props!(padding: space::PADDING, height: HEADER_H + 2.0 * space::PADDING, cross_align: CrossAlign::Center, gap: 24.0),
                [header(intl, view.account.as_deref()), legend(intl, view)],
            ),
            chart(intl, view, &spec, font::BODY),
        ],
    )
}

/// Header with the account, the hero line with the active workers pushed right,
/// and a labelled chart inset by the frame padding — every gap the padding's width.
/// The chart takes what the fixed lines leave.
fn bmm101(intl: &Intl, view: &BigChartViewData) -> Node {
    let chart_w = view.width - 2.0 * space::PADDING;
    let chart_h = view.height - 4.0 * space::PADDING - parts::BMM101_HEADER_H - BMM101_HERO_H;
    let spec = ChartSpec {
        width: chart_w,
        height: chart_h,
        left_gutter: 36.0,
        right_gutter: 40.0,
        hashrate_ticks: true,
        workers_ticks: workers_line_on(view),
        x_band: None,
        solid_baseline: false,
        grid_steps: 3,
        ticks: TickSpec {
            font: font::bmm101::TICK,
            inset: 8.0,
            at_edges: true,
            shared_hashrate_scale: true,
            hero_unit: hero_prefix(&view.data),
            shared_worker_scale: true,
        },
        marker_size: None,
    };
    let mut hero_line = vec![hashrate_hero(intl, &view.data, font::bmm101::BODY)];
    if view.worker_states {
        hero_line.push(spacer(1.0));
        hero_line.push(workers_pair(intl, view, font::bmm101::BODY));
    }
    parts::bmm101_frame(
        intl,
        view.account.as_deref(),
        col(
            props!(gap: space::PADDING, flex: 1.0),
            [
                row(
                    props!(height: BMM101_HERO_H, cross_align: CrossAlign::Center),
                    hero_line,
                ),
                chart(intl, view, &spec, font::bmm101::BODY),
            ],
        ),
    )
}

/// The chart canvas, or a loading block over the plot's own footprint
/// (gutters and x-band left clear) while no history arrived yet.
/// The spec itself gates the extras: labels need its band, markers its size.
fn chart(intl: &Intl, view: &BigChartViewData, spec: &ChartSpec, callout_size: u32) -> Node {
    let Some(history) = view.data.hashrate_history.as_option() else {
        let plot_w = spec.width - spec.left_gutter - spec.right_gutter;
        let plot_h = spec.height - spec.x_band.unwrap_or(0.0);
        let plot = parts::placeholder(
            &view.data.hashrate_history,
            parts::absent_block(
                plot_w,
                plot_h,
                &format_lazy(intl, &parts::callout::HISTORY),
                callout_size,
            ),
            parts::skeleton_block(plot_w, plot_h),
        );
        return center(props!(flex: 1.0), [plot]);
    };
    let workers_history = view
        .worker_states
        .then(|| view.data.workers_history.as_option())
        .flatten();
    let x_labels = if spec.x_band.is_some() {
        plot::time_axis(history)
    } else {
        plot::XLabels::default()
    };
    let markers = if spec.marker_size.is_some() {
        payout_markers(view, history)
    } else {
        Vec::new()
    };
    plot::line_chart(
        intl,
        &plot::ChartData {
            hashrate: history,
            workers: workers_history,
            x_labels: &x_labels,
            payout_markers: &markers,
        },
        spec,
    )
}

fn workers_line_on(view: &BigChartViewData) -> bool {
    view.worker_states && view.data.workers_history.as_option().is_some()
}

/// Completed payouts inside the chart's window, as time fractions.
/// A payout whose rail the reply did not name draws no marker:
/// there is no icon for it, and either of the two would say something untrue.
fn payout_markers(
    view: &BigChartViewData,
    history: &crate::model::Series,
) -> Vec<(f32, PayoutKind)> {
    let (Some(from), Some(to)) = (history.from, history.to) else {
        return Vec::new();
    };
    view.data
        .payouts
        .as_option()
        .map(|payouts| {
            payouts
                .iter()
                .filter_map(|payout| {
                    let kind = payout.kind?;
                    #[expect(
                        clippy::cast_possible_truncation,
                        reason = "a 0..=1 fraction is exact in f32"
                    )]
                    crate::chart::time_fraction(payout.at, from, to)
                        .map(|fraction| (fraction as f32, kind))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The hashrate hero on its own line: "5m HR: 349.8 PH/s".
fn hashrate_hero(intl: &Intl, data: &PoolData, size: u32) -> Node {
    match hero_hashrate(data) {
        Some(written) => {
            let spans = format_message!(
                intl.prose(),
                default_message: "5m HR: {hashrate}",
                description: "Braiins Pool widget, the account's hashrate averaged over the last five minutes, HR short for hashrate; hashrate is the figure with its unit, such as PH/s; the whole text at most 225 px at 20 px type",
                values: { hashrate: parts::figure_value_spans(&written, color::HASHRATE_VALUE) },
            );
            parts::text_run(spans, size)
        }
        None => parts::unwritten(
            &data.hashrate_5m,
            parts::absent(&format_lazy(intl, &parts::callout::HASHRATE), size),
            parts::skeleton(chars::HERO_PAIR, size),
        ),
    }
}

/// The active-workers count: "Active Workers: 2 395".
fn workers_pair(intl: &Intl, view: &BigChartViewData, size: u32) -> Node {
    match view.data.workers.as_option() {
        Some(workers) => {
            let spans = format_message!(
                intl.prose(),
                default_message: "Active Workers: {count}",
                description: "Braiins Pool widget, how many of the account's mining workers are active; count is that number as written, such as 2 395; the whole text at most 215 px at 20 px type",
                values: { count: parts::value_span(&parts::count(intl, workers.active), color::WORKERS) },
            );
            parts::text_run(spans, size)
        }
        None => parts::placeholder(
            &view.data.workers,
            parts::absent(&format_lazy(intl, &parts::callout::WORKERS), size),
            parts::skeleton(chars::WORKERS_PAIR, size),
        ),
    }
}

/// The legend line: the hashrate hero plus the active-workers count.
/// Each cell keeps its slot while loading, so the line never reflows.
fn legend(intl: &Intl, view: &BigChartViewData) -> Node {
    let mut cells = vec![hashrate_hero(intl, &view.data, font::BODY)];
    if view.worker_states {
        cells.push(workers_pair(intl, view, font::BODY));
    }
    row(props!(gap: 16.0, cross_align: CrossAlign::Center), cells)
}

/// The Medium frame's right-aligned hero run: `349.8 PH/s · 2 395 Workers`.
fn compact_hero(intl: &Intl, view: &BigChartViewData) -> Node {
    // The run's spans share one paragraph, and a paragraph cannot hold
    // a skeleton node mid-line — while either source is pending,
    // the whole line loads as one bar. A failed workers source instead drops
    // its own spans below, leaving the hashrate standing.
    let workers_pending = view.worker_states
        && view.data.workers.as_option().is_none()
        && !view.data.workers.failed();
    let Some(hashrate) = hero_hashrate(&view.data) else {
        return parts::unwritten(
            &view.data.hashrate_5m,
            parts::absent(&format_lazy(intl, &parts::callout::HASHRATE), font::BODY),
            parts::skeleton(
                if view.worker_states {
                    chars::COMPACT_FULL
                } else {
                    chars::COMPACT_HERO
                },
                font::BODY,
            ),
        );
    };
    if workers_pending {
        return parts::skeleton(chars::COMPACT_FULL, font::BODY);
    }
    let figure = parts::figure_value_spans(&hashrate, color::HASHRATE_VALUE);
    let spans = match view.data.workers.as_option() {
        Some(workers) if view.worker_states => format_message!(
            intl.prose(),
            default_message: "{hashrate} <sep>·</sep> {count, plural, one {{shown} Worker} other {{shown} Workers}}",
            description: "Braiins Pool widget, one line of the account's hashrate and its active mining workers; hashrate is the figure with its unit, such as PH/s; count picks the plural and shown is that count as written, such as 2 395; <sep> marks the separator, drawn in a lighter colour; the whole line at most 420 px at 24 px type",
            values: {
                hashrate: figure,
                count: workers.active,
                shown: parts::value_span(&parts::count(intl, workers.active), color::WORKERS),
                sep: |span| Span { color: Some(color::SEPARATOR), ..span },
            },
        ),
        Some(_) | None => figure,
    };
    parts::text_run(spans, font::BODY)
}

fn hero_hashrate(data: &PoolData) -> Option<Affixed> {
    parts::hashrate_figure(&data.hashrate_5m)
}

/// The prefix of the unit the hero names, so the chart's ticks can count in it.
fn hero_prefix(data: &PoolData) -> Option<SiPrefix> {
    data.hashrate_5m
        .as_option()
        .map(|hashrate| hashrate.si_prefix(parts::HASHRATE_DIGITS))
}

#[cfg(test)]
mod tests {
    use bmc_wasm_sdk::types::Availability;
    use bmc_wasm_sdk::typography::NBSP;
    use bmc_wasm_sdk::wasm_test;

    use super::*;
    use crate::model::WorkerCounts;
    use crate::screens::fixtures;
    use crate::screens::tree::{chart_texts, texts};

    /// The Medium header's one line of hashrate and `active` workers.
    fn compact_line(active: usize) -> String {
        let mut view = fixtures::sample_big_chart(SizeBucket::Medium, true, 5.0);
        view.data.workers = Availability::Available(WorkerCounts {
            active,
            low: 0,
            offline: 0,
            disabled: 0,
        });
        texts(&big_chart_view(&crate::intl(), &view))
            .into_iter()
            .find(|text| text.contains('·'))
            .expect("BUG: the Medium header carries the compact hero")
    }

    #[wasm_test]
    fn one_active_worker_reads_in_the_singular() {
        let line = compact_line(1);
        assert!(line.ends_with("· 1 Worker"), "{line}");
    }

    #[wasm_test]
    fn the_bmm101_frame_reads_top_down_as_designed() {
        let view = fixtures::sample_big_chart(SizeBucket::Bmm101, true, 5.0);
        assert_eq!(
            texts(&big_chart_view(&crate::intl(), &view)),
            [
                "Braiins Pool".to_owned(),
                "(".to_owned(),
                "user.braiins".to_owned(),
                ")".to_owned(),
                format!("5m HR: 500,0{NBSP}PH/s"),
                format!("Active Workers: 1{NBSP}628"),
            ]
        );
    }

    /// The chart is the frame's last canvas; the header logo draws before it.
    fn chart_height(node: &Node) -> Option<f32> {
        match node {
            Node::Column(_, children) | Node::Row(_, children) | Node::Center(_, children) => {
                children.iter().rev().find_map(chart_height)
            }
            Node::Canvas { props, .. } => Some(props.height),
            _ => None,
        }
    }

    #[wasm_test]
    fn the_bmm101_chart_keeps_its_height_whatever_the_hero_line_holds() {
        for worker_states in [true, false] {
            for spread in [0.0, 9.0] {
                let view = fixtures::sample_big_chart(SizeBucket::Bmm101, worker_states, spread);
                assert_eq!(
                    chart_height(&big_chart_view(&crate::intl(), &view)),
                    Some(212.0),
                    "worker states {worker_states}, spread {spread}"
                );
            }
        }
    }

    #[wasm_test]
    fn only_the_fullscreen_chart_writes_time_marks() {
        system::set_current(
            system::SnapshotBuilder::new()
                .timezone("UTC")
                .time_format(system::TimeFormat::Hour24)
                .build(),
        );
        let time_marks = |bucket| {
            let view = fixtures::sample_big_chart(bucket, true, 5.0);
            chart_texts(&big_chart_view(&crate::intl(), &view))
                .expect("BUG: every bound frame with history draws a chart")
                .into_iter()
                .filter(|text| text.contains(':'))
                .count()
        };

        assert_eq!(time_marks(SizeBucket::Full), plot::TIME_AXIS_MARKS);
        assert_eq!(time_marks(SizeBucket::Large), 0);
    }

    #[wasm_test]
    fn the_bmm101_frame_drops_the_workers_with_worker_states_off() {
        let view = fixtures::sample_big_chart(SizeBucket::Bmm101, false, 5.0);
        let texts = texts(&big_chart_view(&crate::intl(), &view));
        assert_eq!(texts.last(), Some(&format!("5m HR: 500,0{NBSP}PH/s")));
    }

    #[wasm_test]
    fn the_ticks_count_in_the_unit_the_hero_names() {
        assert_eq!(
            hero_prefix(&fixtures::sample_data(5.0)),
            Some(SiPrefix::Peta)
        );
        assert_eq!(hero_prefix(&PoolData::default()), None);
    }
}
