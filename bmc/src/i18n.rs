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

//! Which of the installed languages the device offers.
//! `docs/deployment.md` describes the lists that say so.

use std::collections::BTreeSet;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use bmc_intl::{Language, Translations, is_built_in_english, pack_language};
use tracing::{info, warn};

pub(crate) const OWN_LIST_PATH: &str = "/etc/bmc/i18n";
pub(crate) const SHIPPED_LIST_PATH: &str = "/run/current-profile/languages/offered";

#[derive(Clone, Debug)]
pub struct OfferedLists {
    own: Arc<Path>,
    shipped: Arc<Path>,
}

impl OfferedLists {
    #[must_use]
    pub fn new(own: PathBuf, shipped: PathBuf) -> Self {
        Self {
            own: own.into(),
            shipped: shipped.into(),
        }
    }

    /// No file can be at the empty path.
    #[cfg(test)]
    pub(crate) fn unset() -> Self {
        Self::new(PathBuf::new(), PathBuf::new())
    }

    /// Read on every call, so a change takes effect at once.
    #[must_use]
    pub fn offer(&self) -> Offer {
        self.deciding()
            .map_or(Offer::Nothing, |(_, text)| Offer::parse(&text))
    }

    #[must_use]
    pub fn languages(&self) -> Languages {
        Languages::from(&self.offer())
    }

    pub(crate) fn offered(&self, translations: &Translations) -> Option<Vec<Language>> {
        self.offer().select(translations)
    }

    fn files(&self) -> [&Path; 2] {
        [&self.own, &self.shipped]
    }

    /// A file that cannot be read counts as missing.
    fn deciding(&self) -> Option<(&Path, String)> {
        self.files()
            .into_iter()
            .find_map(|path| Some((path, std::fs::read_to_string(path).ok()?)))
    }

    pub(crate) fn log(&self) {
        for path in self.files() {
            if let Err(error) = std::fs::read_to_string(path)
                && error.kind() != ErrorKind::NotFound
            {
                warn!(path = %path.display(), %error, "unreadable list of offered languages");
            }
        }
        let Some((path, text)) = self.deciding() else {
            info!("no list of offered languages; the languages are off");
            return;
        };
        let path = path.display();
        let offer = Offer::parse(&text);
        info!(%path, ?offer, "read the list of offered languages");
        for entry in entries(&text).filter_map(Result::err) {
            warn!(%path, entry, "not a language tag");
        }
        if let Offer::Listed(Listed(listed)) = &offer {
            let installed = Translations::shared().languages();
            for language in listed
                .iter()
                .filter(|language| !installed.contains(language))
            {
                warn!(%path, %language, "no language pack for a listed language");
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Offer {
    Nothing,
    Every,
    Listed(Listed),
}

/// Languages a list names beside the Englishes, at least one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed(BTreeSet<Language>);

impl Listed {
    fn new(languages: impl IntoIterator<Item = Language>) -> Option<Self> {
        let listed: BTreeSet<Language> = languages
            .into_iter()
            .filter(|language| *language != Language::EN && !is_built_in_english(*language))
            .collect();
        (!listed.is_empty()).then_some(Self(listed))
    }
}

impl Offer {
    pub(crate) fn parse(text: &str) -> Self {
        if text.trim().is_empty() {
            return Self::Every;
        }
        Listed::new(entries(text).filter_map(Result::ok)).map_or(Self::Nothing, Self::Listed)
    }

    /// `None` while the languages are off.
    #[must_use]
    pub(crate) fn select(&self, translations: &Translations) -> Option<Vec<Language>> {
        let mut languages = translations.languages();
        match self {
            Self::Nothing => return None,
            Self::Every => {}
            Self::Listed(Listed(listed)) => languages
                .retain(|language| is_built_in_english(*language) || listed.contains(language)),
        }
        Some(languages)
    }
}

/// `Err` holds an entry that is no language tag.
fn entries(text: &str) -> impl Iterator<Item = Result<Language, &str>> {
    text.split(',')
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .map(|entry| Language::parse(entry).map(pack_language).map_err(|_| entry))
}

/// Whether the device offers a choice of languages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Languages {
    Offered,
    Off,
}

impl From<&Offer> for Languages {
    fn from(offer: &Offer) -> Self {
        match offer {
            Offer::Nothing => Self::Off,
            Offer::Every | Offer::Listed(_) => Self::Offered,
        }
    }
}

/// The language `tag` names, when it is among `offered`, spelled as it is listed:
/// a picker sends back what it was given, so any other spelling is a client's mistake.
pub(crate) fn offered(offered: &[Language], tag: &str) -> Option<Language> {
    Language::parse(tag)
        .ok()
        .filter(|language| language.tag() == tag && offered.contains(language))
}

pub(crate) fn offered_by(
    compositor: &dyn crate::compositor::Compositor,
    translations: &Translations,
) -> Option<Vec<Language>> {
    compositor.offer().select(translations)
}

/// `language` while the device offers it: none once it no longer does,
/// so a picker never shows as current a language its list lacks.
pub(crate) fn listed(offered: &[Language], language: Language) -> Option<Language> {
    offered.contains(&language).then_some(language)
}

#[cfg(test)]
mod tests {
    use bmc_intl::packs;

    use super::*;
    use crate::compositor::testing::RecordingCompositor;

    fn cs() -> Language {
        Language::parse("cs").expect("BUG: `cs` is a tag")
    }

    fn listed(languages: impl IntoIterator<Item = Language>) -> Offer {
        Offer::Listed(Listed::new(languages).expect("BUG: a language beyond English"))
    }

    fn profile_translations() -> Translations {
        let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let (translations, report) = Translations::load(&[packs::profile_root(&repository)]);
        assert!(report.is_clean(), "{report}");
        translations
    }

    struct Files(tempfile::TempDir);

    impl Files {
        fn new() -> Self {
            Self(tempfile::tempdir().expect("BUG: a temporary directory"))
        }

        fn write(&self, name: &str, text: impl AsRef<[u8]>) {
            std::fs::write(self.0.path().join(name), text)
                .expect("BUG: a writable temporary directory");
        }

        fn i18n(&self) -> OfferedLists {
            OfferedLists::new(self.0.path().join("own"), self.0.path().join("shipped"))
        }

        fn offer(&self) -> Offer {
            self.i18n().offer()
        }
    }

    #[test]
    fn a_blank_list_offers_every_language() {
        for text in ["", "\n", " \t\r\n"] {
            assert_eq!(Offer::parse(text), Offer::Every, "{text:?}");
        }
    }

    #[test]
    fn a_list_offers_the_languages_it_names() {
        for (text, languages) in [
            ("cs", vec![cs()]),
            ("cs\n", vec![cs()]),
            ("cs,zh", vec![cs(), Language::ZH]),
            (" zh ,\n cs,,cs, ", vec![cs(), Language::ZH]),
            ("zh-Hans", vec![Language::ZH]),
            ("en-GB, cs, en-US, en", vec![cs()]),
            ("not a tag, cs", vec![cs()]),
            ("en-XA", vec![Language::EN_XA]),
        ] {
            assert_eq!(Offer::parse(text), listed(languages), "{text:?}");
        }
    }

    #[test]
    fn a_list_naming_no_language_beyond_english_offers_nothing() {
        for text in ["en", "en-GB, en-US", "not a tag", ",", "cs zh"] {
            assert_eq!(Offer::parse(text), Offer::Nothing, "{text:?}");
        }
    }

    #[test]
    fn a_listed_language_is_offered_beside_both_englishes_and_the_others_are_held_back() {
        let translations = profile_translations();
        assert_eq!(
            listed([cs()]).select(&translations),
            Some(vec![Language::EN_GB, Language::EN_US, cs()])
        );
        assert_eq!(
            Offer::Every.select(&translations),
            Some(translations.languages())
        );
        assert_eq!(Offer::Nothing.select(&translations), None);
    }

    #[test]
    fn the_web_and_the_display_hold_back_an_installed_language_off_the_list() {
        let translations = profile_translations();
        let files = Files::new();
        files.write("own", "cs");
        let offered = Some(vec![Language::EN_GB, Language::EN_US, cs()]);
        assert_eq!(files.i18n().offered(&translations), offered, "the web");

        let display = RecordingCompositor::with_offer(files.offer());
        assert_eq!(offered_by(&display, &translations), offered, "the display");
        let off = RecordingCompositor::with_offer(Offer::Nothing);
        assert_eq!(offered_by(&off, &translations), None);
    }

    #[test]
    fn a_listed_language_without_a_pack_is_left_out() {
        let cornish = Language::parse("kw").expect("BUG: `kw` is a tag");
        assert_eq!(
            listed([cornish]).select(&profile_translations()),
            Some(vec![Language::EN_GB, Language::EN_US])
        );
    }

    #[test]
    fn the_devices_own_file_decides_over_the_shipped_one() {
        let files = Files::new();
        assert_eq!(files.offer(), Offer::Nothing, "neither file");
        files.write("shipped", "cs");
        assert_eq!(files.offer(), listed([cs()]), "the shipped list alone");
        files.write("own", "zh");
        assert_eq!(files.offer(), listed([Language::ZH]), "the device's list");
        files.write("own", "");
        assert_eq!(files.offer(), Offer::Every, "the device's empty file");
    }

    #[test]
    fn an_unreadable_file_is_passed_over() {
        let files = Files::new();
        files.write("own", [0xFF]);
        assert_eq!(files.offer(), Offer::Nothing);
        files.write("shipped", "cs");
        assert_eq!(files.offer(), listed([cs()]));
    }
}
