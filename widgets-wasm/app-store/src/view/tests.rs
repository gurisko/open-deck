use bmc_forge_ui::Theme;
use bmc_wasm_sdk::store::InstallableWidget;
use bmc_wasm_sdk::{BitmapId, Node, interaction_keys, wasm_test};

use bmc_forge_ui::spacing::{BLOCK_GAP, SCREEN_MARGIN};

use super::*;
use crate::mock;

fn no_pictures(_: &str) -> Option<BitmapId> {
    None
}

/// The screen `screen` over `listing`, with nothing scrolled and nothing out.
fn render(listing: Listing<'_>, screen: &Screen, edit: impl FnOnce(&mut Store<'_>)) -> Node {
    let arranged = match listing {
        Listing::Catalogue { widgets, .. } => crate::catalogue::Arranged::of(widgets),
        Listing::Loading | Listing::Unreachable => crate::catalogue::Arranged::default(),
    };
    render_arranged(listing, &arranged, screen, edit)
}

/// [`render`] with `arranged` as the catalogue's layout, whatever the listing.
fn render_arranged(
    listing: Listing<'_>,
    arranged: &crate::catalogue::Arranged,
    screen: &Screen,
    edit: impl FnOnce(&mut Store<'_>),
) -> Node {
    let intl = crate::intl();
    let theme = Theme::default();
    let mut store = Store {
        intl: &intl,
        theme: &theme,
        listing,
        screen,
        icons: Icons::default(),
        scroll: 0.0,
        scrolling: false,
        shelves: &[],
        shot: 0,
        image: &no_pictures,
        pending: None,
        can_close: false,
        notice: None,
        query: "",
        found: &[],
        arranged,
        keyboard: None,
    };
    edit(&mut store);
    store.view()
}

fn live(widgets: &[InstallableWidget]) -> Listing<'_> {
    Listing::Catalogue {
        widgets,
        stale: false,
    }
}

/// Every text the tree draws, in order.
fn words(node: &Node) -> Vec<String> {
    let mut found = Vec::new();
    collect(node, &mut found);
    found
}

fn collect(node: &Node, found: &mut Vec<String>) {
    match node {
        Node::Paragraph { spans, .. } => {
            found.push(spans.iter().filter_map(|span| span.text()).collect());
        }
        Node::Column(_, children) | Node::Row(_, children) | Node::Center(_, children) => {
            for child in children {
                collect(child, found);
            }
        }
        _ => {}
    }
}

fn says(node: &Node, words_wanted: &str) -> bool {
    words(node).iter().any(|line| line == words_wanted)
}

#[wasm_test]
fn discover_opens_on_the_featured_shelf() {
    let widgets = mock::catalogue();
    let screen = Screen::Tab(Tab::Discover);
    let tree = render(live(&widgets), &screen, |_| {});
    assert_eq!(words(&tree).first().map(String::as_str), Some("Featured"));
}

#[wasm_test]
fn discover_scrolled_to_its_end_shows_the_last_category_shelf() {
    let widgets = mock::catalogue();
    let screen = Screen::Tab(Tab::Discover);
    let shelves = crate::catalogue::discover(&widgets).len();
    let end = discover_content_height(shelves, false) - CONTENT_HEIGHT;
    let tree = render(live(&widgets), &screen, |store| store.scroll = end);
    assert!(says(&tree, "Weather"), "{:?}", words(&tree));
    assert!(
        !says(&tree, "Featured"),
        "the first shelf scrolled out of view"
    );
}

/// The words of the pill that answers to `key` alone.
fn pill_words(node: &Node, key: &str) -> Option<Vec<String>> {
    let (Node::Row(_, children) | Node::Column(_, children) | Node::Center(_, children)) = node
    else {
        return None;
    };
    if matches!(node, Node::Row(..)) && interaction_keys(node) == [key] {
        return Some(words(node));
    }
    children.iter().find_map(|child| pill_words(child, key))
}

#[wasm_test]
fn the_updates_tab_holds_the_count_of_updates_waiting() {
    let widgets = mock::catalogue();
    let screen = Screen::Tab(Tab::Discover);
    let tree = render(live(&widgets), &screen, |_| {});
    assert_eq!(
        pill_words(&tree, UPDATES_KEY),
        Some(vec!["Updates".to_owned(), "2".to_owned()])
    );
}

#[wasm_test]
fn the_updates_tab_holds_no_count_when_every_widget_is_up_to_date() {
    let widgets: Vec<_> = mock::catalogue()
        .into_iter()
        .filter(|widget| !widget.update_available)
        .collect();
    let screen = Screen::Tab(Tab::Discover);
    let tree = render(live(&widgets), &screen, |_| {});
    assert_eq!(
        pill_words(&tree, UPDATES_KEY),
        Some(vec!["Updates".to_owned()])
    );
}

#[wasm_test]
fn no_badge_shows_when_every_widget_is_up_to_date() {
    let widgets: Vec<_> = mock::catalogue()
        .into_iter()
        .filter(|widget| !widget.update_available)
        .collect();
    let screen = Screen::Tab(Tab::Updates);
    let tree = render(live(&widgets), &screen, |_| {});
    assert!(says(&tree, "Every widget is up to date."));
    assert!(!interaction_keys(&tree).contains(&UPDATE_ALL_KEY.to_owned()));
}

#[wasm_test]
fn the_updates_tab_offers_update_all_and_shows_what_changed() {
    let widgets = mock::catalogue();
    let screen = Screen::Tab(Tab::Updates);
    let tree = render(live(&widgets), &screen, |_| {});
    assert!(interaction_keys(&tree).contains(&UPDATE_ALL_KEY.to_owned()));
    assert!(says(&tree, "0.1.0 → 0.2.0"));
    assert!(says(&tree, "Czech and Slovak names, fixes the leap day"));
}

#[wasm_test]
fn a_built_in_widget_has_no_remove_button() {
    let widgets = mock::catalogue();
    let screen = Screen::Tab(Tab::Installed);
    let tree = render(live(&widgets), &screen, |_| {});
    let removes = words(&tree).iter().filter(|line| *line == "Remove").count();
    assert_eq!(
        removes,
        2,
        "only Nameday and Weather may go: {:?}",
        words(&tree)
    );
}

#[wasm_test]
fn a_widget_not_installed_offers_install_on_its_page() {
    let widgets = mock::catalogue();
    let screen = Screen::Page {
        package: "widget-formula-1".to_owned(),
    };
    let tree = render(live(&widgets), &screen, |_| {});
    assert!(says(&tree, "Install"));
    assert!(interaction_keys(&tree).contains(&ACTION_KEY.to_owned()));
}

#[wasm_test]
fn the_page_names_the_source_without_its_scheme() {
    let widgets = mock::catalogue();
    let screen = Screen::Page {
        package: "widget-formula-1".to_owned(),
    };
    let tree = render(live(&widgets), &screen, |_| {});
    assert!(
        words(&tree)
            .iter()
            .any(|line| line.starts_with("Source: github.com/BraiinsForge/bmc-main/")),
        "{:?}",
        words(&tree)
    );
}

#[wasm_test]
fn the_button_of_a_request_out_turns_into_a_ring() {
    let widgets = mock::catalogue();
    let screen = Screen::Page {
        package: "widget-formula-1".to_owned(),
    };
    let tree = render(live(&widgets), &screen, |store| {
        store.pending = Some(Pending {
            package: Some("widget-formula-1"),
            turn: 0.25,
        });
    });
    assert!(!says(&tree, "Install"), "the label gives way to the ring");
    assert!(interaction_keys(&tree).contains(&ACTION_KEY.to_owned()));
}

#[wasm_test]
fn a_kept_catalogue_says_the_store_cannot_be_reached() {
    let widgets = mock::catalogue();
    let screen = Screen::Tab(Tab::Discover);
    let tree = render(
        Listing::Catalogue {
            widgets: &widgets,
            stale: true,
        },
        &screen,
        |_| {},
    );
    assert!(says(
        &tree,
        "The store can't be reached. These are the widgets it had last time."
    ));
}

#[wasm_test]
fn no_catalogue_at_all_offers_to_try_again() {
    let screen = Screen::Tab(Tab::Discover);
    let tree = render(Listing::Unreachable, &screen, |_| {});
    assert!(says(&tree, "The store can't be reached."));
    assert!(interaction_keys(&tree).contains(&RETRY_KEY.to_owned()));
}

#[wasm_test]
fn a_store_in_a_scene_offers_no_back() {
    let widgets = mock::catalogue();
    let tree = render(live(&widgets), &Screen::Tab(Tab::Discover), |_| {});
    assert!(!interaction_keys(&tree).contains(&BACK_KEY.to_owned()));
}

#[wasm_test]
fn a_search_with_no_match_says_so() {
    let widgets = mock::catalogue();
    let screen = Screen::Search { typing: false };
    let tree = render(live(&widgets), &screen, |store| store.query = "zzz");
    assert!(says(&tree, "No widget matches “zzz”."));
}

#[wasm_test]
fn a_search_shows_its_results_on_a_shelf() {
    let widgets = mock::catalogue();
    let screen = Screen::Search { typing: false };
    // Leaked to outlive the store `render` builds; a test's few bytes.
    let found: &'static [usize] =
        Vec::leak(crate::catalogue::search(&widgets, "space", str::to_owned));
    let tree = render(live(&widgets), &screen, |store| {
        store.query = "space";
        store.found = found;
    });
    assert!(says(&tree, "2 widgets found"), "{:?}", words(&tree));
}

#[wasm_test]
fn a_tap_on_a_list_row_finds_the_row_and_its_button() {
    let content = list_content_height(3);
    let last_row = content - lists::ROW_HEIGHT / 2.0;
    assert_eq!(
        list_hit((WIDTH - 100.0, last_row), 3),
        Some(ListHit {
            row: 2,
            on_button: true
        })
    );
    assert_eq!(
        list_hit((300.0, last_row), 3),
        Some(ListHit {
            row: 2,
            on_button: false
        })
    );
    assert_eq!(list_hit((300.0, content + 1.0), 3), None);
}

#[wasm_test]
fn a_tap_in_the_gap_under_a_row_finds_none() {
    let under_the_first = list_content_height(1) - 1.0;
    assert_eq!(list_hit((WIDTH - 100.0, under_the_first), 3), None);
}

#[wasm_test]
fn a_tap_on_the_buttons_leading_edge_is_on_the_button() {
    let edge = WIDTH - SCREEN_MARGIN - BLOCK_GAP - lists::BUTTON_SLOT + 1.0;
    let middle = list_content_height(1) / 2.0;
    assert_eq!(
        list_hit((edge, middle), 1),
        Some(ListHit {
            row: 0,
            on_button: true
        })
    );
}

#[wasm_test]
fn a_point_on_a_shelf_finds_that_shelf_and_where_on_its_cards() {
    let tops = shelf_tops(3, false);
    let (shelf, (x, y)) =
        shelf_under((50.0, tops[1] + 100.0), 3, false).expect("on the second shelf");
    assert_eq!((shelf, x), (1, 50.0));
    assert!(y > 0.0 && y < 100.0, "below the shelf's title: {y}");
}

#[wasm_test]
fn discover_scrolled_down_shows_the_shelves_under_the_fold() {
    let tops = shelf_tops(10, false);

    assert_eq!(visible_shelves(10, false, tops[6]), 6..8);
}

#[wasm_test]
fn a_list_scrolled_down_shows_its_later_rows() {
    assert_eq!(visible_rows(30, 20.0 * lists::ROW_HEIGHT), 19..25);
}

#[wasm_test]
fn every_tab_offers_back_where_the_store_can_close() {
    let widgets = mock::catalogue();
    for tab in [Tab::Discover, Tab::Installed, Tab::Updates] {
        let tree = render(live(&widgets), &Screen::Tab(tab), |store| {
            store.can_close = true;
        });
        assert!(
            interaction_keys(&tree).contains(&BACK_KEY.to_owned()),
            "{tab:?} hides Back"
        );
    }
}

#[wasm_test]
fn an_unreachable_store_counts_no_updates() {
    let widgets = mock::catalogue();
    let arranged = crate::catalogue::Arranged::of(&widgets);
    let tree = render_arranged(
        Listing::Unreachable,
        &arranged,
        &Screen::Tab(Tab::Discover),
        |_| {},
    );
    assert!(!says(&tree, "2"));
}
