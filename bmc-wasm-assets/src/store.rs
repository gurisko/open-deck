// Copyright (C) 2026  Braiins Forge s.r.o.
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU General Public License for more details.
//
// You should have received a copy of the GNU General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.
//
// Braiins Systems s.r.o. and Braiins Forge s.r.o. each reserve the right
// to grant any party a license to this program, or any part thereof,
// under any terms, and such a grant shall be considered distinct from
// the grant above.

use std::fs::{self, File};
use std::io::Read as _;
use std::path::{Path, PathBuf};

use bmc_ui::{PackageAssetId, PackageAssetKind, TranslatorAsset};
use thiserror::Error;

use crate::{MAX_PACKAGE_ASSET_PAYLOAD_LEN, package_asset_id};

#[derive(Clone, Debug)]
pub struct PackageAssetStore {
    root: PathBuf,
    /// A share of whatever owns the extraction `root` points into.
    /// Opaque: the store needs it dropped no sooner than itself, never read.
    keep_alive: Option<std::sync::Arc<dyn std::any::Any + Send + Sync>>,
}

#[derive(Debug, Error)]
pub enum PackageAssetError {
    #[error("inspect package asset {path}: {source}")]
    Inspect {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("package asset is not a regular file: {0}")]
    NotRegular(PathBuf),
    #[error("package asset exceeds {MAX_PACKAGE_ASSET_PAYLOAD_LEN} bytes: {0}")]
    TooLarge(PathBuf),
    #[error("read package asset {path}: {source}")]
    Read {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("package asset digest mismatch for {kind}/{id}")]
    DigestMismatch {
        kind: &'static str,
        id: PackageAssetId,
    },
}

/// A translator file as its package asset carries it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TranslatorFileAsset {
    pub language: String,
    pub file: Vec<u8>,
}

#[derive(Debug, Error)]
pub enum TranslatorAssetError {
    #[error(transparent)]
    Load(#[from] PackageAssetError),
    #[error("translator asset {0} carries no language")]
    NoLanguage(PackageAssetId),
}

impl PackageAssetStore {
    #[must_use]
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            keep_alive: None,
        }
    }

    /// Hold `keeper` for as long as this store lives.
    ///
    /// For a root someone else owns and may replace: reads happen on demand,
    /// so the store cannot rely on the extractor still holding it.
    #[must_use]
    pub fn kept_alive_by(
        mut self,
        keeper: std::sync::Arc<dyn std::any::Any + Send + Sync>,
    ) -> Self {
        self.keep_alive = Some(keeper);
        self
    }

    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    fn directory(&self, kind: PackageAssetKind) -> PathBuf {
        self.root.join("v1").join(kind.as_str())
    }

    /// The assets of `kind` the package holds,
    /// none where it has no such directory.
    ///
    /// # Errors
    /// The filesystem's, when the directory cannot be listed.
    pub fn ids(&self, kind: PackageAssetKind) -> std::io::Result<Vec<PackageAssetId>> {
        let entries = match fs::read_dir(self.directory(kind)) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error),
        };
        let mut ids = Vec::new();
        for entry in entries {
            let name = entry?.file_name();
            let id = name.to_str().and_then(|name| name.strip_suffix(".asset"));
            ids.extend(id.and_then(|id| id.parse::<PackageAssetId>().ok()));
        }
        Ok(ids)
    }

    pub fn load(
        &self,
        kind: PackageAssetKind,
        id: PackageAssetId,
    ) -> Result<Vec<u8>, PackageAssetError> {
        let path = self.directory(kind).join(format!("{id}.asset"));
        let metadata =
            fs::symlink_metadata(&path).map_err(|source| PackageAssetError::Inspect {
                path: path.clone(),
                source,
            })?;
        if !metadata.file_type().is_file() {
            return Err(PackageAssetError::NotRegular(path));
        }
        if usize::try_from(metadata.len()).map_or(true, |len| len > MAX_PACKAGE_ASSET_PAYLOAD_LEN) {
            return Err(PackageAssetError::TooLarge(path));
        }
        let file = File::open(&path).map_err(|source| PackageAssetError::Read {
            path: path.clone(),
            source,
        })?;
        let mut payload = Vec::new();
        file.take(MAX_PACKAGE_ASSET_PAYLOAD_LEN as u64 + 1)
            .read_to_end(&mut payload)
            .map_err(|source| PackageAssetError::Read {
                path: path.clone(),
                source,
            })?;
        if payload.len() > MAX_PACKAGE_ASSET_PAYLOAD_LEN {
            return Err(PackageAssetError::TooLarge(path));
        }
        if package_asset_id(kind, &payload) != id {
            return Err(PackageAssetError::DigestMismatch {
                kind: kind.as_str(),
                id,
            });
        }
        Ok(payload)
    }

    /// The translator file the package holds as `id`, with its language.
    ///
    /// # Errors
    /// [`Self::load`]'s, and [`TranslatorAssetError::NoLanguage`]
    /// for an asset whose bytes carry none.
    pub fn load_translator(
        &self,
        id: PackageAssetId,
    ) -> Result<TranslatorFileAsset, TranslatorAssetError> {
        let bytes = self.load(PackageAssetKind::TranslatorFile, id)?;
        let asset =
            TranslatorAsset::from_bytes(&bytes).ok_or(TranslatorAssetError::NoLanguage(id))?;
        Ok(TranslatorFileAsset {
            language: asset.language.to_owned(),
            file: asset.file.to_vec(),
        })
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use tempfile::tempdir;

    use super::*;

    fn write_asset(root: &Path, kind: PackageAssetKind, payload: &[u8]) -> PackageAssetId {
        let id = package_asset_id(kind, payload);
        let directory = root.join("v1").join(kind.as_str());
        fs::create_dir_all(&directory).expect("BUG: create package asset test directory");
        fs::write(directory.join(format!("{id}.asset")), payload)
            .expect("BUG: write package asset test payload");
        id
    }

    #[test]
    fn a_store_outlives_whoever_extracted_it() {
        let payload = b"compiled svg";
        let owner = std::sync::Arc::new(tempdir().expect("BUG: create package asset directory"));
        let id = write_asset(owner.path(), PackageAssetKind::Svg, payload);
        let store = PackageAssetStore::new(owner.path())
            .kept_alive_by(std::sync::Arc::clone(&owner) as std::sync::Arc<_>);

        // What a hot reload does to the handle the extraction came from.
        drop(owner);

        assert_eq!(
            store
                .load(PackageAssetKind::Svg, id)
                .expect("a store holding its extraction must still read from it"),
            payload
        );
    }

    #[test]
    fn load_accepts_only_the_requested_kind_and_digest() {
        let directory = tempdir().expect("BUG: create package asset test directory");
        let payload = b"compiled svg";
        let id = write_asset(directory.path(), PackageAssetKind::Svg, payload);
        let store = PackageAssetStore::new(directory.path());

        assert_eq!(
            store
                .load(PackageAssetKind::Svg, id)
                .expect("valid package asset should load"),
            payload
        );
        assert!(store.load(PackageAssetKind::Bitmap, id).is_err());

        fs::write(
            directory.path().join("v1/svg").join(format!("{id}.asset")),
            b"changed",
        )
        .expect("BUG: replace package asset test payload");
        assert!(matches!(
            store.load(PackageAssetKind::Svg, id),
            Err(PackageAssetError::DigestMismatch { .. })
        ));
    }

    #[test]
    fn only_assets_of_the_kind_asked_for_are_listed() {
        let directory = tempdir().expect("BUG: create package asset test directory");
        let svg = write_asset(directory.path(), PackageAssetKind::Svg, b"compiled svg");
        write_asset(directory.path(), PackageAssetKind::Mesh, b"mesh");
        fs::write(directory.path().join("v1/svg/README.asset"), b"")
            .expect("BUG: write a file that is no asset");
        let store = PackageAssetStore::new(directory.path());
        let listed = |kind| store.ids(kind).expect("a package directory should list");

        assert_eq!(listed(PackageAssetKind::Svg), [svg]);
        assert_eq!(listed(PackageAssetKind::Audio), []);
    }

    #[test]
    fn load_rejects_symlinks() {
        let directory = tempdir().expect("BUG: create package asset test directory");
        let payload = b"mesh";
        let id = package_asset_id(PackageAssetKind::Mesh, payload);
        let kind_directory = directory.path().join("v1/mesh");
        fs::create_dir_all(&kind_directory).expect("BUG: create mesh package directory");
        let target = directory.path().join("payload");
        fs::write(&target, payload).expect("BUG: write symlink target");
        symlink(target, kind_directory.join(format!("{id}.asset")))
            .expect("BUG: create package asset symlink");
        let store = PackageAssetStore::new(directory.path());

        assert!(matches!(
            store.load(PackageAssetKind::Mesh, id),
            Err(PackageAssetError::NotRegular(_))
        ));
    }

    #[test]
    fn a_translator_asset_gives_its_language_and_file() {
        let directory = tempdir().expect("BUG: create package asset test directory");
        let asset = TranslatorAsset {
            language: "zh",
            file: b"{}",
        };
        let bytes = asset
            .to_bytes()
            .expect("BUG: a short language fits its length byte");
        let id = write_asset(directory.path(), PackageAssetKind::TranslatorFile, &bytes);

        let read = PackageAssetStore::new(directory.path())
            .load_translator(id)
            .expect("a translator asset with a language should read");

        assert_eq!(
            read,
            TranslatorFileAsset {
                language: "zh".to_owned(),
                file: b"{}".to_vec(),
            }
        );
    }

    #[test]
    fn a_translator_asset_with_no_language_is_named_by_its_id() {
        let directory = tempdir().expect("BUG: create package asset test directory");
        let id = write_asset(directory.path(), PackageAssetKind::TranslatorFile, b"");

        let read = PackageAssetStore::new(directory.path()).load_translator(id);

        assert!(
            matches!(read, Err(TranslatorAssetError::NoLanguage(named)) if named == id),
            "{read:?}"
        );
    }
}
