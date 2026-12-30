use super::*;

const REV: &str = "db346af5f7428ce70f749c65de43a10502cea18b";

fn entry_toml(package: &str) -> String {
    format!(
        r#"
[[widget]]
package = "{package}"
repository = "https://github.com/BraiinsForge/bmc-main"
rev = "{REV}"
directory = "widgets-wasm/{name}"
category = "sport"
changes = "2027 calendar"
screenshots = ["race.png"]
"#,
        name = package.trim_start_matches("widget-"),
    )
}

fn parse_err(text: &str) -> StoreListError {
    StoreList::parse(text).expect_err("BUG: the list breaks a rule")
}

fn with(field: &str, value: &str) -> String {
    let base = entry_toml("widget-formula-1");
    let line = base
        .lines()
        .find(|line| line.starts_with(&format!("{field} ")))
        .expect("BUG: the field is in the base entry");
    base.replace(line, &format!("{field} = {value}"))
}

#[test]
fn parses_a_full_entry() {
    let text = format!("{}featured = 2\n", entry_toml("widget-formula-1"));
    let list = StoreList::parse(&text).expect("BUG: a valid list");
    assert_eq!(
        list.widgets,
        vec![StoreEntry {
            package: "widget-formula-1".to_owned(),
            repository: "https://github.com/BraiinsForge/bmc-main".to_owned(),
            rev: REV.to_owned(),
            directory: Some("widgets-wasm/formula-1".to_owned()),
            category: "sport".to_owned(),
            featured: Some(2),
            changes: "2027 calendar".to_owned(),
            screenshots: vec!["race.png".to_owned()],
        }]
    );
}

#[test]
fn an_empty_list_has_no_widgets() {
    assert_eq!(
        StoreList::parse("").expect("BUG: empty is valid").widgets,
        vec![]
    );
}

#[test]
fn refuses_an_unknown_key() {
    let text = format!("{}featurd = 2\n", entry_toml("widget-formula-1"));
    assert!(matches!(parse_err(&text), StoreListError::Parse(_)));
}

#[test]
fn refuses_a_missing_required_key() {
    let text = entry_toml("widget-formula-1").replace("changes = \"2027 calendar\"\n", "");
    assert!(matches!(parse_err(&text), StoreListError::Parse(_)));
}

#[test]
fn refuses_a_package_name_the_device_would_not_give_a_widget() {
    assert_eq!(
        parse_err(&with("package", "\"formula-1\"")),
        StoreListError::PackageName("formula-1".to_owned())
    );
}

#[test]
fn refuses_a_package_listed_twice() {
    let text = format!(
        "{}{}",
        entry_toml("widget-nameday"),
        entry_toml("widget-nameday")
    );
    assert_eq!(
        parse_err(&text),
        StoreListError::DuplicatePackage("widget-nameday".to_owned())
    );
}

#[test]
fn refuses_a_repository_without_a_builder() {
    assert!(matches!(
        parse_err(&with("repository", "\"https://github.com/someone/else\"")),
        StoreListError::UnknownRepository { .. }
    ));
}

#[test]
fn refuses_a_rev_that_is_not_a_full_commit_hash() {
    for rev in [
        "\"db346af5f\"",
        "\"v1.0.0\"",
        "\"DB346AF5F7428CE70F749C65DE43A10502CEA18B\"",
        "\"db346af5f7428ce70f749c65de43a10502cea18bb\"",
    ] {
        assert!(
            matches!(parse_err(&with("rev", rev)), StoreListError::Rev { .. }),
            "rev {rev} must be refused"
        );
    }
}

#[test]
fn refuses_a_directory_that_leaves_the_repository() {
    for directory in [
        "\"../x\"",
        "\"/etc\"",
        "\"widgets-wasm/\"",
        "\"a/./b\"",
        "\"\"",
    ] {
        assert!(
            matches!(
                parse_err(&with("directory", directory)),
                StoreListError::Directory { .. }
            ),
            "directory {directory} must be refused"
        );
    }
}

#[test]
fn refuses_a_category_that_is_not_a_slug() {
    for category in ["\"Sport\"", "\"\"", "\"1sport\"", "\"sport news\""] {
        assert!(
            matches!(
                parse_err(&with("category", category)),
                StoreListError::Category { .. }
            ),
            "category {category} must be refused"
        );
    }
}

#[test]
fn refuses_empty_or_multiline_changes() {
    for changes in ["\"  \"", "\"line one\\nline two\""] {
        assert!(
            matches!(
                parse_err(&with("changes", changes)),
                StoreListError::Changes { .. }
            ),
            "changes {changes} must be refused"
        );
    }
}

#[test]
fn refuses_a_featured_rank_two_entries_share() {
    let text = format!(
        "{}featured = 1\n{}featured = 1\n",
        entry_toml("widget-nameday"),
        entry_toml("widget-formula-1")
    );
    assert!(matches!(
        parse_err(&text),
        StoreListError::DuplicateFeatured { rank: 1, .. }
    ));
}

#[test]
fn refuses_an_entry_without_screenshots() {
    assert!(matches!(
        parse_err(&with("screenshots", "[]")),
        StoreListError::NoScreenshots { .. }
    ));
}

#[test]
fn refuses_a_screenshot_that_is_not_a_plain_png_name() {
    for screenshots in [
        "[\"../race.png\"]",
        "[\"race.jpg\"]",
        "[\".png\"]",
        "[\"race.png\", \"race.png\"]",
    ] {
        assert!(
            matches!(
                parse_err(&with("screenshots", screenshots)),
                StoreListError::Screenshot { .. }
            ),
            "screenshots {screenshots} must be refused"
        );
    }
}

#[test]
fn source_url_points_at_the_pinned_tree() {
    let list = StoreList::parse(&entry_toml("widget-formula-1")).expect("BUG: a valid list");
    assert_eq!(
        list.widgets[0].source_url(),
        format!("https://github.com/BraiinsForge/bmc-main/tree/{REV}/widgets-wasm/formula-1")
    );
}

#[test]
fn source_url_without_directory_is_the_repository_root() {
    let text =
        entry_toml("widget-formula-1").replace("directory = \"widgets-wasm/formula-1\"\n", "");
    let list = StoreList::parse(&text).expect("BUG: a valid list");
    assert_eq!(
        list.widgets[0].source_url(),
        format!("https://github.com/BraiinsForge/bmc-main/tree/{REV}")
    );
}

#[test]
fn package_attr_comes_from_the_repository_builder() {
    let list = StoreList::parse(&entry_toml("widget-formula-1")).expect("BUG: a valid list");
    assert_eq!(
        list.widgets[0].package_attr(),
        "deck-packages.widget-formula-1"
    );
}

#[test]
fn the_checked_in_store_list_is_valid() {
    StoreList::parse(include_str!("../../../store.toml"))
        .expect("app-store/store.toml must pass validation");
}
