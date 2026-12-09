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

use std::sync::Arc;

use bmc_intl::{Translations, WidgetCatalog};
use bmc_ui::{PackageAssetKind, TranslatorAsset};
use bmc_wasm_protocol::message::{Part, Request};

use crate::Translation;
use crate::system::device_language;

/// The catalog of the handle's own files, held for as long
/// as the handle, under the uid its crate's manifest gives, if any.
#[derive(Clone)]
pub(super) struct Wording(Arc<WidgetCatalog>);

impl Wording {
    pub(super) fn with_files(files: &'static [Translation], uid: Option<&'static str>) -> Self {
        let files = files
            .iter()
            .map(|file| {
                let asset = file.source.data();
                let digest =
                    bmc_wasm_assets::package_asset_id(PackageAssetKind::TranslatorFile, asset);
                bmc_intl::TranslatorFile::new(file.language, *digest.as_bytes(), move || {
                    TranslatorAsset::from_bytes(asset)
                        .map(|asset| asset.file.to_vec())
                        .ok_or_else(|| "not a translator asset".to_owned())
                })
            })
            .collect();
        Self(WidgetCatalog::shared(uid, files))
    }

    pub(super) fn word(&self, _sent: &[u8], request: Request<'_>) -> String {
        let english = request.default_message.clone();
        request
            .word(&self.0, &Translations::shared(), device_language())
            .unwrap_or_else(|| english.into_owned())
    }

    #[expect(
        clippy::unnecessary_wraps,
        reason = "on the device the answer crosses from the host and may not decode"
    )]
    pub(super) fn word_parts(
        &self,
        _sent: &[u8],
        request: Request<'_>,
    ) -> Option<Vec<Part<'static>>> {
        Some(request.word_parts(&self.0, &Translations::shared(), device_language()))
    }
}
