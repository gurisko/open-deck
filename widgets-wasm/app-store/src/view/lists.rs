//! Installed and Updates: a row per widget, each with its one button, scrolled up and down.
//!
//! The rows lie under the scroll area's touch area, so the live widget places a tap
//! on a row and its button with [`list_hit`].

use core::ops::Range;

use bmc_forge_ui::pill_button::Emphasis;
use bmc_forge_ui::shape::{RADIUS_LARGE, RADIUS_SMALL};
use bmc_forge_ui::spacing::{BLOCK_GAP, GAP_SMALL, SCREEN_MARGIN};
use bmc_forge_ui::{RemoteImage, ScrollArea, TypeRole};
use bmc_wasm_sdk::store::InstallableWidget;
use bmc_wasm_sdk::{CrossAlign, Justify, Node, canvas, col, format_message, props, row};

use super::{CONTENT_HEIGHT, SCROLL_KEY, Store, WIDTH, centred, line, words};
use crate::catalogue::{self, Action};

/// From one row's top to the next's: a raised tile and the gap under it.
pub const ROW_HEIGHT: f32 = 96.0;
const ROW_GAP: f32 = GAP_SMALL;
/// The space a row's button stands in at its end, whatever its label's length.
pub const BUTTON_SLOT: f32 = 200.0;
const THUMB_WIDTH: f32 = 128.0;
const THUMB_HEIGHT: f32 = 48.0;
const FIRST_ROW: f32 = GAP_SMALL;

/// Where a tap on a list landed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ListHit {
    pub row: usize,
    pub on_button: bool,
}

/// How tall a list of `rows` stands.
#[must_use]
pub fn list_content_height(rows: usize) -> f32 {
    #[expect(
        clippy::cast_precision_loss,
        reason = "a list has far fewer than 2^24 rows"
    )]
    let rows = rows as f32;
    FIRST_ROW + rows * ROW_HEIGHT
}

/// The row of `rows` under a point of the scrolled content, and whether it is on its button;
/// `None` in the gap between two rows.
#[must_use]
pub fn list_hit((x, y): (f32, f32), rows: usize) -> Option<ListHit> {
    let from_first = y - FIRST_ROW;
    if from_first < 0.0 {
        return None;
    }
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a non-negative point within a list of few rows"
    )]
    let row = (from_first / ROW_HEIGHT) as usize;
    let in_the_gap = from_first % ROW_HEIGHT >= ROW_HEIGHT - ROW_GAP;
    (row < rows && !in_the_gap).then_some(ListHit {
        row,
        on_button: x >= button_slot_x() && x < WIDTH - SCREEN_MARGIN - BLOCK_GAP,
    })
}

/// The rows of `rows` that show at least in part with the list scrolled by `scroll`.
#[must_use]
pub fn visible_rows(rows: usize, scroll: f32) -> Range<usize> {
    super::discover::span(0..rows, |at| {
        #[expect(
            clippy::cast_precision_loss,
            reason = "a list has far fewer than 2^24 rows"
        )]
        let top = FIRST_ROW + *at as f32 * ROW_HEIGHT;
        top + ROW_HEIGHT > scroll && top < scroll + CONTENT_HEIGHT
    })
}

fn button_slot_x() -> f32 {
    WIDTH - SCREEN_MARGIN - BLOCK_GAP - BUTTON_SLOT
}

/// Which list a row stands in, which decides its second line and its button.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Installed,
    Updates,
}

impl Store<'_> {
    pub(super) fn installed(&self, widgets: &[InstallableWidget]) -> Node {
        let picked = catalogue::installed_widgets(widgets);
        if picked.is_empty() {
            let intl = self.intl;
            let words = format_message!(
                intl,
                default_message: "No widgets are installed.",
                description: "App Store, the one line in the middle of the Installed tab when the Deck has no widget installed",
            );
            return centred(vec![line(
                TypeRole::BODY.style(self.theme.scheme.on_surface_variant),
                &words,
            )]);
        }
        self.list(widgets, &picked, Kind::Installed)
    }

    pub(super) fn updates(&self, widgets: &[InstallableWidget]) -> Node {
        let picked = catalogue::updates(widgets);
        if picked.is_empty() {
            let intl = self.intl;
            let words = format_message!(
                intl,
                default_message: "Every widget is up to date.",
                description: "App Store, the one line in the middle of the Updates tab when no installed widget has a newer version",
            );
            return centred(vec![line(
                TypeRole::BODY.style(self.theme.scheme.on_surface_variant),
                &words,
            )]);
        }
        self.list(widgets, &picked, Kind::Updates)
    }

    fn list(&self, widgets: &[InstallableWidget], picked: &[usize], kind: Kind) -> Node {
        let area = ScrollArea {
            width: WIDTH,
            height: CONTENT_HEIGHT,
            content_height: list_content_height(picked.len()),
            offset: self.scroll,
            indicator: self.scrolling,
            key: SCROLL_KEY,
        };
        let rows: Vec<Node> = picked
            .iter()
            .enumerate()
            .filter_map(|(at, &widget)| {
                #[expect(
                    clippy::cast_precision_loss,
                    reason = "a list has far fewer than 2^24 rows"
                )]
                let top = FIRST_ROW + at as f32 * ROW_HEIGHT;
                area.shows(top, ROW_HEIGHT)
                    .then(|| self.list_row(&widgets[widget], top, kind))
            })
            .collect();
        area.view(
            self.theme,
            col(props!(width: WIDTH, height: area.content_height), rows),
        )
    }

    fn list_row(&self, widget: &InstallableWidget, top: f32, kind: Kind) -> Node {
        let intl = self.intl;
        let scheme = &self.theme.scheme;
        let versions = match kind {
            Kind::Updates => format_message!(
                intl,
                default_message: "{installed} → {offered}",
                description: "App Store, after a widget's name in the Updates tab: the version installed and the newer one offered, such as 1.2.0 → 1.3.0",
                values: { installed: widget.installed_version.as_str(), offered: widget.version.as_str() },
            ),
            Kind::Installed => widget.installed_version.clone(),
        };
        let detail = match kind {
            Kind::Updates if !widget.changes.is_empty() => widget.changes.clone(),
            Kind::Installed if catalogue::is_built_in(&widget.package) => format_message!(
                intl,
                default_message: "Comes with the Deck",
                description: "App Store, the second line of a widget's row in the Installed tab for a widget that ships with the firmware and cannot be removed",
            ),
            Kind::Updates | Kind::Installed => widget.description.clone(),
        };
        let action = match kind {
            Kind::Updates => Action::Update,
            Kind::Installed if catalogue::action(widget) == Action::None => Action::None,
            Kind::Installed => Action::Remove,
        };
        let button = words::action_label(intl, action).map(|label| {
            self.action_button(&widget.package, &label, &widget.package, Emphasis::Tonal)
        });
        let tile = scheme.surface_container_low;
        row(
            props!(
                inset_top: top,
                inset_left: SCREEN_MARGIN,
                width: WIDTH - 2.0 * SCREEN_MARGIN,
                height: ROW_HEIGHT - ROW_GAP,
                padding: BLOCK_GAP,
                gap: BLOCK_GAP,
                background: tile,
                border_radius: RADIUS_LARGE,
                cross_align: CrossAlign::Center,
            ),
            [
                RemoteImage {
                    bitmap: widget
                        .screenshots
                        .first()
                        .and_then(|shot| (self.image)(&shot.card)),
                    width: THUMB_WIDTH,
                    height: THUMB_HEIGHT,
                    radius: RADIUS_SMALL,
                    ripple: None,
                    outlined: true,
                }
                .view_on(self.theme, tile),
                col(
                    props!(flex: 1.0, gap: 4.0),
                    [
                        row(
                            props!(gap: GAP_SMALL, cross_align: CrossAlign::End),
                            [
                                line(TypeRole::TITLE.style(scheme.on_surface), &widget.name),
                                line(
                                    TypeRole::CAPTION.style(scheme.on_surface_variant),
                                    &versions,
                                ),
                            ],
                        ),
                        line(
                            TypeRole::BODY_SMALL.style(scheme.on_surface_variant),
                            &detail,
                        ),
                    ],
                ),
                row(
                    props!(width: BUTTON_SLOT, justify_content: Justify::End),
                    button.map_or_else(|| vec![canvas(props!(), [])], |button| vec![button]),
                ),
            ],
        )
    }
}
