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

use std::ops::Deref;
use std::sync::Arc;

use bmc_intl::figure::{CldrUnit, Figure, Part, Prefix};
use bmc_intl::{Intl, Language, Translations};
use bmc_shared_utils::number_format::NumberStyle;
use bmc_shared_utils::typography::NBSP;
use connectrpc::RequestContext;
use http::header::ACCEPT_LANGUAGE;
use http::{HeaderMap, HeaderValue};
use tokio::sync::RwLock;

use crate::config::ConfigHandle;
use crate::i18n::I18nMarker;

/// The formatter a handler words its errors with,
/// for the language the request asks for.
pub(crate) fn intl(ctx: &RequestContext) -> Arc<Intl> {
    intl_from_headers(ctx.headers())
}

/// [`intl`] with the device's number format,
/// for a handler whose errors carry a number.
///
/// Where the device follows the language,
/// that is the request's language.
///
/// Reads the device's config,
/// so only a handler that needs it waits on the lock.
pub(crate) async fn wording(ctx: &RequestContext, formats: &FormatsSource) -> Wording {
    Wording::with_device_numbers(intl(ctx), formats).await
}

/// The request's formatter and the device's number format.
/// Derefs to the formatter,
/// so whatever takes an [`Intl`] takes this too.
#[derive(Clone)]
pub(crate) struct Wording {
    intl: Arc<Intl>,
    numbers: NumberStyle,
}

impl Wording {
    pub(crate) fn new(intl: Arc<Intl>, numbers: NumberStyle) -> Self {
        Self { intl, numbers }
    }

    /// `intl` with the number format `source` reads from the device's config.
    pub(crate) async fn with_device_numbers(intl: Arc<Intl>, source: &FormatsSource) -> Self {
        Self::new(intl, source.numbers().await)
    }

    /// `count` bytes with the unit's symbol: `256 B`.
    /// The symbol does not decline,
    /// so no word around it has to agree with the count.
    #[expect(clippy::cast_precision_loss, reason = "a byte limit is far below 2^53")]
    pub(crate) fn bytes(&self, count: usize) -> String {
        self.byte_figure(count as f64, byte(), &format!("{count}{NBSP}B"))
    }

    /// `count` mebibytes, written as [`Self::bytes`] writes bytes: `64 MiB`.
    #[expect(clippy::cast_precision_loss, reason = "a byte limit is far below 2^53")]
    pub(crate) fn mebibytes(&self, count: u64) -> String {
        let unit = byte().prefixed(Prefix::Binary(2));
        self.byte_figure(count as f64, unit, &format!("{count}{NBSP}MiB"))
    }

    /// `plain` stands in where neither the language's format nor a fixed one writes the figure.
    fn byte_figure(&self, count: f64, unit: Part, plain: &str) -> String {
        let figure = Figure::new(count, unit, 0);
        // Following the language fails where its data cannot write the digits.
        self.intl
            .figure(&figure, self.numbers)
            .or_else(|| self.intl.figure(&figure, NumberStyle::default()))
            .map_or_else(|| plain.to_owned(), |written| written.to_string())
    }
}

/// The byte, spelled B in every language and placed as the language places its own.
fn byte() -> Part {
    Part::own("B", CldrUnit::DigitalByte)
}

impl Deref for Wording {
    type Target = Intl;

    fn deref(&self) -> &Intl {
        &self.intl
    }
}

/// Where [`wording`] reads the device's number format.
#[derive(Clone)]
pub(crate) enum FormatsSource {
    Config {
        config_handle: Arc<RwLock<ConfigHandle>>,
        i18n: I18nMarker,
    },
    #[cfg(test)]
    Fixed(NumberStyle),
}

impl FormatsSource {
    async fn numbers(&self) -> NumberStyle {
        match self {
            Self::Config {
                config_handle,
                i18n,
            } => {
                let (_, numbers) = config_handle
                    .read()
                    .await
                    .localization_config()
                    .formats(i18n.languages());
                numbers
            }
            #[cfg(test)]
            Self::Fixed(numbers) => *numbers,
        }
    }
}

/// The fixed format a device starts with,
/// for a service or router under test.
#[cfg(test)]
pub(crate) fn default_formats() -> FormatsSource {
    FormatsSource::Fixed(NumberStyle::default())
}

/// [`intl`], for an edge with no [`RequestContext`].
pub(crate) fn intl_from_headers(headers: &HeaderMap) -> Arc<Intl> {
    let translations = Translations::shared();
    bmc_intl::shared_formatter(requested_language(
        &translations,
        headers.get(ACCEPT_LANGUAGE),
    ))
}

/// The one tag `Accept-Language` holds, when the device offers that language.
/// Anything else is English, a weighted list included: the web sends a single tag,
/// and a script that asks for nothing reads the same text whatever the device speaks.
/// Only an offered language reaches the formatter cache, which never shrinks.
fn requested_language(translations: &Translations, header: Option<&HeaderValue>) -> Language {
    header
        .and_then(|value| value.to_str().ok())
        .and_then(|tag| crate::i18n::offered(translations, tag))
        .unwrap_or(Language::EN)
}

/// The formatter a request asking for `tag` gets,
/// over the BMC application's own language packs.
#[cfg(test)]
pub(crate) fn asking_for(tag: &'static str) -> Intl {
    let translations = tests::profile_translations();
    let language = requested_language(&translations, Some(&HeaderValue::from_static(tag)));
    translations.formatter(language)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    pub(super) fn profile_translations() -> Translations {
        let profile =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../assets/intl/profile-languages");
        let (translations, report) = Translations::load(&[profile]);
        assert!(report.is_clean(), "{report}");
        translations
    }

    fn requested(value: &'static str) -> Language {
        requested_language(
            &profile_translations(),
            Some(&HeaderValue::from_static(value)),
        )
    }

    #[test]
    fn the_request_header_selects_the_shared_formatter() {
        let mut headers = http::HeaderMap::new();
        headers.insert(ACCEPT_LANGUAGE, HeaderValue::from_static("en-US"));
        let ctx = RequestContext::new(headers);

        assert!(Arc::ptr_eq(
            &intl(&ctx),
            &bmc_intl::shared_formatter(Language::EN_US)
        ));
    }

    #[test]
    fn no_header_is_english() {
        assert_eq!(
            requested_language(&profile_translations(), None),
            Language::EN
        );
    }

    #[test]
    fn a_single_tag_is_the_language_asked_for() {
        assert_eq!(requested("zh"), Language::ZH);
    }

    #[test]
    fn a_language_the_device_does_not_offer_is_english() {
        assert_eq!(requested("fr"), Language::EN);
        assert_eq!(requested("zh-x-probe"), Language::EN);
    }

    #[test]
    fn a_weighted_list_is_english() {
        assert_eq!(requested("zh,en;q=0.9"), Language::EN);
    }

    #[test]
    fn a_value_that_is_no_tag_is_english() {
        assert_eq!(requested("not a tag"), Language::EN);
    }

    #[test]
    fn a_value_that_is_not_text_is_english() {
        let value = HeaderValue::from_bytes(&[0xFF]).expect("BUG: an opaque header value");
        assert_eq!(
            requested_language(&profile_translations(), Some(&value)),
            Language::EN
        );
    }

    #[tokio::test]
    async fn a_size_is_written_in_the_number_format_the_device_is_set_to() {
        use bmc_shared_utils::number_format::NumberFormat;
        use bmc_shared_utils::typography::NBSP;

        let dir = tempfile::tempdir().expect("BUG: a temporary directory");
        let (mut config, _) = ConfigHandle::init(
            dir.path().join("bmc-config.json"),
            crate::config::ConfigDefaults::for_tests(bmc_platform::Product::Bmc100),
        )
        .await;
        config.set_number_format(NumberStyle::Fixed(NumberFormat::DotGroupCommaDecimal));
        let formats = FormatsSource::Config {
            config_handle: Arc::new(RwLock::new(config)),
            i18n: I18nMarker::unset(),
        };
        let ctx = RequestContext::new(HeaderMap::new());

        assert_eq!(
            wording(&ctx, &formats).await.bytes(1024),
            format!("1.024{NBSP}B")
        );
    }
}
