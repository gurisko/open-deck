use bmc_wasm_sdk::{
    CrossAlign, Draw, Fill, Justify, Node, ViewportShape, WidgetViewport, wasm_test,
};

use super::{Card, card_view};
use crate::manifest_params::Params;

const LINK: &str = "/w/0b6f3c52-9d1e-4f7a-8c2b-5e4d3a2f1b0c";
/// The longest IPv4 address, so the code is the largest the card ever draws.
const STATION_IP: &str = "192.168.100.200";
/// The smallest tile a widget is placed in.
const SMALLEST: WidgetViewport = rectangular(317, 238);
/// Every tile the Deck gives a widget.
const TILES: [WidgetViewport; 5] = [
    rectangular(317, 238),
    rectangular(638, 238),
    rectangular(638, 480),
    rectangular(1280, 480),
    WidgetViewport {
        width: 480,
        height: 480,
        shape: ViewportShape::Round,
    },
];

const fn rectangular(width: u32, height: u32) -> WidgetViewport {
    WidgetViewport {
        width,
        height,
        shape: ViewportShape::Rectangular,
    }
}

fn params() -> Params {
    Params {
        widget_name: "Weather".to_owned(),
        link_path: LINK.to_owned(),
        scan_hint: "Scan to set up".to_owned(),
        scan_hint_compact: "Scan on the Deck's Wi-Fi".to_owned(),
        network_hint: "Use a phone on the same Wi-Fi".to_owned(),
        offline_hint: "Connect the Deck to Wi-Fi first".to_owned(),
    }
}

fn card(viewport: WidgetViewport, station_ip: &str) -> Node {
    card_view(&Card::new(viewport, &params(), station_ip))
}

/// The square canvases in `node`: the QR codes it draws.
fn codes(node: &Node) -> Vec<(f32, Vec<Draw>)> {
    match node {
        Node::Column(_, children) | Node::Row(_, children) | Node::Center(_, children) => {
            children.iter().flat_map(codes).collect()
        }
        Node::Canvas { props, draws, .. }
            if props.width > 0.0 && (props.width - props.height).abs() < f32::EPSILON =>
        {
            vec![(props.width, draws.clone())]
        }
        _ => Vec::new(),
    }
}

fn words(node: &Node) -> Vec<String> {
    match node {
        Node::Column(_, children) | Node::Row(_, children) | Node::Center(_, children) => {
            children.iter().flat_map(words).collect()
        }
        Node::Paragraph { spans, .. } => {
            vec![
                spans
                    .iter()
                    .map(|span| span.text().unwrap_or_default())
                    .collect(),
            ]
        }
        _ => Vec::new(),
    }
}

/// Whether the frame centres one group, the code and its words,
/// that sizes itself to them: a group with a width of its own
/// pads one side and leaves the pair off centre.
fn hugs_its_content(frame: &Node) -> bool {
    let Node::Column(frame_props, children) = frame else {
        return false;
    };
    let [Node::Row(group, members)] = children.as_slice() else {
        return false;
    };
    frame_props.justify_content == Justify::Center
        && frame_props.cross_align == CrossAlign::Center
        && group.width == 0.0
        && members.iter().all(|member| match member {
            Node::Column(props, _) => props.width == 0.0,
            _ => true,
        })
}

/// The side of one module of the code `draws` paints, read off the first eye's
/// hole, the one square in the surface colour, five modules a side.
fn module_size(draws: &[Draw]) -> f32 {
    let surface = Fill::Solid(bmc_forge_ui::Theme::default().scheme.surface);
    let hole = draws
        .iter()
        .find_map(|draw| match draw {
            Draw::Rect { w, fill, .. } if *fill == surface => Some(*w),
            _ => None,
        })
        .expect("an eye has a hole in the surface colour");
    hole / 5.0
}

/// What a phone reads off the code `draws` paints in a `side` px square.
fn scan(side: f32, draws: &[Draw]) -> String {
    let light = Fill::Solid(bmc_forge_ui::Theme::default().scheme.on_surface);
    let lit = |x: usize, y: usize| {
        #[expect(clippy::cast_precision_loss, reason = "a pixel of a small card")]
        let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
        let mut top = None;
        for draw in draws {
            if let Draw::Rect { x, y, w, h, fill } = draw
                && (*x..x + w).contains(&px)
                && (*y..y + h).contains(&py)
            {
                top = Some(*fill);
            } else if let Draw::Circle { cx, cy, r, fill } = draw
                && (px - cx).hypot(py - cy) <= *r
            {
                top = Some(*fill);
            }
        }
        top == Some(light)
    };
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a whole, positive card size"
    )]
    let side = side as usize;
    let mut image = rqrr::PreparedImage::prepare_from_bitmap(side, side, lit);
    let grids = image.detect_grids();
    let [grid] = grids.as_slice() else {
        panic!("one code on the card, found {}", grids.len());
    };
    grid.decode().expect("the code decodes").1
}

#[wasm_test(
    fuel = 2_000_000_000,
    reason = "rqrr scans the drawn code pixel by pixel"
)]
fn the_code_on_the_smallest_tile_scans_to_the_widgets_settings() {
    let codes = codes(&card(SMALLEST, STATION_IP));
    let [(side, draws)] = codes.as_slice() else {
        panic!("one code on the card, found {}", codes.len());
    };

    assert_eq!(scan(*side, draws), format!("http://{STATION_IP}{LINK}"));
}

#[wasm_test(fuel = 250_000_000, reason = "a card per tile, each encoding its code")]
fn every_tile_shows_one_code() {
    for tile in TILES {
        assert_eq!(codes(&card(tile, STATION_IP)).len(), 1, "{tile:?}");
    }
}

#[wasm_test(fuel = 250_000_000, reason = "a card per tile, each encoding its code")]
fn every_code_fits_its_tile() {
    for tile in TILES {
        let [(side, _)] = codes(&card(tile, STATION_IP))[..] else {
            panic!("one code at {tile:?}");
        };
        #[expect(clippy::cast_precision_loss, reason = "a tile's side")]
        let room = tile.height.min(tile.width) as f32;
        assert!(side <= room, "{side} px code in {tile:?}");
    }
}

#[wasm_test(fuel = 250_000_000, reason = "a card per tile, each encoding its code")]
fn every_tile_but_the_smallest_names_the_widget_and_says_where_to_scan() {
    for tile in &TILES[1..] {
        assert_eq!(
            words(&card(*tile, STATION_IP)),
            ["Weather", "Scan to set up", "Use a phone on the same Wi-Fi"],
            "{tile:?}"
        );
    }
}

#[wasm_test(fuel = 100_000_000, reason = "a card encoding its code")]
fn the_smallest_tile_gives_its_room_to_the_code_and_one_line() {
    assert_eq!(
        words(&card(SMALLEST, STATION_IP)),
        ["Scan on the Deck's Wi-Fi"]
    );
}

/// The spec's floor: a phone at arm's length locks onto modules of 4 px and more.
const MODULE_FLOOR: f32 = 4.0;

#[wasm_test(fuel = 100_000_000, reason = "a card encoding its code")]
fn the_code_on_the_smallest_tile_keeps_modules_of_at_least_4_px() {
    let codes = codes(&card(SMALLEST, STATION_IP));
    let [(_, draws)] = codes.as_slice() else {
        panic!("one code on the card, found {}", codes.len());
    };

    let module = module_size(draws);
    assert!(module >= MODULE_FLOOR, "{module} px a module");
}

#[wasm_test(fuel = 100_000_000, reason = "a card encoding its code")]
fn the_code_and_its_words_centre_together_on_a_wide_tile() {
    for tile in [rectangular(1280, 480), rectangular(638, 238)] {
        assert!(hugs_its_content(&card(tile, STATION_IP)), "{tile:?}");
    }
}

#[wasm_test]
fn without_a_station_address_the_card_asks_for_wi_fi_instead_of_a_code() {
    let offline = card(SMALLEST, "");

    assert_eq!(
        (codes(&offline).len(), words(&offline)),
        (
            0,
            vec![
                "Weather".to_owned(),
                "Connect the Deck to Wi-Fi first".to_owned()
            ]
        )
    );
}

#[wasm_test]
fn a_card_draws_within_one_frames_fuel() {
    let _ = card(rectangular(1280, 480), STATION_IP);
}
