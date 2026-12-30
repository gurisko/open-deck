//! Checks a built widget package and writes its index metadata.
//!
//! What goes into the index is read from the built package, not from the
//! source repository's packaging: upstream does not stamp the WASM protocol
//! major, and its icon is a store path that means nothing off the build host.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::Context as _;
use bmc_upgrade::widget_package::{WidgetPackage, WidgetPackageError};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::store_list::StoreEntry;

/// Where a package keeps its widgets, relative to its store path.
const WIDGETS_DIR: &str = "lib/bmc-widgets";

/// The index fields a source repository's packaging gives for a package,
/// as `nix eval` reads them from its `deck-packages.<package>` entry.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Packaged {
    pub version: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub metadata: BTreeMap<String, Value>,
}

/// One screenshot as the store widget loads it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScreenshotUrls {
    pub full: String,
    pub card: String,
}

/// `metadata.store` of an index entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoreMetadata {
    pub screenshots: Vec<ScreenshotUrls>,
    pub source: String,
    pub changes: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub featured: Option<usize>,
    pub category: String,
    pub size_bytes: usize,
}

#[derive(Debug, thiserror::Error)]
pub enum PackageCheckError {
    #[error("{package}: the closure holds more than the widget: {}", extra.join(", "))]
    Closure { package: String, extra: Vec<String> },
    #[error("{package}: the closure does not hold the widget's own path {store_path}")]
    ClosureMissesPackage { package: String, store_path: String },
    #[error("{package}: the built package is not one the Deck installs: {source}")]
    Package {
        package: String,
        #[source]
        source: WidgetPackageError,
    },
    #[error("{package}: the built package is named {built}")]
    PackageName { package: String, built: String },
    #[error("{package}: the packaging says version {packaged}, the manifest {manifest}")]
    Version {
        package: String,
        packaged: String,
        manifest: String,
    },
    #[error("{package}: the packaging gives category {category:?}, not \"widget\"")]
    NotWidget {
        package: String,
        category: Option<String>,
    },
    #[error("{package}: SDK examples are not store widgets")]
    Example { package: String },
}

/// Refuse a closure that holds any path besides the widget package itself,
/// so nothing from the source repository's runtime rides along into the store.
///
/// # Errors
///
/// When `closure` is not exactly `store_path`.
pub fn check_closure(
    package: &str,
    store_path: &str,
    closure: &[String],
) -> Result<(), PackageCheckError> {
    if !closure.iter().any(|path| path == store_path) {
        return Err(PackageCheckError::ClosureMissesPackage {
            package: package.to_owned(),
            store_path: store_path.to_owned(),
        });
    }
    let extra: Vec<String> = closure
        .iter()
        .filter(|path| *path != store_path)
        .cloned()
        .collect();
    if extra.is_empty() {
        Ok(())
    } else {
        Err(PackageCheckError::Closure {
            package: package.to_owned(),
            extra,
        })
    }
}

/// Check the package built for `entry` at `root` the way the Deck checks an
/// uploaded widget, against the WASM protocol major the firmware runs.
///
/// Returns where its manifest and the icon it declares sit, relative to `root`.
///
/// # Errors
///
/// When the package is one the Deck would refuse, or disagrees with the
/// entry or its own packaging.
pub fn check_package(
    entry: &StoreEntry,
    root: &Path,
    packaged: &Packaged,
    protocol_major: u16,
) -> Result<CheckedPackage, PackageCheckError> {
    let package = || entry.package.clone();
    let built = WidgetPackage::from_dir(root, protocol_major).map_err(|source| {
        PackageCheckError::Package {
            package: package(),
            source,
        }
    })?;
    if built.package_name() != entry.package {
        return Err(PackageCheckError::PackageName {
            package: package(),
            built: built.package_name(),
        });
    }
    let manifest_version = built.manifest().version.to_string();
    if manifest_version != packaged.version {
        return Err(PackageCheckError::Version {
            package: package(),
            packaged: packaged.version.clone(),
            manifest: manifest_version,
        });
    }
    if packaged.category.as_deref() != Some("widget") {
        return Err(PackageCheckError::NotWidget {
            package: package(),
            category: packaged.category.clone(),
        });
    }
    let example = packaged
        .metadata
        .get("widget")
        .and_then(|widget| widget.get("example"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if example {
        return Err(PackageCheckError::Example { package: package() });
    }
    let widget_dir = Path::new(WIDGETS_DIR).join(built.relative_dir());
    Ok(CheckedPackage {
        manifest: widget_dir.join("manifest.json"),
        icon: built
            .manifest()
            .icon
            .as_ref()
            .map(|icon| widget_dir.join(icon)),
    })
}

/// A package [`check_package`] accepted, its files relative to the package root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckedPackage {
    pub manifest: PathBuf,
    pub icon: Option<PathBuf>,
}

/// The index fields a widget's manifest gives.
#[derive(Debug, Clone, PartialEq)]
pub struct ManifestFields {
    pub version: String,
    pub description: String,
    /// `metadata.widget`, the fields the Deck's widget picker reads.
    pub widget: Value,
}

/// Read the index fields from a widget's `manifest.json` the way upstream's
/// packaging does (`mkWidgetMetadata` in its `nix/packages.nix`), so the
/// index can be written from the built package alone.
///
/// # Errors
///
/// When a field the index needs is missing or not text.
pub fn manifest_fields(manifest: &Value) -> anyhow::Result<ManifestFields> {
    // A manifest text is a string or `{ message, description }`.
    let text = |key: &str| -> anyhow::Result<Option<String>> {
        manifest
            .get(key)
            .filter(|value| !value.is_null())
            .map(|value| {
                value
                    .as_str()
                    .or_else(|| value.get("message").and_then(Value::as_str))
                    .map(ToOwned::to_owned)
                    .with_context(|| format!("manifest {key} is not text"))
            })
            .transpose()
    };
    let required = |key: &str| -> anyhow::Result<String> {
        text(key)?.with_context(|| format!("the manifest has no {key}"))
    };
    let mut widget = serde_json::Map::new();
    widget.insert("uid".to_owned(), Value::from(required("uid")?));
    widget.insert("display_name".to_owned(), Value::from(required("name")?));
    widget.insert(
        "category".to_owned(),
        manifest
            .get("category")
            .cloned()
            .unwrap_or_else(|| Value::from("misc")),
    );
    widget.insert(
        "supported_viewports".to_owned(),
        manifest
            .get("supported_viewports")
            .cloned()
            .unwrap_or_else(|| Value::Array(Vec::new())),
    );
    if let Some(subname) = text("subname")? {
        widget.insert("subname".to_owned(), Value::from(subname));
    }
    Ok(ManifestFields {
        version: required("version")?,
        description: required("description")?,
        widget: Value::Object(widget),
    })
}

/// The index metadata for a checked package: its `widget` fields, the
/// protocol major [`check_package`] proved, the icon at its published URL
/// and the store's own fields, and nothing else the packaging carried.
#[must_use]
pub fn normalise_metadata(
    widget: &Value,
    protocol_major: u16,
    icon_url: Option<String>,
    store: &StoreMetadata,
) -> BTreeMap<String, Value> {
    let mut metadata = BTreeMap::from([
        ("widget".to_owned(), widget.clone()),
        (
            "wasm_protocol_major".to_owned(),
            Value::from(protocol_major),
        ),
        (
            "store".to_owned(),
            serde_json::to_value(store).expect("BUG: store metadata serialises to JSON"),
        ),
    ]);
    if let Some(url) = icon_url {
        metadata.insert("assets".to_owned(), serde_json::json!({ "icon": url }));
    }
    metadata
}

#[cfg(test)]
mod tests;
