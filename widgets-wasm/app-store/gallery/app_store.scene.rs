//! The App Store's screens over the mock catalogue: each screen the knobs pick,
//! scrolled, searched, with a request out or a notice, or with the store unreachable.

use app_store::mock;
use app_store::view::{
    CARD, Icons, Listing, Pending, Screen, Store, Tab, keyboard_height, search_keyboard,
    shelf_geometry,
};
use bmc_forge_ui::Theme;
use bmc_forge_ui::keyboard::layout::QWERTY_US;
use bmc_forge_ui::keyboard::{KeySet, KeyboardIcons, KeyboardTheme, KeyboardTree};
use bmc_gallery::prelude::*;

scene_meta! { title: "Widgets / App Store" }

/// The mock catalogue's pictures: the store's committed screenshots and the weather preview.
/// The space widgets have none, so their cards show the placeholder they wait behind.
const PICTURES: [(&str, Bitmap); 5] = [
    (
        "formula-1-race",
        include_bitmap!("app-store/screenshots/widget-formula-1/race.png"),
    ),
    (
        "formula-1-next-race",
        include_bitmap!("app-store/screenshots/widget-formula-1/next-race.png"),
    ),
    (
        "formula-1-driver",
        include_bitmap!("app-store/screenshots/widget-formula-1/driver.png"),
    ),
    (
        "nameday-names",
        include_bitmap!("app-store/screenshots/widget-nameday/names.png"),
    ),
    (
        "weather-full",
        include_bitmap!("assets/mock-widget-previews/weather-full.png"),
    ),
];

const SCREENS: [&str; 8] = [
    "Discover",
    "Installed",
    "Updates",
    "Search, typing",
    "Search, done",
    "Page",
    "Unreachable",
    "Loading",
];
const PACKAGES: [&str; 4] = [
    "widget-formula-1",
    "widget-nameday",
    "widget-weather",
    "widget-clock",
];

/// The registered picture a mock URL names.
fn picture(url: &str) -> Option<BitmapId> {
    PICTURES.iter().find_map(|(name, bitmap)| {
        let shot = mock::screenshot(name);
        (url == shot.full || url == shot.card).then(|| ensure_bitmap_registered(bitmap))?
    })
}

#[scene(default)]
fn app_store(ctx: &mut SceneCtx, ui: &mut Ui) {
    let screen_at = ctx.radio("Screen", &SCREENS, 0).get();
    let package = PACKAGES[ctx.select("Widget", &PACKAGES, 0).get()].to_owned();
    let scrolled = ctx.slider("Scrolled (px)", 0.0, 0.0, 600.0, 10.0).get();
    let featured_cards = ctx
        .slider("Featured shelf scrolled (cards)", 0.0, 0.0, 4.0, 0.1)
        .get();
    let shot = ctx.slider("Screenshot", 0.0, 0.0, 2.0, 1.0).get();
    let query = ctx.text("Search", "space").get();
    let kept = ctx.toggle("Kept catalogue", false).get();
    let pending = ctx.toggle("Request out", false).get();
    let can_close = ctx.toggle("Opened from the tray", false).get();
    let notice = ctx.toggle("Notice", false).get();
    let up_to_date = ctx.toggle("Every widget up to date", false).get();
    ctx.node_stage(ui, Full, move || {
        let mut widgets = mock::catalogue();
        if up_to_date {
            for widget in &mut widgets {
                widget.update_available = false;
            }
        }
        let intl = app_store::intl();
        let arranged = app_store::catalogue::Arranged::of(&widgets);
        let found = app_store::catalogue::search(&widgets, &query, |slug| {
            app_store::view::words::category_title(&intl, slug)
        });
        let theme = Theme::default();
        let screen = match screen_at {
            1 => Screen::Tab(Tab::Installed),
            2 => Screen::Tab(Tab::Updates),
            3 => Screen::Search { typing: true },
            4 => Screen::Search { typing: false },
            5 => Screen::Page {
                package: package.clone(),
            },
            _ => Screen::Tab(Tab::Discover),
        };
        let listing = match screen_at {
            6 => Listing::Unreachable,
            7 => Listing::Loading,
            _ => Listing::Catalogue {
                widgets: &widgets,
                stale: kept,
            },
        };
        let featured = shelf_geometry(CARD, 5);
        let shelves = [(featured_cards * featured.pitch()).min(featured.max_offset())];
        let keyboard = matches!(screen, Screen::Search { typing: true }).then(|| {
            KeyboardTree {
                layout: &QWERTY_US,
                key_set: KeySet::Full,
                theme: &KeyboardTheme::CARBON_DARK,
                icons: KeyboardIcons::register(ensure_registered),
                width: 1_280.0,
                height: keyboard_height(),
            }
            .build(&search_keyboard(&intl, &query), None)
        });
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "the knob steps through whole screenshots"
        )]
        let shot = shot as usize;
        Store {
            intl: &intl,
            theme: &theme,
            listing,
            screen: &screen,
            icons: Icons {
                back: ensure_registered(&bmc_forge_ui::icons::ARROW_LEFT),
                search: ensure_registered(&include_svg!(
                    "widgets-wasm/app-store/assets/magnify.svg"
                )),
            },
            scroll: scrolled,
            scrolling: scrolled > 0.0,
            shelves: &shelves,
            shot,
            image: &picture,
            pending: pending.then_some(Pending {
                package: Some(package.as_str()),
                turn: 0.2,
            }),
            can_close,
            notice: notice.then_some("Nameday is up to date."),
            query: &query,
            found: &found,
            arranged: &arranged,
            keyboard,
        }
        .view()
    });
}
