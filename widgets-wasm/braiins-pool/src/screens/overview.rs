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

//! The Overview (Data) screen: one thin layout per design size, composing
//! the shared fragments.

use bmc_wasm_sdk::prelude::*;
use bmc_wasm_sdk::types::{BitcoinAmount, Currency, CurrencyDisplay, Money};
use bmc_wasm_sdk::*;

use crate::model::{PoolData, SizeBucket};
use crate::screens::parts::{self, TitleSize, color, font, space};
use crate::screens::plot::{self, ChartSpec, DECK_TICKS};

/// Everything the Overview screen shows; the wasm side fills it from live
/// state, the storybook from fixtures.
#[derive(Clone, Debug)]
pub struct OverviewViewData {
    pub bucket: SizeBucket,
    /// The viewport in pixels: canvas draw lists bake absolute coordinates,
    /// so chart dimensions are computed from it at build time.
    pub width: f32,
    pub height: f32,
    /// The bound account's operator-given name; `None` renders the
    /// missing-account placeholder state.
    pub account: Option<String>,
    /// Where the placeholder state sends the operator to bind one.
    pub bind_hint: parts::BindHint,
    pub worker_states: bool,
    pub data: PoolData,
}

/// How wide each loading bar runs, in average glyphs — tuned to the run
/// it stands in for, not that run's character count.
mod chars {
    /// Stands in for "500,0 PH/s".
    pub const HASHRATE: f32 = 8.0;
    /// Stands in for "₿0,17046800".
    pub const REWARD: f32 = 11.0;
    /// Stands in for "Last payout: ₿0,00038000".
    pub const LAST_PAYOUT: f32 = 17.0;
}

/// The fixed blocks in the frames' budgets; whatever is left over goes
/// to the chart, which needs a definite size to bake its draw list.
mod budget {
    /// The header line: with the frame padding and gap it puts content at
    /// y = 64, as designed.
    pub const HEADER: f32 = 40.0;
    /// The Fullscreen tiles row: a `STAT_ROOMY` stack and the card's pads,
    /// the sum [`L_TILES`] is for the Large frame's tighter gaps.
    /// Fixed, so the slack lands in the chart rather than under stacks
    /// with nothing to put there.
    pub const FULL_TILES: f32 = 132.0;
    pub const FULL_WORKERS_W: f32 = 193.0;
    /// The Large frame's payout card (two body lines and the meter, with
    /// pads and gaps) and its tiles row (label/value/sub with theirs).
    pub const L_PAYOUT: f32 = 104.0;
    pub const L_TILES: f32 = 124.0;
    /// The Medium frame's three columns, sized to their runs, not their content.
    /// Each run has a bound: an SI-scaled mantissa beside its unit,
    /// eight decimals of bitcoin with its sign and the gap a language
    /// parts them by, and a count that condenses past four digits,
    /// so no column can borrow width off its neighbour and cut its label short.
    ///
    /// The hashrate width is a cap, not a fixed size: the column flexes up
    /// to it, and gives back the 2 px the band's 620 px design width lacks.
    pub const M_HASHRATE_W: f32 = 174.0;
    pub const M_REWARD_W: f32 = 224.0;
    pub const M_WORKERS_W: f32 = 160.0;
}

/// Medium's design frame width, from the band table in `model`.
const MEDIUM_DESIGN_W: f32 = 620.0;

/// The Overview screen for one widget viewport.
#[must_use]
pub fn overview_view(intl: &Intl, view: &OverviewViewData) -> Node {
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
            SizeBucket::Small => None,
            SizeBucket::Medium | SizeBucket::Large | SizeBucket::Full | SizeBucket::Bmm101 => {
                view.account.as_deref()
            }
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
        SizeBucket::Bmm101 => bmm101(intl, view),
        // Below Medium's 620 px design frame the two stat columns
        // and the workers card do not fit side by side.
        // The layout drawn for a narrow frame carries it whole instead.
        SizeBucket::Medium if view.width < MEDIUM_DESIGN_W => small(intl, view),
        SizeBucket::Medium => medium(intl, view),
        SizeBucket::Large => large(intl, view),
        SizeBucket::Full => full(intl, view),
    }
}

fn frame(children: Vec<Node>) -> Node {
    col(
        props!(padding: space::PADDING, gap: space::GAP, background: color::BG, flex: 1.0),
        children,
    )
}

fn header(intl: &Intl, account: Option<&str>) -> Node {
    row(
        props!(height: budget::HEADER, cross_align: CrossAlign::Center),
        [parts::header_left(intl, account, TitleSize::DECK)],
    )
}

/// A state's body under its frame's header.
fn state_frame(intl: &Intl, bucket: SizeBucket, account: Option<&str>, body: Node) -> Node {
    if bucket == SizeBucket::Bmm101 {
        return parts::bmm101_frame(intl, account, body);
    }
    frame(vec![header(intl, account), body])
}

/// A single centered hashrate hero, no card.
fn small(intl: &Intl, view: &OverviewViewData) -> Node {
    frame(vec![
        header(intl, None),
        narrow_hero(intl, view, font::BODY, font::BODY),
    ])
}

/// Small's hero in BMM101's frame and type.
fn bmm101(intl: &Intl, view: &OverviewViewData) -> Node {
    parts::bmm101_frame(
        intl,
        view.account.as_deref(),
        narrow_hero(intl, view, font::bmm101::BODY, font::bmm101::SUB),
    )
}

/// The hashrate between its label and 5m sub, centered in what the header leaves.
fn narrow_hero(intl: &Intl, view: &OverviewViewData, label_size: u32, sub_size: u32) -> Node {
    let written = parts::hashrate_figure(&view.data.hashrate_5m);
    let slot = parts::Slot::new(
        written.as_ref().map(parts::Shown::Figure),
        &view.data.hashrate_5m,
    );
    let hero = match slot {
        parts::Slot::Value(value) => parts::hero_value(value, label_size),
        parts::Slot::Loading => parts::skeleton_value(chars::HASHRATE, font::HERO),
        parts::Slot::Unavailable => parts::absent_value(
            &format_lazy(intl, &parts::callout::UNAVAILABLE),
            font::HERO,
            label_size,
        ),
    };
    let mut lines = vec![
        parts::label(&format_lazy(intl, &HASHRATE_LABEL), label_size),
        hero,
    ];
    // The sub qualifies a value, so it goes where there is one to qualify.
    if !matches!(slot, parts::Slot::Unavailable) {
        lines.push(parts::label(&average_sub(intl), sub_size));
    }
    center(
        props!(flex: 1.0),
        [col(
            props!(gap: 12.0, cross_align: CrossAlign::Center),
            lines,
        )],
    )
}

/// Borderless stat blocks beside a compact workers card; the card centers
/// on the whole frame height, so the columns split before the header.
fn medium(intl: &Intl, view: &OverviewViewData) -> Node {
    let left = col(
        props!(gap: space::GAP, flex: 1.0),
        vec![
            header(intl, view.account.as_deref()),
            // Center the stats in the space under the header instead of
            // packing them against it.
            col(
                props!(flex: 1.0, justify_content: Justify::Center),
                [row(
                    props!(gap: space::PADDING),
                    [
                        col(
                            props!(flex: 1.0, max_width: budget::M_HASHRATE_W),
                            [hashrate_block(intl, &view.data, None, parts::STAT_OPEN)],
                        ),
                        col(
                            props!(width: budget::M_REWARD_W),
                            [reward_block(intl, &view.data, parts::STAT_OPEN)],
                        ),
                    ],
                )],
            ),
        ],
    );
    let mut cells = vec![left];
    if view.worker_states {
        cells.push(col(
            props!(width: budget::M_WORKERS_W, justify_content: Justify::Center),
            [parts::card(
                parts::CARD_M,
                parts::workers_panel(intl, &view.data.workers, &parts::WORKERS_COMPACT),
            )],
        ));
    }
    col(
        props!(padding: space::PADDING, background: color::BG, flex: 1.0),
        [row(props!(gap: space::PADDING, flex: 1.0), cells)],
    )
}

/// Full-width payout card, two stat cards, and a bare sparkline.
fn large(intl: &Intl, view: &OverviewViewData) -> Node {
    let content_w = view.width - 2.0 * space::PADDING;
    let content_h = view.height - 2.0 * space::PADDING - budget::HEADER - space::GAP;
    let spark_h = content_h - budget::L_PAYOUT - budget::L_TILES - 2.0 * space::GAP;
    let mut rows = vec![
        header(intl, view.account.as_deref()),
        // Natural height, unlike the fill-to-row tiles below it.
        parts::card(
            parts::CardSpec {
                fill: false,
                ..parts::CARD_L
            },
            payout_body(intl, &view.data, parts::STAT_TIGHT),
        ),
        row(
            props!(gap: space::GAP, height: budget::L_TILES, cross_align: CrossAlign::Stretch),
            [
                col(
                    props!(flex: 1.0),
                    [parts::card(
                        parts::CARD_L,
                        hashrate_block(intl, &view.data, Some(color::HASHRATE), parts::STAT_TIGHT),
                    )],
                ),
                col(
                    props!(flex: 1.0),
                    [parts::card(
                        parts::CARD_L,
                        reward_block(intl, &view.data, parts::STAT_TIGHT),
                    )],
                ),
            ],
        ),
    ];
    rows.push(match view.data.hashrate_history.as_option() {
        Some(history) => plot::line_chart(
            intl,
            &plot::ChartData {
                hashrate: history,
                workers: None,
                x_labels: &plot::XLabels::default(),
                payout_markers: &[],
            },
            &ChartSpec {
                width: content_w,
                height: spark_h,
                left_gutter: 0.0,
                right_gutter: 0.0,
                hashrate_ticks: false,
                workers_ticks: false,
                x_band: None,
                solid_baseline: false,
                grid_steps: 2,
                ticks: DECK_TICKS,
                marker_size: None,
            },
        ),
        None => parts::placeholder(
            &view.data.hashrate_history,
            parts::absent_block(
                content_w,
                spark_h,
                &format_lazy(intl, &parts::callout::HISTORY),
                font::BODY,
            ),
            parts::skeleton_block(content_w, spark_h),
        ),
    });
    frame(rows)
}

/// Carded tiles row, the chart section, and the roomy workers card.
fn full(intl: &Intl, view: &OverviewViewData) -> Node {
    let content_w = view.width - 2.0 * space::PADDING;
    let content_h = view.height - 2.0 * space::PADDING - budget::HEADER - space::GAP;
    let main_w = if view.worker_states {
        content_w - budget::FULL_WORKERS_W - space::GAP
    } else {
        content_w
    };
    let tiles_h = budget::FULL_TILES;
    let chart_h = content_h - tiles_h - space::GAP;

    let tiles = row(
        props!(gap: space::GAP, height: tiles_h, cross_align: CrossAlign::Stretch),
        [
            col(
                props!(flex: 1.0),
                [parts::card(
                    parts::CARD_FULL_TILE,
                    hashrate_block(intl, &view.data, Some(color::HASHRATE), parts::STAT_ROOMY),
                )],
            ),
            col(
                props!(width: 440.0),
                [parts::card(
                    parts::CARD_FULL_TILE,
                    payout_body(intl, &view.data, parts::STAT_ROOMY),
                )],
            ),
            col(
                props!(flex: 1.0),
                [parts::card(
                    parts::CARD_FULL_TILE,
                    reward_block(intl, &view.data, parts::STAT_ROOMY),
                )],
            ),
        ],
    );

    let mut main = vec![tiles];
    if let Some(history) = view.data.hashrate_history.as_option() {
        let workers_history = view
            .worker_states
            .then(|| view.data.workers_history.as_option())
            .flatten();
        let spec = ChartSpec {
            width: main_w,
            height: chart_h,
            left_gutter: 60.0,
            right_gutter: 72.0,
            hashrate_ticks: true,
            workers_ticks: workers_history.is_some(),
            x_band: None,
            solid_baseline: true,
            grid_steps: 3,
            ticks: DECK_TICKS,
            marker_size: None,
        };
        main.push(plot::line_chart(
            intl,
            &plot::ChartData {
                hashrate: history,
                workers: workers_history,
                x_labels: &plot::XLabels::default(),
                payout_markers: &[],
            },
            &spec,
        ));
    } else {
        main.push(parts::placeholder(
            &view.data.hashrate_history,
            parts::absent_block(
                main_w,
                chart_h,
                &format_lazy(intl, &parts::callout::HISTORY),
                font::BODY,
            ),
            parts::skeleton_block(main_w, chart_h),
        ));
    }

    let main_col = col(
        props!(gap: space::GAP, width: main_w, height: content_h),
        main,
    );
    let mut cells = vec![main_col];
    if view.worker_states {
        cells.push(col(
            props!(width: budget::FULL_WORKERS_W),
            [parts::card(
                parts::CARD_FULL_WORKERS,
                parts::workers_panel(intl, &view.data.workers, &parts::WORKERS_ROOMY),
            )],
        ));
    }
    frame(vec![
        header(intl, view.account.as_deref()),
        row(props!(gap: space::GAP, height: content_h), cells),
    ])
}

/// The title over every hashrate slot.
/// The SI unit rides with the value, so the title holds still as the scale moves.
const HASHRATE_LABEL: Message = message_descriptor!(
    default_message: "Hashrate",
    description: "Braiins Pool widget, the title over the account's hashrate; at most 170 px at 24 px type",
);

fn average_sub(intl: &Intl) -> String {
    format_message!(
        intl,
        default_message: "5m Average",
        description: "Braiins Pool widget, under the hashrate: it is averaged over the last five minutes; at most 170 px at 24 px type",
    )
}

fn todays_reward_label(intl: &Intl) -> String {
    format_message!(
        intl,
        default_message: "Today’s Reward",
        description: "Braiins Pool widget, the title over the bitcoin the account has earned so far today; at most 220 px at 24 px type",
    )
}

/// A bitcoin amount behind its sign, down to the satoshi: "₿0.17046800".
fn bitcoin(amount: BitcoinAmount) -> Option<String> {
    Money::from(amount)
        .figure(CurrencyDisplay::Symbol, Currency::Bitcoin.decimals())
        .format_text()
}

/// The hashrate stat block, dot-led in the layouts that pair it with the
/// chart's own legend colour.
fn hashrate_block(intl: &Intl, data: &PoolData, dot: Option<Color>, gaps: parts::StatGaps) -> Node {
    let written = parts::hashrate_figure(&data.hashrate_5m);
    parts::stat_block(
        intl,
        dot,
        &format_lazy(intl, &HASHRATE_LABEL),
        parts::Slot::new(
            written.as_ref().map(parts::Shown::Figure),
            &data.hashrate_5m,
        ),
        Some(&average_sub(intl)),
        gaps,
        chars::HASHRATE,
    )
}

fn reward_block(intl: &Intl, data: &PoolData, gaps: parts::StatGaps) -> Node {
    let title = todays_reward_label(intl);
    match data.rewards.as_option() {
        Some(rewards) => {
            let btc = bitcoin(rewards.today_btc);
            let usd = Money::new(rewards.today_usd, Currency::UsDollar)
                .figure(CurrencyDisplay::Code, Currency::UsDollar.decimals())
                .format_text()
                .map(|usd| {
                    format_message!(
                        intl,
                        default_message: "≈ {amount}",
                        description: "Braiins Pool widget, under today's reward in bitcoin: roughly what it is worth in dollars; amount is the dollar figure with its currency, such as USD 10.04; the whole line at most 220 px at 24 px type",
                        values: { amount: usd.as_str() },
                    )
                });
            parts::stat_block(
                intl,
                None,
                &title,
                parts::Slot::new(btc.as_deref().map(parts::Shown::Text), &data.rewards),
                // An answer the language cannot write leaves the line empty, not loading.
                Some(usd.as_deref().unwrap_or_default()),
                gaps,
                chars::REWARD,
            )
        }
        None => parts::stat_block(
            intl,
            None,
            &title,
            parts::Slot::new(None, &data.rewards),
            None,
            gaps,
            chars::REWARD,
        ),
    }
}

/// "Next Payout in ~" with a self-updating remaining time, the progress
/// meter, and the last completed payout's amount.
fn payout_body(intl: &Intl, data: &PoolData, gaps: parts::StatGaps) -> Node {
    let payout = data.next_payout.as_option();
    let title = match payout.and_then(|p| p.estimate_at) {
        Some(estimate_at) => {
            let time = Span {
                weight: Some(FontWeight::SEMIBOLD),
                color: Some(color::TEXT),
                ..relative_time_span(
                    SystemTime {
                        unix_secs: estimate_at,
                    },
                    RelTimeFormat {
                        length: RelTimeLength::Long,
                        segments: RelTimeSegments::Single,
                        breaks: RelTimeBreaks::Anywhere,
                    },
                    RelTimeClamp::RemainingOnly,
                )
            };
            let spans = format_message!(
                intl.prose(),
                default_message: "Next Payout {time}",
                description: "Braiins Pool widget, the title over the progress toward the account's next payout; time is how soon the pool expects it, a relative time such as in 5 hours, kept current as time passes; the whole line at most 390 px at 24 px type",
                values: { time: time },
            );
            paragraph(
                style!(size: font::BODY, color: color::TEXT_MUTED, line_height: 1.0),
                spans,
            )
        }
        None => parts::label(
            &format_message!(
                intl,
                default_message: "Next Payout",
                description: "Braiins Pool widget, the title over the progress toward the account's next payout, when the pool gives no estimate of when it comes; at most 390 px at 24 px type",
            ),
            font::BODY,
        ),
    };
    // Every line keeps its slot while loading, so the card never reflows
    // as the sources land one by one. A skeleton stands for a source still
    // to answer; one that answered empty — or failed — says so outright,
    // with the title gap folded into its slot [`parts::absent_meter`],
    // so the stack gets that gap zeroed to keep the footer in place.
    let stated = |callout: &str| {
        (
            parts::absent_meter(callout, gaps),
            parts::StatGaps {
                label_value: 0.0,
                ..gaps
            },
        )
    };
    let (meter, gaps) = match payout.map(|p| p.progress_pct) {
        Some(Some(pct)) => {
            #[expect(
                clippy::cast_possible_truncation,
                reason = "a 0–100 percentage is exact in f32"
            )]
            let fraction = (pct / 100.0).clamp(0.0, 1.0) as f32;
            (parts::meter_row(fraction), gaps)
        }
        Some(None) => stated(&format_message!(
            intl,
            default_message: "No payout scheduled",
            description: "Braiins Pool widget, in place of the progress toward the next payout when the pool has none planned; at most 390 px at 24 px type",
        )),
        None if data.next_payout.failed() => {
            stated(&format_lazy(intl, &parts::callout::UNAVAILABLE))
        }
        None => (parts::skeleton_meter(), gaps),
    };
    let last_line = match data.payouts.as_option() {
        Some(payouts) => match payouts.last().map(|payout| bitcoin(payout.amount_btc)) {
            Some(Some(amount)) => parts::text_run(
                format_message!(
                    intl.prose(),
                    default_message: "Last payout: {amount}",
                    description: "Braiins Pool widget, the bitcoin the account's last payout paid; amount is that sum with its sign, such as ₿0.00038000; the whole line at most 390 px at 24 px type",
                    values: { amount: span(amount, style!(weight: FontWeight::SEMIBOLD, color: color::TEXT)) },
                ),
                font::BODY,
            ),
            Some(None) => {
                parts::absent(&format_lazy(intl, &parts::callout::LAST_PAYOUT), font::BODY)
            }
            None => parts::absent(
                &format_message!(
                    intl,
                    default_message: "No payouts yet",
                    description: "Braiins Pool widget, in place of the last payout's amount when the account has never been paid; at most 390 px at 24 px type",
                ),
                font::BODY,
            ),
        },
        None => parts::placeholder(
            &data.payouts,
            parts::absent(&format_lazy(intl, &parts::callout::LAST_PAYOUT), font::BODY),
            parts::skeleton(chars::LAST_PAYOUT, font::BODY),
        ),
    };
    parts::stat_stack(title, meter, last_line, gaps)
}

#[cfg(test)]
mod tests {
    use bmc_wasm_sdk::typography::NBSP;
    use bmc_wasm_sdk::wasm_test;

    use super::*;
    use crate::screens::fixtures;
    use crate::screens::tree::texts;

    const BMM101_HEADER: [&str; 4] = ["Braiins Pool", "(", "user.braiins", ")"];

    #[wasm_test]
    fn the_bmm101_hero_reads_top_down_under_the_designed_header() {
        let view = fixtures::sample_overview(SizeBucket::Bmm101, true, 5.0);
        assert_eq!(
            texts(&overview_view(&crate::intl(), &view)),
            [
                BMM101_HEADER.as_slice(),
                &[
                    HASHRATE_LABEL.default_message,
                    &format!("500,0{NBSP}PH/s"),
                    "5m Average"
                ]
            ]
            .concat()
        );
    }

    #[wasm_test]
    fn the_reward_reads_in_bitcoin_and_its_estimate_in_dollars() {
        let view = fixtures::sample_overview(SizeBucket::Large, true, 5.0);
        let texts = texts(&overview_view(&crate::intl(), &view));
        for expected in [
            "₿0,17046800".to_owned(),
            fmt!("≈ USD{}10,04", NBSP),
            "Last payout: ₿0,00038000".to_owned(),
        ] {
            assert!(texts.contains(&expected), "{expected} in {texts:?}");
        }
    }

    #[wasm_test]
    fn a_denied_bmm101_key_names_its_account_in_the_designed_header() {
        let view = fixtures::sample_overview_denied(SizeBucket::Bmm101);
        assert_eq!(
            texts(&overview_view(&crate::intl(), &view)),
            [
                BMM101_HEADER.as_slice(),
                &["Access denied", "Check the API key's permissions"]
            ]
            .concat()
        );
    }

    fn paragraph_spans(node: &Node) -> Vec<Vec<Span>> {
        match node {
            Node::Column(_, children) | Node::Row(_, children) | Node::Center(_, children) => {
                children.iter().flat_map(paragraph_spans).collect()
            }
            Node::Paragraph { spans, .. } => vec![spans.clone()],
            _ => Vec::new(),
        }
    }

    #[wasm_test]
    fn the_next_payout_title_keeps_its_time_live_and_semibold() {
        let view = fixtures::sample_overview(SizeBucket::Full, true, 5.0);
        let title = paragraph_spans(&overview_view(&crate::intl(), &view))
            .into_iter()
            .find(|spans| {
                spans
                    .first()
                    .is_some_and(|span| span.text() == Some("Next Payout "))
            })
            .expect("BUG: a scheduled payout titles its progress");
        let [_, time] = title.as_slice() else {
            panic!("BUG: the title is its words, then the time: {title:?}");
        };
        assert!(
            time.live_text().is_some() && time.weight == Some(FontWeight::SEMIBOLD),
            "the time the host keeps current, in semibold: {time:?}"
        );
    }

    #[wasm_test]
    fn the_bmm101_bind_instruction_keeps_the_article_with_deck() {
        let view = fixtures::sample_overview_unbound(SizeBucket::Bmm101);
        let texts = texts(&overview_view(&crate::intl(), &view));
        let expected = fmt!("Bind an account in the{}Deck web app", NBSP);
        assert!(texts.contains(&expected), "{expected:?} in {texts:?}");
    }

    #[wasm_test]
    fn the_full_denied_detail_breaks_between_its_sentences() {
        let view = fixtures::sample_overview_denied(SizeBucket::Full);
        let texts = texts(&overview_view(&crate::intl(), &view));
        let expected = "The account's API key cannot read pool stats.\nReissue it in the pool's settings with monitoring access.";
        assert!(texts.contains(&expected.to_owned()), "{texts:?}");
    }
}
