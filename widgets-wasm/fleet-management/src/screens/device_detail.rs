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

//! One miner's read-only telemetry as a stat-tile grid,
//! opened by tapping a device's row.

use core::time::Duration;

use bmc_wasm_sdk::types::{ElectricPower, Hashrate, MiningEfficiency, Temperature};
use bmc_wasm_sdk::*;

use crate::history::{ChartPoint, ChartWindow};
use crate::screens::icons;
use crate::screens::parts::{
    BACK_CHIP, BORDER, CARD_BG, Crumb, FRAME_H, FRAME_W, GAP, LABEL, LABEL_FONT, METRIC_ICON, PAD,
    TITLE_FONT, UNAVAILABLE, VALUE_FONT, back_button, breadcrumb, icon, scaled_area_chart,
    status_glyph,
};
use crate::screens::reading::{self, Reading, value_row};
use crate::screens::words;
use crate::summary::DeviceStatus;
use crate::telemetry::DeviceTemp;
use crate::view::{CrumbTarget, crumb_click_id};

// Charts need an explicit canvas size, so derive each tile's inner dimensions
// from the frame: a 4-wide, 2-tall grid filling the body below the header.
const TILE_W: f32 = (FRAME_W - 2.0 * PAD - 3.0 * GAP) / 4.0;
const TILE_H: f32 = (FRAME_H - 2.0 * PAD - BACK_CHIP - 16.0 - GAP) / 2.0;
const CHART_W: f32 = TILE_W - 2.0;
const CHART_H: f32 = TILE_H - 2.0;

const TILE_GAP: f32 = 24.0;
// Sized so the longest state, "Login rejected", fits within one tile.
const STATE_FONT: u32 = TITLE_FONT;
const STATE_ICON: f32 = 24.0;

#[derive(Debug)]
pub struct DeviceDetailData {
    pub fleet_name: String,
    pub model: String,
    pub hostname: String,
    pub ip: String,
    pub mac: Option<String>,
    pub state: DeviceStatus,
    pub hashrate: Option<Hashrate>,
    pub hashrate_series: Vec<Vec<ChartPoint>>,
    pub window: ChartWindow,
    pub nominal_hashrate: Option<Hashrate>,
    pub power: Option<ElectricPower>,
    pub efficiency: Option<MiningEfficiency>,
    pub uptime: Option<Duration>,
    pub temperature: Option<DeviceTemp>,
}

#[must_use]
pub fn device_detail_view(intl: &Intl, d: &DeviceDetailData) -> Node {
    let uptime = format_message!(
        intl,
        default_message: "Uptime",
        description: "Fleet Management widget, the label of how long one miner has been running, in a tile; about 260 pixels wide at most, at 20 pixels high",
    );
    col(
        props!(background: BLACK, width: FRAME_W, height: FRAME_H, padding: PAD, gap: 16.0),
        [
            header(&d.fleet_name, &d.model, &d.hostname),
            col(
                props!(gap: GAP, flex: 1.0),
                [
                    row(
                        props!(gap: GAP, flex: 1.0),
                        [
                            ip_mac_tile(intl, &d.ip, d.mac.as_deref()),
                            state_tile(intl, d.state),
                            chart_tile(
                                &words::hashrate(intl),
                                &reading::hashrate(d.hashrate).text(),
                                scaled_area_chart(
                                    &d.hashrate_series,
                                    d.window,
                                    CHART_W,
                                    CHART_H,
                                    0.42,
                                    nominal_ths(d.nominal_hashrate),
                                    false,
                                ),
                            ),
                            nominal_tile(intl, d.nominal_hashrate),
                        ],
                    ),
                    row(
                        props!(gap: GAP, flex: 1.0),
                        [
                            metric_tile(
                                &words::power(intl),
                                &icons::STAT_POWER,
                                &reading::power(d.power),
                            ),
                            metric_tile(
                                &words::efficiency(intl),
                                &icons::STAT_EFFICIENCY,
                                &reading::efficiency(d.efficiency, 2),
                            ),
                            metric_tile(&uptime, &icons::STAT_TIME, &reading::uptime(d.uptime)),
                            temp_tile(intl, d.temperature),
                        ],
                    ),
                ],
            ),
        ],
    )
}

fn header(fleet_name: &str, model: &str, hostname: &str) -> Node {
    row(
        props!(height: BACK_CHIP, cross_align: CrossAlign::Center, gap: 16.0),
        [
            back_button(BACK_CHIP),
            breadcrumb(&[
                Crumb {
                    label: fleet_name,
                    click_id: Some(crumb_click_id(CrumbTarget::Fleet)),
                },
                Crumb {
                    label: model,
                    click_id: Some(crumb_click_id(CrumbTarget::Model)),
                },
                Crumb {
                    label: hostname,
                    click_id: None,
                },
            ]),
        ],
    )
}

// A flex tile: border-sim frame around a centred content column.
fn tile(children: Vec<Node>) -> Node {
    col(
        props!(background: BORDER, flex: 1.0, padding: 1.0),
        [center(
            props!(background: CARD_BG, flex: 1.0),
            [col(
                props!(gap: TILE_GAP, cross_align: CrossAlign::Center),
                children,
            )],
        )],
    )
}

fn label_row(label: &str, svg: &Svg) -> Node {
    row(
        props!(gap: 8.0, cross_align: CrossAlign::Center),
        [
            text(label, style!(size: LABEL_FONT, color: LABEL)),
            icon(svg, METRIC_ICON, LABEL),
        ],
    )
}

fn metric_tile(label: &str, svg: &Svg, value: &Reading) -> Node {
    tile(vec![label_row(label, svg), value_row(value)])
}

// IP over MAC, both at label size;
// MAC is an em dash when the API omits it.
fn ip_mac_tile(intl: &Intl, ip: &str, mac: Option<&str>) -> Node {
    let line = |s: &str| {
        text(
            s,
            style!(size: LABEL_FONT, weight: FontWeight::SEMIBOLD, color: WHITE),
        )
    };
    tile(vec![
        label_row(&words::addresses(intl), &icons::STAT_NETWORK),
        col(
            props!(gap: 8.0, cross_align: CrossAlign::Center),
            [line(ip), line(mac.unwrap_or(UNAVAILABLE))],
        ),
    ])
}

fn state_tile(intl: &Intl, state: DeviceStatus) -> Node {
    let (svg, color, label) = status_glyph(intl, state);
    tile(vec![
        text(
            words::miner_state(intl),
            style!(size: LABEL_FONT, color: LABEL),
        ),
        row(
            props!(gap: 8.0, cross_align: CrossAlign::Center),
            [
                icon(svg, STATE_ICON, color),
                text(
                    label,
                    style!(size: STATE_FONT, weight: FontWeight::SEMIBOLD, color: WHITE),
                ),
            ],
        ),
    ])
}

// Nameplate TH/s for the chart ceiling; `None` when unknown.
#[expect(
    clippy::cast_possible_truncation,
    reason = "a chart ceiling is fine at f32 precision"
)]
pub(crate) fn nominal_ths(nominal: Option<Hashrate>) -> Option<f32> {
    let ths = nominal?.as_terahashes_per_second() as f32;
    (ths > 0.0).then_some(ths)
}

// Nominal is a static nameplate, so it shows as a value, not a time chart.
// Shown even for an unreachable device
// — it is a spec, not a live reading.
fn nominal_tile(intl: &Intl, nominal: Option<Hashrate>) -> Node {
    let label = format_message!(
        intl,
        default_message: "Nominal Hashrate",
        description: "Fleet Management widget, the label of the hashrate one miner is rated for, in a tile; about 260 pixels wide at most, at 20 pixels high",
    );
    tile(vec![
        text(label, style!(size: LABEL_FONT, color: LABEL)),
        value_row(&reading::hashrate(nominal)),
    ])
}

// label + hero value over a pre-built chart
fn chart_tile(label: &str, value: &str, mut draws: Vec<Draw>) -> Node {
    draws.push(Draw::text(
        CHART_W / 2.0,
        CHART_H / 2.0 - 20.0,
        label,
        style!(size: LABEL_FONT, color: LABEL, align: TextAlign::Center, valign: VerticalAlign::Center),
    ));
    draws.push(Draw::text(
        CHART_W / 2.0,
        CHART_H / 2.0 + 16.0,
        value,
        style!(size: VALUE_FONT, weight: FontWeight::SEMIBOLD, color: WHITE, align: TextAlign::Center, valign: VerticalAlign::Center),
    ));
    col(
        props!(background: BORDER, flex: 1.0, padding: 1.0),
        [col(
            props!(background: CARD_BG, flex: 1.0),
            [canvas(props!(width: CHART_W, height: CHART_H), draws)],
        )],
    )
}

// Honest temperature: one value for a single sensor, Avg/Min/Max for a spread.
fn temp_tile(intl: &Intl, temp: Option<DeviceTemp>) -> Node {
    let single = |t: Option<Temperature>| {
        let label = format_message!(
            intl,
            default_message: "Temp",
            description: "Fleet Management widget, the label of one miner's temperature, in a tile; about 260 pixels wide at most, at 20 pixels high",
        );
        tile(vec![
            label_row(&label, &icons::STAT_TEMP),
            value_row(&reading::temperature(t)),
        ])
    };
    match temp {
        None => single(None),
        Some(DeviceTemp::Single(t)) => single(Some(t)),
        Some(DeviceTemp::Spread { min, avg, max }) => tile(vec![
            row(
                props!(gap: 20.0, cross_align: CrossAlign::Center),
                [
                    temp_head(&words::average_temperature(intl)),
                    temp_head(&words::lowest_temperature(intl)),
                    temp_head(&words::highest_temperature(intl)),
                ],
            ),
            row(
                props!(gap: 8.0, cross_align: CrossAlign::Center),
                [temp_value(avg), temp_value(min), temp_value(max)],
            ),
        ]),
    }
}

fn temp_head(label: &str) -> Node {
    row(
        props!(gap: 8.0, cross_align: CrossAlign::Center),
        [
            text(label, style!(size: LABEL_FONT, color: LABEL)),
            icon(&icons::STAT_TEMP, METRIC_ICON, LABEL),
        ],
    )
}

fn temp_value(t: Temperature) -> Node {
    value_row(&reading::temperature(Some(t)))
}
