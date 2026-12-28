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

use base64::Engine as _;
use bmc_grpc::web::{
    self, GetWebCatalogRequest, GetWebCatalogResponse, Icon, LanguageInfo,
    LanguageService as GrpcLanguageService, ListLanguagesResponse,
};
use bmc_intl::{Intl, Language, TextDirection, Translations, format_message};
use buffa_types::google::protobuf::Empty;
use connectrpc::{ConnectError, RequestContext, Response, ServiceRequest, ServiceResult};
use tokio::sync::RwLock;
use tracing::{error, warn};

use super::intl::intl;
use super::shared::invalid_field;
use crate::config::ConfigHandle;
use crate::i18n::OfferedLists;

pub(crate) struct LanguageService {
    i18n: OfferedLists,
}

impl LanguageService {
    pub(crate) fn new(i18n: OfferedLists) -> Self {
        Self { i18n }
    }
}

impl GrpcLanguageService for LanguageService {
    async fn list_languages(
        &self,
        _ctx: RequestContext,
        _request: ServiceRequest<'_, Empty>,
    ) -> ServiceResult<ListLanguagesResponse> {
        Response::ok(list(&Translations::shared(), &self.i18n))
    }

    async fn get_web_catalog(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, GetWebCatalogRequest>,
    ) -> ServiceResult<GetWebCatalogResponse> {
        Response::ok(web_catalog(
            &intl(&ctx),
            &Translations::shared(),
            &self.i18n,
            request.language,
        )?)
    }
}

fn web_catalog(
    intl: &Intl,
    translations: &Translations,
    i18n: &OfferedLists,
    tag: &str,
) -> Result<GetWebCatalogResponse, ConnectError> {
    let offered = i18n.offered(translations).unwrap_or_default();
    let language = offered_language(intl, &offered, tag)?;
    Ok(GetWebCatalogResponse {
        messages: translations
            .web(language)
            .unwrap_or_default()
            .into_iter()
            .collect(),
    })
}

fn list(translations: &Translations, i18n: &OfferedLists) -> ListLanguagesResponse {
    let languages = i18n
        .offered(translations)
        .unwrap_or_default()
        .into_iter()
        .map(|language| {
            let info = translations.info(language);
            LanguageInfo {
                tag: language.tag(),
                native_name: info.native_name,
                text_direction: match info.text_direction {
                    TextDirection::Ltr => web::TextDirection::TEXT_DIRECTION_LTR,
                    TextDirection::Rtl => web::TextDirection::TEXT_DIRECTION_RTL,
                }
                .into(),
                flag: flag(translations, language).into(),
            }
        })
        .collect();
    ListLanguagesResponse { languages }
}

/// [`crate::i18n::offered`], refused as the request's mistake.
pub(crate) fn offered_language(
    intl: &Intl,
    offered: &[Language],
    tag: &str,
) -> Result<Language, ConnectError> {
    crate::i18n::offered(offered, tag).ok_or_else(|| {
        let description = format_message!(
            intl,
            default_message: "This language is not available on this device.",
            description: "Error under the language picker when the chosen language is not on the device",
        );
        invalid_field(intl, "language", description)
    })
}

/// Save the device language `tag` names, as the device's own picker does.
pub(crate) async fn save_language(
    intl: &Intl,
    config_handle: &RwLock<ConfigHandle>,
    i18n: &OfferedLists,
    tag: &str,
) -> Result<(), ConnectError> {
    let offered = i18n.offered(&Translations::shared()).unwrap_or_default();
    let language = offered_language(intl, &offered, tag)?;
    config_handle
        .write()
        .await
        .save_language(language)
        .await
        .map_err(|e| {
            error!("Failed to save language, error {e}");
            ConnectError::internal(format_message!(
                intl,
                default_message: "Failed to save language!",
                description: "Error when the device could not store the language just chosen",
            ))
        })?;
    Ok(())
}

/// Left out, with a warning, when the pack's flag cannot be read.
fn flag(translations: &Translations, language: Language) -> Option<Icon> {
    match translations.flag_svg(language) {
        Ok(svg) => svg.map(|svg| Icon {
            mime_type: "image/svg+xml".to_owned(),
            data: base64::engine::general_purpose::STANDARD.encode(svg),
        }),
        Err(error) => {
            warn!(%error, %language, "language flag unreadable; left out");
            None
        }
    }
}

/// [`crate::i18n::listed`], as the settings report it.
pub(crate) fn listed_tag(offered: &[Language], language: Language) -> Option<String> {
    crate::i18n::listed(offered, language).map(Language::tag)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use base64::Engine as _;
    use bmc_grpc::web;
    use bmc_intl::{Intl, Language, Translations};
    use connectrpc::ErrorCode;

    use super::{list, listed_tag, offered_language, save_language, web_catalog};
    use crate::config::{ConfigDefaults, ConfigHandle};
    use crate::i18n::OfferedLists;

    fn english() -> std::sync::Arc<Intl> {
        bmc_intl::shared_formatter(Language::EN)
    }

    fn offering(dir: &tempfile::TempDir, text: &str) -> OfferedLists {
        let list = dir.path().join("i18n");
        std::fs::write(&list, text).expect("BUG: a writable temporary directory");
        OfferedLists::new(list, PathBuf::new())
    }

    fn profile() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../assets/intl/profile-languages")
    }

    #[test]
    fn a_language_held_back_is_neither_listed_nor_set_nor_read() {
        let (translations, _) = Translations::load(&[profile()]);
        let dir = tempfile::tempdir().expect("BUG: a temporary directory");
        let i18n = offering(&dir, "cs");

        let listed: Vec<String> = list(&translations, &i18n)
            .languages
            .into_iter()
            .map(|info| info.tag)
            .collect();
        assert_eq!(listed, ["en-GB", "en-US", "cs"]);
        let offered = i18n.offered(&translations).expect("BUG: the list names cs");
        assert_eq!(listed_tag(&offered, Language::ZH), None);
        let set = offered_language(&english(), &offered, "zh").expect_err("zh is held back");
        assert_eq!(set.code, ErrorCode::InvalidArgument);
        let read = web_catalog(&english(), &translations, &i18n, "zh")
            .expect_err("zh's catalog is held back with it");
        assert_eq!(read.code, ErrorCode::InvalidArgument);
    }

    #[tokio::test]
    async fn a_device_offering_nothing_saves_no_language() {
        let dir = tempfile::tempdir().expect("BUG: a temporary directory");
        let (config, _) = ConfigHandle::init(
            dir.path().join("config.json"),
            ConfigDefaults::for_tests(bmc_platform::Product::Bmc100),
        )
        .await;
        let config = tokio::sync::RwLock::new(config);

        let error = save_language(&english(), &config, &OfferedLists::unset(), "en-US")
            .await
            .expect_err("no list offers en-US");
        assert_eq!(error.code, ErrorCode::InvalidArgument);
        assert_eq!(
            config.read().await.localization_config().language(),
            Language::EN_GB
        );
    }

    #[test]
    fn the_englishes_then_the_profile_packs_are_listed_each_named_in_itself() {
        let (translations, _) = Translations::load(&[profile()]);
        let dir = tempfile::tempdir().expect("BUG: a temporary directory");
        let listed: Vec<(String, String)> = list(&translations, &offering(&dir, ""))
            .languages
            .into_iter()
            .map(|info| (info.tag, info.native_name))
            .collect();
        let named = |tag: &str, name: &str| (tag.to_owned(), name.to_owned());
        assert_eq!(
            listed,
            [
                named("en-GB", "English (UK)"),
                named("en-US", "English (US)"),
                named("cs", "Čeština"),
                named("zh", "简体中文"),
            ]
        );
    }

    #[test]
    fn a_stored_language_the_device_no_longer_offers_is_reported_as_none() {
        let (translations, _) = Translations::load(&[profile()]);
        let offered = translations.languages();
        assert_eq!(listed_tag(&offered, Language::ZH).as_deref(), Some("zh"));
        let cornish = Language::parse("kw").expect("BUG: `kw` is a tag");
        assert_eq!(listed_tag(&offered, cornish), None);
    }

    #[test]
    fn every_listed_flag_is_an_svg_and_a_pack_without_one_is_named_alone() {
        let root = tempfile::tempdir().expect("BUG: a temporary directory");
        std::fs::remove_file(copy_profile_zh(root.path()).join("flag.svg"))
            .expect("BUG: the copied pack has a flag");
        let (translations, report) = Translations::load(&[root.path().to_owned()]);
        assert!(report.is_clean(), "{report}");

        let dir = tempfile::tempdir().expect("BUG: a temporary directory");
        for info in list(&translations, &offering(&dir, "")).languages {
            assert_eq!(info.text_direction, web::TextDirection::TEXT_DIRECTION_LTR);
            match info.flag.as_option() {
                None => assert_eq!(info.tag, "zh", "only the flagless pack goes without"),
                Some(icon) => {
                    assert_eq!(icon.mime_type, "image/svg+xml");
                    let svg = base64::engine::general_purpose::STANDARD
                        .decode(&icon.data)
                        .expect("BUG: the flag is base64");
                    assert!(svg.starts_with(b"<svg"), "{}", info.tag);
                }
            }
        }
    }

    #[test]
    fn only_a_listed_tag_spelled_as_listed_sets_the_language() {
        let (translations, _) = Translations::load(&[profile()]);
        let offered = translations.languages();
        for tag in ["en-GB", "en-US", "cs", "zh"] {
            let language = offered_language(&english(), &offered, tag)
                .unwrap_or_else(|error| panic!("BUG: {tag} is listed: {error:?}"));
            assert_eq!(language.tag(), tag);
        }
        for tag in ["en", "en-gb", "zh-Hans", "de", "not a tag", ""] {
            let error = offered_language(&english(), &offered, tag)
                .expect_err("only a listed spelling of a listed language is taken");
            assert_eq!(error.code, ErrorCode::InvalidArgument, "{tag:?}");
        }
    }

    #[test]
    fn the_web_catalog_is_the_packs_and_english_has_none() {
        let root = tempfile::tempdir().expect("BUG: a temporary directory");
        std::fs::write(
            copy_profile_zh(root.path()).join("web.json"),
            r#"{"save": {"source": "Save", "translation": "保存"}}"#,
        )
        .expect("BUG: a writable temporary directory");
        let (translations, report) = Translations::load(&[root.path().to_owned()]);
        assert!(report.is_clean(), "{report}");

        let intl = english();
        let dir = tempfile::tempdir().expect("BUG: a temporary directory");
        let i18n = offering(&dir, "");
        let catalog = |tag| web_catalog(&intl, &translations, &i18n, tag);
        let zh = catalog("zh").expect("BUG: zh is listed");
        assert_eq!(zh.messages.get("save").map(String::as_str), Some("保存"));
        let en_gb = catalog("en-GB").expect("BUG: en-GB is listed");
        assert!(en_gb.messages.is_empty());
        let error = catalog("de").expect_err("de is not listed");
        assert_eq!(error.code, ErrorCode::InvalidArgument);
    }

    /// The profile's `zh` pack copied under `root`, for a test to take a file away.
    fn copy_profile_zh(root: &std::path::Path) -> PathBuf {
        let pack = root.join("zh");
        std::fs::create_dir(&pack).expect("BUG: a writable temporary directory");
        for entry in std::fs::read_dir(profile().join("zh")).expect("BUG: the profile pack") {
            let path = entry.expect("BUG: a readable entry").path();
            std::fs::copy(
                &path,
                pack.join(path.file_name().expect("BUG: a file name")),
            )
            .expect("BUG: a writable temporary directory");
        }
        pack
    }
}
