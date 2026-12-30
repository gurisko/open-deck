use bmc_wasm_sdk::store::InstallableWidget;
use bmc_wasm_sdk::wasm_test;

use super::*;

fn listed(package: &str, name: &str, shelf: &str) -> InstallableWidget {
    InstallableWidget {
        package: package.to_owned(),
        name: name.to_owned(),
        description: "A widget".to_owned(),
        category: "misc".to_owned(),
        version: "1.0.0".to_owned(),
        store_category: shelf.to_owned(),
        ..InstallableWidget::default()
    }
}

fn featured(rank: u32, widget: InstallableWidget) -> InstallableWidget {
    InstallableWidget {
        featured: Some(rank),
        ..widget
    }
}

fn installed(version: &str, widget: InstallableWidget) -> InstallableWidget {
    InstallableWidget {
        installed: true,
        installed_version: version.to_owned(),
        ..widget
    }
}

fn with_update(widget: InstallableWidget) -> InstallableWidget {
    InstallableWidget {
        update_available: true,
        ..installed("0.9.0", widget)
    }
}

/// A widget installed from a package file, which no catalogue lists.
fn uploaded(package: &str) -> InstallableWidget {
    InstallableWidget {
        package: package.to_owned(),
        name: package.to_owned(),
        version: "0.1.0".to_owned(),
        installed_version: "0.1.0".to_owned(),
        installed: true,
        ..InstallableWidget::default()
    }
}

fn names(widgets: &[InstallableWidget], picked: &[usize]) -> Vec<String> {
    picked.iter().map(|&at| widgets[at].name.clone()).collect()
}

#[wasm_test]
fn the_featured_shelf_comes_first_in_rank_order() {
    let widgets = vec![
        listed("widget-a", "Alpha", "sport"),
        featured(2, listed("widget-b", "Bravo", "sport")),
        featured(1, listed("widget-c", "Charlie", "space")),
    ];
    let shelves = discover(&widgets);
    assert_eq!(shelves[0].kind, ShelfKind::Featured);
    assert_eq!(names(&widgets, &shelves[0].widgets), ["Charlie", "Bravo"]);
}

#[wasm_test]
fn no_featured_shelf_shows_when_nothing_is_featured() {
    let widgets = vec![listed("widget-a", "Alpha", "sport")];
    assert_eq!(
        discover(&widgets)[0].kind,
        ShelfKind::Category("sport".to_owned())
    );
}

#[wasm_test]
fn each_store_category_gets_a_shelf_of_its_widgets_by_name() {
    let widgets = vec![
        listed("widget-z", "Zulu", "sport"),
        listed("widget-s", "Space walk", "space"),
        listed("widget-a", "Alpha", "sport"),
    ];
    let shelves = discover(&widgets);
    let kinds: Vec<_> = shelves.iter().map(|shelf| shelf.kind.clone()).collect();
    assert_eq!(
        kinds,
        [
            ShelfKind::Category("space".to_owned()),
            ShelfKind::Category("sport".to_owned())
        ]
    );
    assert_eq!(names(&widgets, &shelves[1].widgets), ["Alpha", "Zulu"]);
}

#[wasm_test]
fn a_widget_no_store_lists_shelves_under_its_manifest_category() {
    let widgets = vec![InstallableWidget {
        category: "weather".to_owned(),
        ..listed("widget-weather", "Weather", "")
    }];
    assert_eq!(
        discover(&widgets)[0].kind,
        ShelfKind::Category("weather".to_owned())
    );
}

#[wasm_test]
fn discover_leaves_out_the_store_itself_and_uploaded_widgets() {
    let widgets = vec![
        listed(STORE_PACKAGE, "App Store", "utility"),
        uploaded("widget-mine"),
        listed("widget-a", "Alpha", "sport"),
    ];
    let shelves = discover(&widgets);
    assert_eq!(shelves.len(), 1);
    assert_eq!(names(&widgets, &shelves[0].widgets), ["Alpha"]);
}

#[wasm_test]
fn a_list_of_uploaded_widgets_alone_did_not_reach_the_catalogue() {
    assert!(!reached(&[uploaded("widget-mine")]));
}

#[wasm_test]
fn an_empty_list_did_not_reach_the_catalogue() {
    assert!(!reached(&[]));
}

#[wasm_test]
fn a_listed_widget_shows_the_catalogue_was_reached() {
    assert!(reached(&[
        uploaded("widget-mine"),
        listed("widget-a", "Alpha", "")
    ]));
}

#[wasm_test]
fn updates_list_installed_widgets_with_a_newer_version_by_name() {
    let widgets = vec![
        with_update(listed("widget-z", "Zulu", "")),
        installed("1.0.0", listed("widget-b", "Bravo", "")),
        with_update(listed("widget-a", "Alpha", "")),
    ];
    assert_eq!(names(&widgets, &updates(&widgets)), ["Alpha", "Zulu"]);
}

#[wasm_test]
fn updates_leave_out_built_in_widgets_which_move_with_the_firmware() {
    let widgets = vec![with_update(listed("widget-clock", "Clock", ""))];
    assert!(updates(&widgets).is_empty());
}

#[wasm_test]
fn installed_lists_every_installed_widget_by_name_uploaded_ones_too() {
    let widgets = vec![
        listed("widget-a", "Alpha", ""),
        installed("1.0.0", listed("widget-z", "Zulu", "")),
        uploaded("widget-mine"),
    ];
    assert_eq!(
        names(&widgets, &installed_widgets(&widgets)),
        ["widget-mine", "Zulu"]
    );
}

#[wasm_test]
fn a_widget_not_installed_offers_install() {
    assert_eq!(action(&listed("widget-a", "Alpha", "")), Action::Install);
}

#[wasm_test]
fn an_installed_widget_offers_remove() {
    assert_eq!(
        action(&installed("1.0.0", listed("widget-a", "Alpha", ""))),
        Action::Remove
    );
}

#[wasm_test]
fn an_installed_widget_with_a_newer_version_offers_update() {
    assert_eq!(
        action(&with_update(listed("widget-a", "Alpha", ""))),
        Action::Update
    );
}

#[wasm_test]
fn a_built_in_widget_offers_nothing() {
    for package in BUILT_IN {
        assert_eq!(
            action(&installed("1.0.0", listed(package, "Built in", ""))),
            Action::None,
            "{package} ships with the firmware"
        );
    }
}

#[wasm_test]
fn search_matches_the_name_ignoring_case_and_accents() {
    let widgets = vec![
        listed("widget-n", "Jmeniny Matúš", ""),
        listed("widget-a", "Alpha", ""),
    ];
    assert_eq!(
        names(&widgets, &search(&widgets, "MATUS", str::to_owned)),
        ["Jmeniny Matúš"]
    );
}

#[wasm_test]
fn search_matches_accented_words_typed_with_their_accents() {
    let widgets = vec![listed("widget-n", "Svátky", "")];
    assert_eq!(
        search(&widgets, "svát", str::to_owned),
        [0],
        "the query is folded like the names"
    );
}

#[wasm_test]
fn search_matches_the_description() {
    let widgets = vec![InstallableWidget {
        description: "Next race countdown".to_owned(),
        ..listed("widget-f", "Formula 1", "")
    }];
    assert_eq!(search(&widgets, "countdown", str::to_owned), [0]);
}

#[wasm_test]
fn search_matches_the_shelf_title_the_user_reads() {
    let widgets = vec![listed("widget-s", "SpaceX launch", "space")];
    let titled = |slug: &str| {
        if slug == "space" {
            "Vesmír".to_owned()
        } else {
            slug.to_owned()
        }
    };
    assert_eq!(search(&widgets, "vesmir", titled), [0]);
}

#[wasm_test]
fn search_needs_every_word_typed() {
    let widgets = vec![
        listed("widget-s", "SpaceX launch", "space"),
        listed("widget-i", "ISS position", "space"),
    ];
    assert_eq!(
        names(&widgets, &search(&widgets, "space launch", str::to_owned)),
        ["SpaceX launch"]
    );
}

#[wasm_test]
fn an_empty_search_finds_nothing() {
    let widgets = vec![listed("widget-a", "Alpha", "")];
    assert!(search(&widgets, "  ", str::to_owned).is_empty());
}

#[wasm_test]
fn search_leaves_out_the_store_itself() {
    let widgets = vec![listed(STORE_PACKAGE, "App Store", "")];
    assert!(search(&widgets, "store", str::to_owned).is_empty());
}

#[wasm_test]
fn folding_strips_the_accents_of_czech_slovak_and_german() {
    assert_eq!(fold("ŽluťoučkÝ kůň Ärger ĽÔŔ"), "zlutoucky kun arger lor");
}

#[wasm_test]
fn a_source_reads_without_its_scheme() {
    assert_eq!(
        source_label("https://github.com/BraiinsForge/bmc-main/tree/abc/widgets-wasm/f1"),
        "github.com/BraiinsForge/bmc-main/tree/abc/widgets-wasm/f1"
    );
}

fn uploaded_at(package: &str, version: &str) -> InstallableWidget {
    InstallableWidget {
        version: version.to_owned(),
        installed_version: version.to_owned(),
        ..uploaded(package)
    }
}

#[wasm_test]
fn a_kept_copy_shows_a_widget_installed_since() {
    let merged = with_installed_now(
        vec![listed("widget-a", "Alpha", "sport")],
        &[uploaded_at("widget-a", "1.0.0")],
    );

    assert!(merged[0].installed && !merged[0].update_available);
}

#[wasm_test]
fn a_kept_copy_shows_a_widget_removed_since() {
    let merged = with_installed_now(
        vec![installed("1.0.0", listed("widget-a", "Alpha", "sport"))],
        &[],
    );

    assert!(!merged[0].installed);
}

#[wasm_test]
fn a_kept_copy_drops_the_update_of_a_widget_updated_since() {
    let merged = with_installed_now(
        vec![with_update(listed("widget-a", "Alpha", "sport"))],
        &[uploaded_at("widget-a", "1.0.0")],
    );

    assert!(!merged[0].update_available);
}

#[wasm_test]
fn a_kept_copy_lists_a_widget_uploaded_since() {
    let merged = with_installed_now(
        vec![listed("widget-a", "Alpha", "sport")],
        &[uploaded("widget-file")],
    );

    assert_eq!(names(&merged, &[0, 1]), ["Alpha", "widget-file"]);
}

#[wasm_test]
fn a_kept_copy_keeps_a_built_in_widget_installed() {
    let merged = with_installed_now(
        vec![installed("1.0.0", listed("widget-clock", "Clock", "clock"))],
        &[],
    );

    assert!(merged[0].installed);
}

#[wasm_test]
fn a_kept_copy_keeps_the_update_of_a_widget_still_at_its_version() {
    let merged = with_installed_now(
        vec![with_update(listed("widget-a", "Alpha", "sport"))],
        &[uploaded_at("widget-a", "0.9.0")],
    );

    assert!(merged[0].update_available);
}

#[wasm_test]
fn a_kept_copy_offers_no_update_below_a_newer_install() {
    let merged = with_installed_now(
        vec![with_update(listed("widget-a", "Alpha", "sport"))],
        &[uploaded_at("widget-a", "1.1.0")],
    );

    assert!(!merged[0].update_available);
}

#[wasm_test]
fn a_kept_copy_offers_no_update_for_a_widget_installed_since_at_another_version() {
    let merged = with_installed_now(
        vec![listed("widget-a", "Alpha", "sport")],
        &[uploaded_at("widget-a", "1.1.0")],
    );

    assert!(!merged[0].update_available);
}

#[wasm_test]
fn a_catalogue_past_the_cap_is_not_kept() {
    assert!(!worth_keeping(&"x".repeat(KEPT_LIMIT + 1)));
}

#[wasm_test]
fn a_catalogue_within_the_cap_is_kept() {
    assert!(worth_keeping("[]"));
}

#[wasm_test]
fn one_index_answers_query_after_query() {
    let widgets = vec![
        listed("widget-a", "Alpha", "sport"),
        listed("widget-b", "Bravo", "space"),
    ];
    let index = SearchIndex::new(&widgets, str::to_owned);

    assert_eq!(
        (index.find("alpha"), index.find("space"), index.find("")),
        (vec![0], vec![1], vec![])
    );
}

#[wasm_test]
fn the_store_offers_no_way_to_remove_itself() {
    let store = installed("0.1.0", listed(STORE_PACKAGE, "App Store", "utility"));
    assert_eq!(action(&store), Action::None);
}

#[wasm_test]
fn the_store_updates_itself_like_any_widget() {
    let widgets = vec![with_update(listed(STORE_PACKAGE, "App Store", "utility"))];
    assert_eq!(
        (action(&widgets[0]), updates(&widgets)),
        (Action::Update, vec![0])
    );
}

#[wasm_test]
fn the_store_is_not_taken_for_a_widget_the_deck_ships() {
    assert!(!is_built_in(STORE_PACKAGE));
}
