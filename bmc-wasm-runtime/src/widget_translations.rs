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

//! The translator files a widget registers, and the catalog they word it by.

use std::sync::Arc;

use bmc_intl::{TranslatorFile, WidgetCatalog};
use bmc_ui::PackageAssetId;
use bmc_widget_protocol::WidgetUid;

use crate::PackageAssetStore;

/// The most translator files a slot holds: a package has one per language,
/// and each it holds is part of what its catalog is looked up by.
const MAX_TRANSLATOR_FILES: usize = 64;

#[derive(Default)]
pub(crate) struct WidgetTranslations {
    /// Each a language and its asset.
    files: Vec<(String, PackageAssetId)>,
    /// The catalog `files` make, asked for again after a file is registered.
    catalog: Option<Arc<WidgetCatalog>>,
}

/// What became of a translator file a widget registered.
#[must_use]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Registration {
    Taken,
    /// The same file, taken before.
    AlreadyHeld,
    /// Past [`MAX_TRANSLATOR_FILES`].
    Full,
    /// Another file for its language, taken before:
    /// held both, a language of two files reads neither.
    LanguageHeld,
}

impl WidgetTranslations {
    /// Take a translator file the widget's package carries for `language`.
    pub(crate) fn register(&mut self, language: String, asset: PackageAssetId) -> Registration {
        if let Some((_, held)) = self.files.iter().find(|(its, _)| *its == language) {
            return if *held == asset {
                Registration::AlreadyHeld
            } else {
                Registration::LanguageHeld
            };
        }
        if self.files.len() >= MAX_TRANSLATOR_FILES {
            return Registration::Full;
        }
        self.files.push((language, asset));
        self.catalog = None;
        Registration::Taken
    }

    /// The catalog that words the widget of `uid` from `store`,
    /// shared with every slot of the same package.
    pub(crate) fn catalog(
        &mut self,
        uid: Option<WidgetUid>,
        store: Option<&PackageAssetStore>,
    ) -> Arc<WidgetCatalog> {
        if let Some(catalog) = &self.catalog {
            return catalog.clone();
        }
        let files = self
            .files
            .iter()
            .map(|(language, asset)| translator_file(store.cloned(), language, *asset))
            .collect();
        let uid = uid.map(|uid| uid.to_string());
        let catalog = WidgetCatalog::shared(uid.as_deref(), files);
        self.catalog = Some(catalog.clone());
        catalog
    }
}

/// The translator file for `language` that `store` holds as `asset`.
///
/// Its bytes say which language they are for, and an asset
/// for a language other than the one the widget named
/// is refused: it would word one language in another's words.
fn translator_file(
    store: Option<PackageAssetStore>,
    language: &str,
    asset: PackageAssetId,
) -> TranslatorFile {
    let named = language.to_owned();
    TranslatorFile::new(language, *asset.as_bytes(), move || {
        let store = store
            .as_ref()
            .ok_or("the widget runs with no package asset store")?;
        let bytes = store
            .load(bmc_ui::PackageAssetKind::TranslatorFile, asset)
            .map_err(|error| error.to_string())?;
        let file =
            bmc_ui::TranslatorAsset::from_bytes(&bytes).ok_or("its asset carries no language")?;
        if file.language != named {
            return Err(format!(
                "its asset is the file for `{}`, not `{named}`",
                file.language
            ));
        }
        Ok(file.file.to_vec())
    })
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use bmc_intl::WidgetCatalog;
    use bmc_ui::PackageAssetId;
    use bmc_widget_protocol::WidgetUid;

    use super::{MAX_TRANSLATOR_FILES, Registration, WidgetTranslations};

    const PROBE: &str = "6ba7b810-9dad-11d1-80b4-00c04fd430c8";

    /// A slot of the package with `uid`.
    struct Slot {
        uid: WidgetUid,
        translations: WidgetTranslations,
    }

    impl Slot {
        /// One that registered `files`,
        /// each a language and its asset's byte.
        fn of(uid: &str, files: &[(&str, u8)]) -> Self {
            let mut slot = Self {
                uid: uid.parse().expect("BUG: a test package's uid is canonical"),
                translations: WidgetTranslations::default(),
            };
            for (language, asset) in files {
                let _ = slot.register(language, *asset);
            }
            slot
        }

        fn register(&mut self, language: &str, asset: u8) -> Registration {
            self.translations
                .register(language.to_owned(), PackageAssetId::from_bytes([asset; 32]))
        }

        fn catalog(&mut self) -> Arc<WidgetCatalog> {
            self.translations.catalog(Some(self.uid), None)
        }
    }

    #[test]
    fn slots_of_one_package_word_through_one_catalog() {
        let package = [("zh", 1), ("zh-SG", 2)];
        let (mut one, mut another) = (Slot::of(PROBE, &package), Slot::of(PROBE, &package));
        assert!(Arc::ptr_eq(&one.catalog(), &another.catalog()));
        let mut of_other_files = Slot::of(PROBE, &[("zh", 3)]);
        assert!(
            !Arc::ptr_eq(&one.catalog(), &of_other_files.catalog()),
            "a package of other files is another package"
        );
    }

    #[test]
    fn a_slots_catalog_is_filed_under_its_uid_as_a_pack_names_its_file() {
        let mut slot = Slot::of(PROBE, &[("zh", 5)]);
        let asset = PackageAssetId::from_bytes([5; 32]);
        let filed =
            WidgetCatalog::shared(Some(PROBE), vec![super::translator_file(None, "zh", asset)]);
        assert!(
            Arc::ptr_eq(&slot.catalog(), &filed),
            "a pack names its file by the uid's canonical spelling, so the catalog must be filed under it"
        );
    }

    #[test]
    fn a_file_registered_later_is_worded_by_a_catalog_that_has_it() {
        let mut slot = Slot::of(PROBE, &[("zh", 1)]);
        let before = slot.catalog();
        assert_eq!(slot.register("zh-SG", 2), Registration::Taken);
        assert!(!Arc::ptr_eq(&before, &slot.catalog()));
    }

    #[test]
    fn another_file_for_a_language_held_is_refused_and_the_first_kept() {
        let mut slot = Slot::of(PROBE, &[("zh", 1)]);
        let before = slot.catalog();
        assert_eq!(slot.register("zh", 2), Registration::LanguageHeld);
        assert_eq!(
            slot.translations.files,
            [("zh".to_owned(), PackageAssetId::from_bytes([1; 32]))],
            "held both, a language of two files reads neither"
        );
        assert!(Arc::ptr_eq(&before, &slot.catalog()));
    }

    #[test]
    fn a_file_registered_again_keeps_the_catalog_its_package_shares() {
        let mut once = Slot::of(PROBE, &[("zh", 4)]);
        let mut twice = Slot::of(PROBE, &[("zh", 4), ("zh", 4)]);
        assert_eq!(twice.translations.files.len(), 1, "taken once");
        assert!(Arc::ptr_eq(&once.catalog(), &twice.catalog()));
        // Read off the cache itself:
        // the registry hands back the same catalog
        // for the same package however often it is asked.
        assert!(
            twice.translations.catalog.is_some(),
            "a catalog to word with"
        );
        assert_eq!(twice.register("zh", 4), Registration::AlreadyHeld);
        assert!(
            twice.translations.catalog.is_some(),
            "nothing to ask for again"
        );
    }

    #[test]
    fn a_slot_holds_no_more_translator_files_than_the_limit() {
        let mut slot = Slot::of("9a3c4f2e-5b1d-4e7a-8c6f-2d0b1e3a4c5d", &[]);
        let byte = |n: usize| u8::try_from(n).expect("BUG: the limit fits a byte");
        for n in 0..MAX_TRANSLATOR_FILES {
            assert_eq!(
                slot.register(&format!("l{n}"), byte(n)),
                Registration::Taken,
                "file {n}"
            );
        }
        let _ = slot.catalog();
        assert_eq!(
            slot.register("past", byte(MAX_TRANSLATOR_FILES)),
            Registration::Full,
            "one past the limit"
        );
        assert!(
            slot.translations.catalog.is_some(),
            "a file refused leaves the catalog to word with"
        );
        assert_eq!(
            slot.register("l0", byte(0)),
            Registration::AlreadyHeld,
            "one already held, past the limit too"
        );
        assert_eq!(slot.translations.files.len(), MAX_TRANSLATOR_FILES);
    }
}
