//! The card's layout, off-device as on it.

#[cfg(test)]
mod tests;

use bmc_forge_ui::{QrCard, Theme, TypeRole};
use bmc_wasm_sdk::{
    Color, CrossAlign, Justify, Node, TextAlign, TextOverflow, ViewportShape, WidgetViewport, col,
    props, row, text,
};

use crate::manifest_params::Params;

/// The largest code a tile gets: a bigger one scans no better and crowds the words.
const QR_MAX: f32 = 300.0;
/// The widest a line beside the code runs before it ellipsises.
const WORDS_MAX: f32 = 400.0;

/// Everything the card draws from.
#[derive(Debug, Clone, PartialEq)]
pub struct Card<'a> {
    pub viewport: WidgetViewport,
    pub widget_name: &'a str,
    pub scan_hint: &'a str,
    /// The one line the smallest tile has room for, in place of the name and both hints.
    pub scan_hint_compact: &'a str,
    pub network_hint: &'a str,
    pub offline_hint: &'a str,
    /// Where the QR code leads; `None` while the Deck is on no Wi-Fi a phone can reach.
    pub url: Option<String>,
}

impl<'a> Card<'a> {
    /// The card for `params`, leading to the Deck at `station_ip`, empty while it has none.
    #[must_use]
    pub fn new(viewport: WidgetViewport, params: &'a Params, station_ip: &str) -> Self {
        let url = (!station_ip.is_empty() && !params.link_path.is_empty()).then(|| {
            let mut url = String::from("http://");
            url.push_str(station_ip);
            url.push_str(&params.link_path);
            url
        });
        Self {
            viewport,
            widget_name: &params.widget_name,
            scan_hint: &params.scan_hint,
            scan_hint_compact: &params.scan_hint_compact,
            network_hint: &params.network_hint,
            offline_hint: &params.offline_hint,
            url,
        }
    }
}

/// How the card arranges itself in a tile.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Layout {
    /// The code beside the words rather than between them.
    side_by_side: bool,
    /// The code and one line under it, the tile too small for more.
    compact: bool,
    margin: f32,
    gap: f32,
    name: TypeRole,
    hint: TypeRole,
    qr: f32,
}

impl Layout {
    fn for_viewport(viewport: WidgetViewport) -> Self {
        let (width, height) = (px(viewport.width), px(viewport.height));
        if viewport.shape == ViewportShape::Round {
            return Self {
                side_by_side: false,
                compact: false,
                margin: 0.0,
                gap: 12.0,
                name: TypeRole::TITLE,
                hint: TypeRole::BODY_SMALL,
                qr: 220.0,
            };
        }
        let small = height < 300.0;
        let margin = if small { 12.0 } else { 24.0 };
        let (name, hint) = if small {
            (TypeRole::CAPTION, TypeRole::CAPTION_SMALL)
        } else {
            (TypeRole::TITLE, TypeRole::BODY_SMALL)
        };
        let gap = if small { 6.0 } else { 16.0 };
        let side_by_side = width >= 2.0 * height;
        let compact = small && !side_by_side;
        let qr = if side_by_side {
            height - 2.0 * margin
        } else if compact {
            height - 2.0 * margin - line(hint) - gap
        } else {
            height - 2.0 * margin - line(name) - 2.0 * line(hint) - 3.0 * gap
        };
        Self {
            side_by_side,
            compact,
            margin,
            gap,
            name: if side_by_side { TypeRole::TITLE } else { name },
            hint: if side_by_side {
                TypeRole::BODY_SMALL
            } else {
                hint
            },
            qr: qr.min(QR_MAX),
        }
    }
}

/// The card for `card`.
#[must_use]
pub fn card_view(card: &Card<'_>) -> Node {
    let theme = Theme::default();
    let scheme = theme.scheme;
    let layout = Layout::for_viewport(card.viewport);
    let width = px(card.viewport.width);
    let Some(url) = card.url.as_deref() else {
        return frame(
            card,
            [col(
                props!(gap: layout.gap, cross_align: CrossAlign::Center),
                [
                    words(
                        card.widget_name,
                        layout.name,
                        scheme.on_surface,
                        width,
                        &layout,
                    ),
                    words(
                        card.offline_hint,
                        layout.hint,
                        scheme.on_surface_variant,
                        width,
                        &layout,
                    ),
                ],
            )],
        );
    };
    let code = QrCard {
        payload: Some(url),
        size: layout.qr,
    }
    .view(&theme);
    if layout.side_by_side {
        let room = (width - layout.qr - 3.0 * layout.margin).min(WORDS_MAX);
        let beside = |content, role, color| line_of(content, role, color, room, TextAlign::Left);
        return frame(
            card,
            [row(
                props!(gap: layout.margin, cross_align: CrossAlign::Center),
                [
                    code,
                    col(
                        props!(gap: layout.gap),
                        [
                            beside(card.widget_name, layout.name, scheme.on_surface),
                            beside(card.scan_hint, layout.hint, scheme.on_surface_variant),
                            beside(card.network_hint, layout.hint, scheme.on_surface_variant),
                        ],
                    ),
                ],
            )],
        );
    }
    let under = |content, role, color| words(content, role, color, width, &layout);
    if layout.compact {
        return frame(
            card,
            [col(
                props!(gap: layout.gap, cross_align: CrossAlign::Center),
                [
                    code,
                    under(
                        card.scan_hint_compact,
                        layout.hint,
                        scheme.on_surface_variant,
                    ),
                ],
            )],
        );
    }
    frame(
        card,
        [col(
            props!(gap: layout.gap, cross_align: CrossAlign::Center),
            [
                under(card.widget_name, layout.name, scheme.on_surface),
                code,
                under(card.scan_hint, layout.hint, scheme.on_surface_variant),
                under(card.network_hint, layout.hint, scheme.on_surface_variant),
            ],
        )],
    )
}

/// The tile, its content centred both ways on the surface.
fn frame<const N: usize>(card: &Card<'_>, children: [Node; N]) -> Node {
    col(
        props!(
            width: px(card.viewport.width),
            height: px(card.viewport.height),
            cross_align: CrossAlign::Center,
            justify_content: Justify::Center,
            background: Theme::default().scheme.surface,
        ),
        children,
    )
}

/// One centred line of `role` across the tile, its margins left out.
fn words(content: &str, role: TypeRole, color: Color, width: f32, layout: &Layout) -> Node {
    let room = if layout.margin > 0.0 {
        width - 2.0 * layout.margin
    } else {
        // The round face's widest chord at the words' height.
        width * 0.7
    };
    line_of(content, role, color, room, TextAlign::Center)
}

fn line_of(content: &str, role: TypeRole, color: Color, width: f32, align: TextAlign) -> Node {
    let mut style = role.style(color);
    style.line_height = 1.0;
    style.align = align;
    style.max_width = whole(width);
    style.text_overflow = TextOverflow::Ellipsis;
    text(content.to_owned(), style)
}

/// A line's height at `line_height: 1.0`.
fn line(role: TypeRole) -> f32 {
    px(role.size)
}

#[expect(
    clippy::cast_precision_loss,
    reason = "a tile's side, a few hundred px"
)]
fn px(value: u32) -> f32 {
    value as f32
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a width inside a tile, positive and a few hundred px"
)]
fn whole(value: f32) -> u32 {
    value.max(0.0) as u32
}
