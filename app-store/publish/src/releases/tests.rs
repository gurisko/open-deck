use super::*;

fn tags(tags: &[&str]) -> Vec<String> {
    tags.iter().map(|tag| (*tag).to_owned()).collect()
}

#[test]
fn the_first_snapshot_of_a_day_is_run_one() {
    assert_eq!(
        next_snapshot_tag(
            "2026.12.30",
            &tags(&["app-store", "app-store-2026.12.29.4"])
        )
        .expect("BUG: a valid date"),
        "app-store-2026.12.30.1"
    );
}

#[test]
fn a_later_run_on_the_same_day_counts_up() {
    assert_eq!(
        next_snapshot_tag(
            "2026.12.30",
            &tags(&[
                "app-store-2026.12.30.1",
                "app-store-2026.12.30.9",
                "app-store-2026.12.30.10"
            ])
        )
        .expect("BUG: a valid date"),
        "app-store-2026.12.30.11"
    );
}

#[test]
fn tags_that_only_look_like_snapshots_do_not_count() {
    assert_eq!(
        next_snapshot_tag(
            "2026.12.30",
            &tags(&[
                "app-store-2026.12.30.x",
                "app-store-2026.12.30.2.1",
                "v2026.12.30.5"
            ])
        )
        .expect("BUG: a valid date"),
        "app-store-2026.12.30.1"
    );
}

#[test]
fn a_malformed_date_is_refused() {
    for date in ["2026-12-30", "2026.1.30", "26.12.30", ""] {
        assert!(
            next_snapshot_tag(date, &[]).is_err(),
            "date {date:?} must be refused"
        );
    }
}

#[test]
fn pruning_keeps_the_newest_and_selects_the_rest() {
    let existing = tags(&[
        "app-store-2026.12.28.1",
        "app-store",
        "app-store-2026.12.30.2",
        "v26.12.0",
        "app-store-2026.12.29.1",
        "app-store-2026.12.30.10",
        "app-store-2026.11.30.1",
    ]);
    assert_eq!(
        snapshots_to_prune(&existing, "app-store-2026.12.30.10", 3).expect("BUG: valid prune"),
        tags(&["app-store-2026.12.28.1", "app-store-2026.11.30.1"])
    );
}

#[test]
fn pruning_with_few_snapshots_selects_none() {
    let existing = tags(&["app-store", "app-store-2026.12.30.1"]);
    assert_eq!(
        snapshots_to_prune(&existing, "app-store-2026.12.30.1", 3).expect("BUG: valid prune"),
        Vec::<String>::new()
    );
}

#[test]
fn pruning_never_selects_the_pointer_or_firmware_releases() {
    let mut existing = tags(&["app-store", "v26.12.0", "v26.11.0"]);
    existing.extend((1..=9).map(|run| format!("app-store-2026.12.30.{run}")));
    let pruned =
        snapshots_to_prune(&existing, "app-store-2026.12.30.9", 3).expect("BUG: valid prune");
    assert!(
        pruned
            .iter()
            .all(|tag| tag.starts_with("app-store-2026.12.30.")),
        "only snapshots may be pruned, got {pruned:?}"
    );
}

#[test]
fn pruning_refuses_to_keep_fewer_than_three() {
    let existing = tags(&["app-store-2026.12.30.1"]);
    assert!(snapshots_to_prune(&existing, "app-store-2026.12.30.1", 2).is_err());
}

#[test]
fn pruning_refuses_when_the_current_snapshot_is_not_the_newest() {
    let existing = tags(&["app-store-2026.12.30.1", "app-store-2026.12.30.2"]);
    assert!(snapshots_to_prune(&existing, "app-store-2026.12.30.1", 3).is_err());
}

#[test]
fn pruning_refuses_when_the_current_snapshot_is_missing() {
    let existing = tags(&["app-store-2026.12.29.1"]);
    assert!(snapshots_to_prune(&existing, "app-store-2026.12.30.1", 3).is_err());
}

#[test]
fn a_snapshot_tag_passes_the_tag_check() {
    assert!(check_snapshot_tag("app-store-2026.12.30.12").is_ok());
}

#[test]
fn the_pointer_and_firmware_tags_fail_the_tag_check() {
    for tag in [
        "app-store",
        "v26.12.1",
        "app-store-2026.12.30",
        "app-store-2026.12.30.0",
    ] {
        assert!(check_snapshot_tag(tag).is_err(), "{tag}");
    }
}

#[test]
fn a_snapshot_tag_written_another_way_fails_the_tag_check() {
    assert!(check_snapshot_tag("app-store-2026.12.30.01").is_err());
}

const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

fn release(tag: &str) -> ExistingRelease {
    ExistingRelease {
        tag_name: tag.to_owned(),
        name: snapshot_title(tag),
        is_prerelease: true,
        target_commitish: COMMIT.to_owned(),
    }
}

#[test]
fn a_snapshot_an_earlier_attempt_created_may_be_reused() {
    let tag = "app-store-2026.12.30.1";
    assert!(check_existing_release(tag, &release(tag), COMMIT).is_ok());
}

#[test]
fn a_full_release_is_not_reused() {
    let tag = "app-store-2026.12.30.1";
    let mut full = release(tag);
    full.is_prerelease = false;
    assert!(check_existing_release(tag, &full, COMMIT).is_err());
}

#[test]
fn a_release_with_another_title_is_not_reused() {
    let tag = "app-store-2026.12.30.1";
    let mut other = release(tag);
    other.name = "Firmware 26.12".to_owned();
    assert!(check_existing_release(tag, &other, COMMIT).is_err());
}

#[test]
fn a_snapshot_of_another_commit_is_not_reused() {
    let tag = "app-store-2026.12.30.1";
    assert!(
        check_existing_release(
            tag,
            &release(tag),
            "fedcba9876543210fedcba9876543210fedcba98"
        )
        .is_err()
    );
}

#[test]
fn a_release_is_parsed_from_gh_output() {
    let parsed: ExistingRelease = serde_json::from_str(
        r#"{"isPrerelease":true,"name":"App Store snapshot app-store-2026.12.30.1","tagName":"app-store-2026.12.30.1","targetCommitish":"0123456789abcdef0123456789abcdef01234567"}"#,
    )
    .expect("BUG: gh's field names");
    assert_eq!(parsed, release("app-store-2026.12.30.1"));
}
