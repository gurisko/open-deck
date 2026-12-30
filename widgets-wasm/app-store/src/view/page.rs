//! A widget's page: its screenshots, swiped sideways, what it is, and its one button.

use bmc_forge_ui::framed_screen::{BEZEL, FramedScreen};
use bmc_forge_ui::pill_button::{Emphasis, HEIGHT as BUTTON_HEIGHT};
use bmc_forge_ui::spacing::{BLOCK_GAP, GAP_SMALL, SCREEN_MARGIN};
use bmc_forge_ui::{Theme, TypeRole};
use bmc_wasm_sdk::store::InstallableWidget;
use bmc_wasm_sdk::{Draw, Node, col, format_message, props, row, touchable};

use super::{
    ACTION_KEY, CONTENT_HEIGHT, HEIGHT, SHOTS_KEY, Store, TOP_BAR, Tab, WIDTH, bar, line,
    paragraph, words,
};
use crate::catalogue;

/// The screenshot's size on the page: half the screen it was taken of.
pub const SHOT_WIDTH: f32 = 640.0;
pub const SHOT_HEIGHT: f32 = 240.0;
/// The screenshot in its bezel, as [`FramedScreen::size`] gives it.
const FRAME_WIDTH: f32 = SHOT_WIDTH + 2.0 * BEZEL;
const FRAME_HEIGHT: f32 = SHOT_HEIGHT + 2.0 * BEZEL;
const DOT: f32 = 10.0;
const DETAILS_X: f32 = SCREEN_MARGIN + FRAME_WIDTH + SCREEN_MARGIN;
const DETAILS_WIDTH: f32 = WIDTH - DETAILS_X - SCREEN_MARGIN;
/// How far down the description runs before the details under it.
const DESCRIPTION_HEIGHT: f32 = 120.0;

impl Store<'_> {
    pub(super) fn page_view(&self, package: &str) -> Vec<Node> {
        let Some(widget) = self
            .widgets()
            .iter()
            .find(|widget| widget.package == package)
        else {
            return self.tab_view(Tab::Discover);
        };
        vec![
            self.screenshots(widget),
            self.details(widget),
            bar(self.theme, vec![self.back_button()], Vec::new()),
        ]
    }

    fn screenshots(&self, widget: &InstallableWidget) -> Node {
        let shots = &widget.screenshots;
        let shown = self.shot.min(shots.len().saturating_sub(1));
        let picture = shots.get(shown).and_then(|shot| (self.image)(&shot.full));
        let picture_area = col(
            props!(width: FRAME_WIDTH, height: FRAME_HEIGHT),
            [
                FramedScreen {
                    bitmap: picture,
                    width: SHOT_WIDTH,
                    height: SHOT_HEIGHT,
                }
                .view(self.theme),
                touchable(
                    SHOTS_KEY,
                    props!(inset_top: 0.0, inset_left: 0.0, width: FRAME_WIDTH, height: FRAME_HEIGHT),
                    Vec::<Draw>::new(),
                ),
            ],
        );
        let mut column = vec![picture_area];
        if shots.len() > 1 {
            column.push(dots(self.theme, shots.len(), shown));
        }
        col(
            props!(inset_top: TOP_BAR, inset_left: SCREEN_MARGIN, width: FRAME_WIDTH, gap: BLOCK_GAP),
            column,
        )
    }

    fn details(&self, widget: &InstallableWidget) -> Node {
        let intl = self.intl;
        let scheme = &self.theme.scheme;
        let category = words::category_title(intl, catalogue::shelf_category(widget));
        let kind = format_message!(
            intl,
            default_message: "{category} · {version}",
            description: "App Store, under the widget's name on its page: its category, such as Sport, and the version the store offers, such as 1.4.0",
            values: { category: category, version: widget.version.as_str() },
        );
        let mut facts = Vec::new();
        if !widget.changes.is_empty() {
            facts.push(format_message!(
                intl,
                default_message: "New in this version: {changes}",
                description: "App Store, a line on a widget's page; changes is the store's own short note of what the version changed, such as 2027 calendar",
                values: { changes: widget.changes.as_str() },
            ));
        }
        if let Some(size) = widget.size_bytes.and_then(words::size) {
            facts.push(format_message!(
                intl,
                default_message: "Size: {size}",
                description: "App Store, a line on a widget's page: how much the widget takes on the Deck, such as 1.4 MB",
                values: { size: size },
            ));
        }
        if !widget.source.is_empty() {
            facts.push(format_message!(
                intl,
                default_message: "Source: {source}",
                description: "App Store, a line on a widget's page: where the widget's source code lives, a web address without its https:// such as github.com/BraiinsForge/bmc-main/tree/…",
                values: { source: catalogue::source_label(&widget.source) },
            ));
        }
        let mut children = vec![
            line(TypeRole::HEADLINE.style(scheme.on_surface), &widget.name),
            line(TypeRole::CAPTION.style(scheme.on_surface_variant), &kind),
            col(
                props!(height: DESCRIPTION_HEIGHT, width: DETAILS_WIDTH),
                [paragraph(
                    TypeRole::BODY_SMALL.style(scheme.on_surface),
                    &widget.description,
                    DETAILS_WIDTH,
                )],
            ),
        ];
        children.extend(
            facts
                .iter()
                .map(|fact| line(TypeRole::CAPTION.style(scheme.on_surface_variant), fact)),
        );
        let mut layers = vec![col(
            props!(inset_top: TOP_BAR, inset_left: DETAILS_X, width: DETAILS_WIDTH, gap: GAP_SMALL),
            children,
        )];
        if let Some(label) = words::action_label(intl, catalogue::action(widget)) {
            layers.push(row(
                props!(
                    inset_top: HEIGHT - SCREEN_MARGIN - BUTTON_HEIGHT,
                    inset_left: DETAILS_X,
                ),
                [self.action_button(&widget.package, &label, ACTION_KEY, Emphasis::Filled)],
            ));
        }
        col(
            props!(width: WIDTH, height: CONTENT_HEIGHT + TOP_BAR),
            layers,
        )
    }
}

/// Which of `count` screenshots shows.
fn dots(theme: &Theme, count: usize, shown: usize) -> Node {
    let draws = (0..count).map(|at| {
        #[expect(
            clippy::cast_precision_loss,
            reason = "a widget has a handful of screenshots"
        )]
        let x = at as f32 * (DOT + GAP_SMALL) + DOT / 2.0;
        let color = if at == shown {
            theme.scheme.on_surface
        } else {
            theme.scheme.outline_variant
        };
        Draw::circle(x, DOT / 2.0, DOT / 2.0, color)
    });
    #[expect(
        clippy::cast_precision_loss,
        reason = "a widget has a handful of screenshots"
    )]
    let width = count as f32 * (DOT + GAP_SMALL);
    row(
        props!(width: SHOT_WIDTH, justify_content: bmc_wasm_sdk::Justify::Center),
        [bmc_wasm_sdk::canvas(
            props!(width: width, height: DOT),
            draws,
        )],
    )
}
