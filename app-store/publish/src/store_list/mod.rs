//! `app-store/store.toml`: the curated list of widgets the store builds.

use std::collections::BTreeSet;
use std::path::Path;

use serde::Deserialize;

/// How a source repository builds a widget package with its own flake.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Builder {
    pub repository: &'static str,
    /// The flake attribute set whose `<package>` entry holds `pkg` and its index fields.
    pub packages_attr: &'static str,
}

/// The repositories the store knows how to build from.
pub const BUILDERS: &[Builder] = &[
    Builder {
        repository: "https://github.com/BraiinsForge/bmc-main",
        packages_attr: "deck-packages",
    },
    Builder {
        repository: "https://github.com/gurisko/open-deck",
        packages_attr: "deck-packages",
    },
];

const MAX_CATEGORY_LEN: usize = 32;
const MAX_CHANGES_CHARS: usize = 200;
const COMMIT_HASH_LEN: usize = 40;

/// One `[[widget]]` of the store list.
///
/// Unknown keys are refused: the file is hand-written and read only by the
/// tooling of the same commit, so a misspelt key must fail rather than vanish.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoreEntry {
    pub package: String,
    pub repository: String,
    pub rev: String,
    #[serde(default)]
    pub directory: Option<String>,
    pub category: String,
    #[serde(default)]
    pub featured: Option<usize>,
    pub changes: String,
    pub screenshots: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawStoreList {
    #[serde(default)]
    widget: Vec<StoreEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoreList {
    pub widgets: Vec<StoreEntry>,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum StoreListError {
    #[error("store list is not valid TOML for a store list: {0}")]
    Parse(String),
    #[error("'{0}' is not a widget package name (widget-<name>)")]
    PackageName(String),
    #[error("'{0}' is listed twice")]
    DuplicatePackage(String),
    #[error("{package}: no builder knows the repository '{repository}'")]
    UnknownRepository { package: String, repository: String },
    #[error("{package}: rev '{rev}' must be a full 40-character lowercase commit hash")]
    Rev { package: String, rev: String },
    #[error("{package}: directory '{directory}' must be a relative path without '.' or '..'")]
    Directory { package: String, directory: String },
    #[error(
        "{package}: category '{category}' must be at most {MAX_CATEGORY_LEN} lowercase letters, digits and dashes, starting with a letter"
    )]
    Category { package: String, category: String },
    #[error(
        "{package}: changes must be one non-empty line of at most {MAX_CHANGES_CHARS} characters"
    )]
    Changes { package: String },
    #[error("{package}: featured rank {rank} is already taken by {other}")]
    DuplicateFeatured {
        package: String,
        other: String,
        rank: usize,
    },
    #[error("{package}: list at least one screenshot; the first is the card image")]
    NoScreenshots { package: String },
    #[error("{package}: screenshot '{name}' must be a plain .png file name, listed once")]
    Screenshot { package: String, name: String },
}

impl StoreList {
    /// Parse and validate the store list's text.
    ///
    /// # Errors
    ///
    /// The first rule the list breaks.
    pub fn parse(text: &str) -> Result<Self, StoreListError> {
        let raw: RawStoreList =
            toml::from_str(text).map_err(|err| StoreListError::Parse(err.to_string()))?;
        let list = Self {
            widgets: raw.widget,
        };
        list.validate()?;
        Ok(list)
    }

    /// Read, parse and validate the store list at `path`.
    ///
    /// # Errors
    ///
    /// When the file cannot be read or breaks a rule.
    pub fn load(path: &Path) -> anyhow::Result<Self> {
        use anyhow::Context as _;

        let text = std::fs::read_to_string(path)
            .with_context(|| format!("reading the store list {}", path.display()))?;
        Self::parse(&text).with_context(|| format!("in {}", path.display()))
    }

    fn validate(&self) -> Result<(), StoreListError> {
        let mut packages = BTreeSet::new();
        let mut featured: Vec<(usize, &str)> = Vec::new();
        for entry in &self.widgets {
            entry.validate()?;
            if !packages.insert(entry.package.as_str()) {
                return Err(StoreListError::DuplicatePackage(entry.package.clone()));
            }
            if let Some(rank) = entry.featured {
                if let Some((_, other)) = featured.iter().find(|(taken, _)| *taken == rank) {
                    return Err(StoreListError::DuplicateFeatured {
                        package: entry.package.clone(),
                        other: (*other).to_owned(),
                        rank,
                    });
                }
                featured.push((rank, &entry.package));
            }
        }
        Ok(())
    }
}

impl StoreEntry {
    /// The builder for this entry's repository; validation guarantees one.
    #[must_use]
    pub fn builder(&self) -> Builder {
        builder_for(&self.repository)
            .expect("BUG: a validated entry names a repository with a builder")
    }

    /// Where the entry's screenshots sit, below the store list's folder.
    #[must_use]
    pub fn screenshot_paths(&self, store_dir: &Path) -> Vec<std::path::PathBuf> {
        self.screenshots
            .iter()
            .map(|name| store_dir.join("screenshots").join(&self.package).join(name))
            .collect()
    }

    /// The flake attribute of the entry's built package.
    #[must_use]
    pub fn package_attr(&self) -> String {
        format!("{}.{}", self.builder().packages_attr, self.package)
    }

    /// Where a person reads the source this entry was built from.
    #[must_use]
    pub fn source_url(&self) -> String {
        match &self.directory {
            Some(directory) => format!("{}/tree/{}/{directory}", self.repository, self.rev),
            None => format!("{}/tree/{}", self.repository, self.rev),
        }
    }

    fn validate(&self) -> Result<(), StoreListError> {
        let package = || self.package.clone();
        if !bmc_upgrade::widget_package::is_widget_package_name(&self.package) {
            return Err(StoreListError::PackageName(package()));
        }
        if builder_for(&self.repository).is_none() {
            return Err(StoreListError::UnknownRepository {
                package: package(),
                repository: self.repository.clone(),
            });
        }
        if !is_commit_hash(&self.rev) {
            return Err(StoreListError::Rev {
                package: package(),
                rev: self.rev.clone(),
            });
        }
        if let Some(directory) = &self.directory
            && !is_relative_directory(directory)
        {
            return Err(StoreListError::Directory {
                package: package(),
                directory: directory.clone(),
            });
        }
        if !is_category(&self.category) {
            return Err(StoreListError::Category {
                package: package(),
                category: self.category.clone(),
            });
        }
        let changes = self.changes.trim();
        if changes.is_empty()
            || changes.chars().count() > MAX_CHANGES_CHARS
            || changes.chars().any(char::is_control)
        {
            return Err(StoreListError::Changes { package: package() });
        }
        if self.screenshots.is_empty() {
            return Err(StoreListError::NoScreenshots { package: package() });
        }
        let mut seen = BTreeSet::new();
        for name in &self.screenshots {
            if !is_screenshot_name(name) || !seen.insert(name.as_str()) {
                return Err(StoreListError::Screenshot {
                    package: package(),
                    name: name.clone(),
                });
            }
        }
        Ok(())
    }
}

fn builder_for(repository: &str) -> Option<Builder> {
    BUILDERS
        .iter()
        .copied()
        .find(|builder| builder.repository == repository)
}

fn is_commit_hash(rev: &str) -> bool {
    rev.len() == COMMIT_HASH_LEN
        && rev
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn is_relative_directory(directory: &str) -> bool {
    !directory.is_empty()
        && directory.split('/').all(|component| {
            !component.is_empty()
                && component != "."
                && component != ".."
                && component
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte))
        })
}

fn is_category(category: &str) -> bool {
    category.len() <= MAX_CATEGORY_LEN
        && category
            .bytes()
            .next()
            .is_some_and(|byte| byte.is_ascii_lowercase())
        && category
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

fn is_screenshot_name(name: &str) -> bool {
    name.strip_suffix(".png").is_some_and(|stem| {
        !stem.is_empty()
            && !stem.starts_with('.')
            && stem
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte))
    })
}

#[cfg(test)]
mod tests;
