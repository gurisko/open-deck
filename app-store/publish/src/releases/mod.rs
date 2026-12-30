//! Snapshot release tags: which one comes next and which ones to delete.
//!
//! A snapshot is tagged `app-store-<YYYY.MM.DD>.<N>`, `N` counting the day's
//! runs from 1. The rolling pointer release is tagged `app-store` alone.

use std::cmp::Reverse;

use anyhow::{bail, ensure};

pub const POINTER_TAG: &str = "app-store";
const SNAPSHOT_PREFIX: &str = "app-store-";

/// The fewest snapshots pruning keeps: the one the pointer names, the one
/// before it for a Deck that read the previous index mid-install, and one more.
pub const MIN_KEPT_SNAPSHOTS: usize = 3;

/// A parsed snapshot tag, ordered oldest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Snapshot {
    year: usize,
    month: usize,
    day: usize,
    run: usize,
}

impl Snapshot {
    fn parse(tag: &str) -> Option<Self> {
        let mut parts = tag.strip_prefix(SNAPSHOT_PREFIX)?.split('.');
        let mut number = |width: Option<usize>| {
            let part = parts.next()?;
            let digits_ok = !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
            let width_ok = width.is_none_or(|width| part.len() == width);
            (digits_ok && width_ok).then(|| part.parse().ok()).flatten()
        };
        let snapshot = Self {
            year: number(Some(4))?,
            month: number(Some(2))?,
            day: number(Some(2))?,
            run: number(None)?,
        };
        (parts.next().is_none() && snapshot.run > 0).then_some(snapshot)
    }
}

/// Refuse any tag but a snapshot's, written the one way [`next_snapshot_tag`]
/// writes it, so a run never writes to the pointer or a firmware release.
///
/// # Errors
///
/// When `tag` is not `app-store-YYYY.MM.DD.N`.
pub fn check_snapshot_tag(tag: &str) -> anyhow::Result<()> {
    let canonical = Snapshot::parse(tag).map(|snapshot| {
        format!(
            "{SNAPSHOT_PREFIX}{:04}.{:02}.{:02}.{}",
            snapshot.year, snapshot.month, snapshot.day, snapshot.run
        )
    });
    ensure!(
        canonical.as_deref() == Some(tag),
        "{tag:?} is not a snapshot tag (app-store-YYYY.MM.DD.N)"
    );
    Ok(())
}

/// The title a snapshot release is created with.
#[must_use]
pub fn snapshot_title(tag: &str) -> String {
    format!("App Store snapshot {tag}")
}

/// A release as `gh release view --json tagName,name,isPrerelease,targetCommitish` prints it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExistingRelease {
    pub tag_name: String,
    pub name: String,
    pub is_prerelease: bool,
    pub target_commitish: String,
}

/// Refuse to reuse an existing release for the snapshot `tag` unless it is
/// one an earlier attempt of this run created: a pre-release with the
/// snapshot's title, targeting `commit`.
///
/// # Errors
///
/// When the tag or any of those fields disagree.
pub fn check_existing_release(
    tag: &str,
    release: &ExistingRelease,
    commit: &str,
) -> anyhow::Result<()> {
    check_snapshot_tag(tag)?;
    ensure!(
        release.tag_name == tag,
        "the release is {}, not {tag}",
        release.tag_name
    );
    ensure!(
        release.is_prerelease && release.name == snapshot_title(tag),
        "release {tag} exists but is not a store snapshot (title {:?}, pre-release {})",
        release.name,
        release.is_prerelease
    );
    ensure!(
        release.target_commitish == commit,
        "release {tag} targets {}, not {commit}",
        release.target_commitish
    );
    Ok(())
}

/// The tag of the next snapshot on `date` (`YYYY.MM.DD`), given every tag the
/// repository already has.
///
/// # Errors
///
/// When `date` is not `YYYY.MM.DD`.
pub fn next_snapshot_tag(date: &str, existing: &[String]) -> anyhow::Result<String> {
    let Some(first) = Snapshot::parse(&format!("{SNAPSHOT_PREFIX}{date}.1")) else {
        bail!("date {date:?} is not YYYY.MM.DD");
    };
    let run = existing
        .iter()
        .filter_map(|tag| Snapshot::parse(tag))
        .filter(|snapshot| {
            (snapshot.year, snapshot.month, snapshot.day) == (first.year, first.month, first.day)
        })
        .map(|snapshot| snapshot.run)
        .max()
        .map_or(1, |run| run + 1);
    Ok(format!("{SNAPSHOT_PREFIX}{date}.{run}"))
}

/// The snapshot tags to delete so that the newest `keep` remain, `current`
/// (the one the pointer now names) among them. Tags that are not snapshots,
/// the pointer's included, are never selected.
///
/// # Errors
///
/// When `keep` is below [`MIN_KEPT_SNAPSHOTS`], or `current` is not the newest
/// snapshot in `existing`: pruning then would race a newer run or follow a
/// failed publish.
pub fn snapshots_to_prune(
    existing: &[String],
    current: &str,
    keep: usize,
) -> anyhow::Result<Vec<String>> {
    ensure!(
        keep >= MIN_KEPT_SNAPSHOTS,
        "keep at least {MIN_KEPT_SNAPSHOTS} snapshots, not {keep}"
    );
    let mut snapshots: Vec<(Snapshot, &String)> = existing
        .iter()
        .filter_map(|tag| Snapshot::parse(tag).map(|snapshot| (snapshot, tag)))
        .collect();
    snapshots.sort_by_key(|(snapshot, _)| Reverse(*snapshot));
    snapshots.dedup_by_key(|(snapshot, _)| *snapshot);
    match snapshots.first() {
        Some((_, newest)) if newest.as_str() == current => {}
        _ => bail!("{current} is not the newest snapshot release; refusing to prune"),
    }
    Ok(snapshots
        .into_iter()
        .skip(keep)
        .map(|(_, tag)| tag.clone())
        .collect())
}

#[cfg(test)]
mod tests;
