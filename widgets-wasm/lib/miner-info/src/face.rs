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

use bmc_wasm_sdk::format::Trend;
use bmc_wasm_sdk::types::Ratio;
use bmc_wasm_sdk::*;

use crate::format::{self, Reading};
use crate::layout::{self, Panel};
use crate::model::{Availability, MinerData, PublicData};
use prices::chart;

pub mod bmm101;
mod geek;
pub mod icons;
mod label;
pub mod round;

pub use geek::geek;

const TITLE: Color = GRAY_50;
const UNIT: Color = GRAY_50;
const VALUE: Color = WHITE;
const BACKGROUND: Color = BLACK;

// The title row and hairline the Figma frames open with.
const EDGE: f32 = 16.0;
const TITLE_ICON_SIZE: f32 = 16.0;
const TITLE_GAP: f32 = 8.0;
const TITLE_SIZE: u32 = 14;
const RULE: f32 = 1.0;
const RULE_COLOR: Color = GRAY_90;

// BTC sparkline palette: green when the 1d series ends above where it started,
// red otherwise. The area gradient fades from a tinted top down to fully transparent;
// the falling tint is stronger to read on a dark header.
const CHART_UP: Color = Color::from_rgb(0x34, 0xC0, 0x6A);
const CHART_DOWN: Color = Color::from_rgb(0xF9, 0x53, 0x55);
const CHART_UP_TOP_ALPHA: f32 = 0.16;
const CHART_DOWN_TOP_ALPHA: f32 = 0.30;
const CHART_STROKE: f32 = 2.0;
const CHART_INSET: f32 = 2.0;

#[derive(Clone, Copy)]
pub struct RenderSize {
    pub width: u32,
    pub height: u32,
}

fn fixed_width(width: f32) -> Node {
    col(props!(width: width), Vec::<Node>::new())
}

fn fixed_height(height: f32) -> Node {
    col(props!(height: height), Vec::<Node>::new())
}

fn with_horizontal_padding(node: Node, padding: f32) -> Node {
    row(
        props!(cross_align: CrossAlign::Center),
        [
            fixed_width(padding),
            col(props!(flex: 1.0), [node]),
            fixed_width(padding),
        ],
    )
}

fn title_row(icon: &Svg, label: &str) -> Node {
    row(
        props!(cross_align: CrossAlign::Center, gap: TITLE_GAP),
        [
            canvas(
                props!(width: TITLE_ICON_SIZE, height: TITLE_ICON_SIZE),
                [Draw::svg_contain(icon, TITLE_ICON_SIZE, TRANSPARENT).with_anti_alias()],
            ),
            text(
                label,
                style!(size: TITLE_SIZE, weight: FontWeight::SEMIBOLD, color: TITLE),
            ),
        ],
    )
}

fn rule() -> Node {
    col(props!(height: RULE, background: RULE_COLOR), [])
}

/// The list the BMM101 frames draw: the widget's icon and name, then lines
/// parted by hairlines, all spread over the height like the frame's
/// `justify-between`.
fn titled_lines(panel: Panel, icon: &Svg, title: &str, lines: Vec<Node>) -> Node {
    let metrics = layout::list_layout(panel);
    let mut rows = Vec::with_capacity(lines.len() * 4);
    for (index, line) in lines.into_iter().enumerate() {
        if index > 0 {
            rows.push(spacer(1.0));
            rows.push(with_horizontal_padding(rule(), metrics.edge));
            rows.push(spacer(1.0));
        }
        rows.push(with_horizontal_padding(line, metrics.edge));
    }
    col(
        props!(background: BACKGROUND),
        [
            fixed_height(metrics.edge),
            with_horizontal_padding(title_row(icon, title), metrics.edge),
            fixed_height(metrics.title_to_rows),
            col(props!(flex: 1.0), rows),
            fixed_height(metrics.edge),
        ],
    )
}

fn value_with_unit(
    intl: &Intl,
    value: Reading,
    sizes: layout::TextSizes,
    align: TextAlign,
    value_color: Color,
    weight: FontWeight,
) -> Node {
    paragraph(
        style!(size: sizes.value, weight: weight, color: value_color, align: align),
        value.spans(intl, (), style!(size: sizes.unit, color: UNIT)),
    )
}

fn text_line(intl: &Intl, name: String, value: Reading, sizes: layout::TextSizes) -> Node {
    row(
        props!(cross_align: CrossAlign::Center),
        [
            text(
                name,
                style!(size: sizes.title, weight: FontWeight::SEMIBOLD, color: TITLE, flex: 1.0),
            ),
            value_with_unit(
                intl,
                value,
                sizes,
                TextAlign::Right,
                VALUE,
                FontWeight::REGULAR,
            ),
        ],
    )
}

fn ip_line(intl: &Intl, miner: &MinerData, sizes: layout::TextSizes) -> Node {
    let name = format_message!(
        intl,
        default_message: "IP Address",
        description: "Miner Info widgets, a line in the list of readings, its value to the right: the miner's address on the local network",
    );
    let address = miner
        .ip_address
        .as_option()
        .cloned()
        .map_or(Reading::Missing, Reading::Text);
    text_line(intl, name, address, sizes)
}

// Mirrors BOSer's `VerticalLayout { alignment: space-between }`: flex spacers
// between rows distribute the rows across the full viewport height instead of
// packing them at the top. The SDK has no main-axis justify.
fn vertical_lines(lines: Vec<Node>) -> Node {
    let metrics = layout::mining_layout();
    let mut children = Vec::with_capacity(lines.len().saturating_mul(2));
    children.push(fixed_height(metrics.padding_top));
    for (index, line) in lines.into_iter().enumerate() {
        if index > 0 {
            children.push(spacer(1.0));
        }
        children.push(with_horizontal_padding(line, metrics.padding_horizontal));
    }
    children.push(fixed_height(metrics.padding_bottom));
    col(
        props!(
            background: BACKGROUND
        ),
        children,
    )
}

#[must_use]
pub fn mining(intl: &Intl, miner: &MinerData) -> Node {
    vertical_lines(mining_lines(intl, miner, layout::mining_layout().text))
}

/// The six readings the Mining face lists.
fn mining_lines(intl: &Intl, miner: &MinerData, sizes: layout::TextSizes) -> Vec<Node> {
    let line = |name: String, value: Reading| text_line(intl, name, value, sizes);
    vec![
        line(label::current_hashrate(intl), hashrate(miner)),
        line(
            label::temperature(intl),
            format::temperature(miner.temperature),
        ),
        line(label::power_consumption(intl), power(miner)),
        line(
            label::mcr(intl),
            format::reading(miner.mcr, |mcr| mcr.figure(1)),
        ),
        line(
            label::fan_speed(intl),
            format::reading(miner.fan_speed, |speed| speed.figure(0)),
        ),
        ip_line(intl, miner, sizes),
    ]
}

fn hashrate(miner: &MinerData) -> Reading {
    format::reading(miner.hashrate, |hashrate| hashrate.figure(2))
}

fn power(miner: &MinerData) -> Reading {
    format::reading(miner.power, |power| power.figure(0))
}

const BTC_PRICE_SIZE: u32 = 28;

fn block(
    intl: &Intl,
    name: String,
    value: Reading,
    metrics: layout::BlockLayout,
    value_color: Color,
    value_weight: FontWeight,
) -> Node {
    col(
        props!(width: metrics.block_width, height: metrics.block_height),
        [
            text(
                name,
                style!(size: metrics.text.title, weight: FontWeight::SEMIBOLD, color: TITLE),
            ),
            value_with_unit(
                intl,
                value,
                metrics.text,
                TextAlign::Left,
                value_color,
                value_weight,
            ),
        ],
    )
}

fn text_block(intl: &Intl, name: String, value: Reading, metrics: layout::BlockLayout) -> Node {
    block(intl, name, value, metrics, VALUE, FontWeight::REGULAR)
}

fn block_row(blocks: Vec<Node>, metrics: layout::BlockLayout) -> Node {
    with_horizontal_padding(
        row(props!(gap: metrics.horizontal_gap), blocks),
        metrics.padding_horizontal,
    )
}

// Flexed so a zero `vertical_gap` spreads the rows over what the header left.
fn space_between_rows(rows: Vec<Node>, metrics: layout::BlockLayout) -> Node {
    let mut children = Vec::with_capacity(rows.len().saturating_mul(2) + 2);
    children.push(fixed_height(metrics.padding_top));
    for (index, row) in rows.into_iter().enumerate() {
        if index > 0 {
            if metrics.vertical_gap > 0.0 {
                children.push(fixed_height(metrics.vertical_gap));
            } else {
                children.push(spacer(1.0));
            }
        }
        children.push(row);
    }
    children.push(fixed_height(metrics.padding_bottom));
    col(props!(background: BACKGROUND, flex: 1.0), children)
}

/// Bitcoin's 24 h change, coloured as its text reads.
fn bitcoin_change(intl: &Intl, change: Availability<Ratio>, metrics: layout::BlockLayout) -> Node {
    let (value, color) = match format::signed_change(change, 2) {
        Some(change) => (
            Reading::Figure(change.written).whole(intl),
            match change.trend {
                Trend::Rises | Trend::Flat => GREEN_50,
                Trend::Falls => RED_60,
            },
        ),
        None => (Reading::Missing, TITLE),
    };
    block(
        intl,
        label::btc_change(intl),
        value,
        metrics,
        color,
        FontWeight::BOLD,
    )
}

// The header sparkline. Returns an empty fixed-width column when the series has
// too few points to draw, so the price column keeps its grid slot whether or not
// the history has loaded.
fn price_chart(history: &[f64], width: f32, height: f32) -> Node {
    let line = chart::series_points(history, width, height, CHART_INSET);
    if line.len() < 2 {
        return fixed_width(width);
    }
    let (color, top_alpha) = if chart::is_rising(history) {
        (CHART_UP, CHART_UP_TOP_ALPHA)
    } else {
        (CHART_DOWN, CHART_DOWN_TOP_ALPHA)
    };
    let mut area = line.clone();
    area.push((width, height));
    area.push((0.0, height));
    canvas(
        props!(width: width, height: height),
        [
            fill!(area, linear: (color.with_alpha(top_alpha), color.with_alpha(0.0)), smooth),
            path!(line, stroke: CHART_STROKE, color: color, smooth),
        ],
    )
}

fn info_overload_header(
    intl: &Intl,
    public: &PublicData,
    show_price_graph: bool,
    metrics: layout::BlockLayout,
) -> Node {
    let mut blocks = vec![bitcoin_change(intl, public.btc_change_24h, metrics)];
    if show_price_graph {
        blocks.push(price_chart(
            &public.btc_price_history,
            metrics.block_width,
            metrics.block_height,
        ));
    }
    blocks.push(text(
        format::money(public.btc_price).into_text(intl),
        style!(
            size: BTC_PRICE_SIZE,
            weight: FontWeight::BOLD,
            color: WHITE,
            width: metrics.block_width
        ),
    ));

    col(
        props!(background: GRAY_100),
        [
            fixed_height(18.0),
            block_row(blocks, metrics),
            fixed_height(18.0),
        ],
    )
}

fn info_overload_primary_row(
    intl: &Intl,
    miner: &MinerData,
    public: &PublicData,
    fields: layout::InfoOverloadFields,
    metrics: layout::BlockLayout,
) -> Node {
    let block = |name: String, value: Reading| text_block(intl, name, value, metrics);
    let mut blocks = vec![
        block(label::hashrate(intl), hashrate(miner)),
        block(label::power_consumption_in_block(intl), power(miner)),
    ];
    if fields.grid_columns > 2 {
        blocks.push(block(
            label::block_height(intl),
            format::count(public.block_height),
        ));
    }
    block_row(blocks, metrics)
}

fn info_overload_difficulty_row(
    intl: &Intl,
    public: &PublicData,
    metrics: layout::BlockLayout,
) -> Node {
    let block = |name: String, value: Reading| text_block(intl, name, value, metrics);
    let epoch = format_message!(
        intl,
        default_message: "Epoch Progress",
        description: "Miner Info widgets, the label above how much of Bitcoin's difficulty epoch has passed, a percentage; about 130 pixels wide at most",
    );
    block_row(
        vec![
            block(
                label::estimated_adjustment(intl),
                format::signed_percent(public.est_diff_adjust, 2),
            ),
            block(
                label::previous_adjustment(intl),
                format::signed_percent(public.prev_diff_adjust, 2),
            ),
            block(epoch, epoch_progress(public)),
        ],
        metrics,
    )
}

fn info_overload_bottom_row(
    intl: &Intl,
    miner: &MinerData,
    public: &PublicData,
    fields: layout::InfoOverloadFields,
    metrics: layout::BlockLayout,
) -> Node {
    let block = |name: String, value: Reading| text_block(intl, name, value, metrics);
    let mut blocks = vec![block(label::uptime(intl), format::uptime(miner.uptime))];
    if fields.show_fee_percent {
        blocks.push(block(label::fees(intl), fees(public)));
    }
    if fields.show_hashvalue {
        blocks.push(block(
            label::hashvalue(intl),
            format::hashvalue(public.hashvalue),
        ));
    }
    // Whatever the primary row had no column for lands here,
    // so the narrow grid drops no reading.
    // Keyed on the same count that dropped it,
    // or the two rows could disagree and draw it twice.
    if fields.grid_columns <= 2 {
        blocks.push(block(
            label::block_height(intl),
            format::count(public.block_height),
        ));
    }
    block_row(blocks, metrics)
}

fn epoch_progress(public: &PublicData) -> Reading {
    format::reading(public.epoch_progress, |progress| progress.figure(0))
}

fn fees(public: &PublicData) -> Reading {
    format::approximate_percent(public.avg_fee_share, 1)
}

#[must_use]
pub fn info_overload(intl: &Intl, miner: &MinerData, public: &PublicData) -> Node {
    let fields = layout::info_overload_fields(Panel::Small);
    let metrics = layout::info_overload_layout(Panel::Small);
    let mut rows = vec![info_overload_primary_row(
        intl, miner, public, fields, metrics,
    )];
    if fields.show_difficulty_row {
        rows.push(info_overload_difficulty_row(intl, public, metrics));
    }
    rows.push(info_overload_bottom_row(
        intl, miner, public, fields, metrics,
    ));

    col(
        props!(background: BACKGROUND),
        [
            info_overload_header(intl, public, fields.show_price_graph, metrics),
            space_between_rows(rows, metrics),
        ],
    )
}

#[cfg(test)]
mod tests {
    use bmc_wasm_sdk::wasm_test;

    use super::test_support::english;
    use super::*;

    /// The change's text and the colour it is drawn in.
    fn drawn(change: Availability<Ratio>) -> (String, Color) {
        let block = bitcoin_change(
            &english(),
            change,
            layout::info_overload_layout(Panel::Small),
        );
        let Node::Column(_, parts) = block else {
            panic!("BUG: a block is a column");
        };
        let Some(Node::Paragraph {
            base_style, spans, ..
        }) = parts.get(1)
        else {
            panic!("BUG: a block's value follows its name");
        };
        let text = spans
            .iter()
            .map(|span| span.text().unwrap_or_default())
            .collect();
        (text, base_style.color)
    }

    fn percent(value: f64) -> Availability<Ratio> {
        Availability::Available(Ratio::from_percent(value))
    }

    #[wasm_test]
    fn a_loss_that_rounds_to_zero_is_drawn_as_zero_is() {
        assert_eq!(drawn(percent(-0.003)), drawn(percent(0.0)));
    }

    #[wasm_test]
    fn a_change_is_coloured_as_it_reads() {
        assert_eq!(drawn(percent(1.82)).1, GREEN_50);
        assert_eq!(drawn(percent(-0.77)).1, RED_60);
        assert_eq!(drawn(Availability::Unavailable).1, TITLE);
    }

    #[wasm_test]
    fn a_change_the_language_cannot_write_is_drawn_as_a_missing_one() {
        assert_eq!(drawn(percent(f64::NAN)), drawn(Availability::Unavailable));
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    use bmc_wasm_sdk::{Intl, Node};

    /// Words every message in English, having no files.
    pub(crate) fn english() -> Intl {
        Intl::__with_files(&[], None)
    }

    /// Every paragraph's text, top down.
    pub(crate) fn texts(node: &Node) -> Vec<String> {
        let mut out = Vec::new();
        collect_texts(node, &mut out);
        out
    }

    fn collect_texts(node: &Node, out: &mut Vec<String>) {
        match node {
            Node::Column(_, children) | Node::Row(_, children) | Node::Center(_, children) => {
                for child in children {
                    collect_texts(child, out);
                }
            }
            Node::Paragraph { spans, .. } => {
                out.push(
                    spans
                        .iter()
                        .map(|span| span.text().unwrap_or_default())
                        .collect(),
                );
            }
            _ => {}
        }
    }
}
