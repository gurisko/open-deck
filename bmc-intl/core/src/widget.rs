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

//! The copy a widget package brings, worded
//! for the widget by whoever hosts it.
//!
//! A package carries one translator file per language, each handed over
//! as a [`TranslatorFile`] by whoever holds the package: its language,
//! spelt as a pack's is, a digest of its content and a way to its bytes.
//!
//! A language pack's `widgets/<label>.<uid>.json` lies over it
//! per entry, and the device's own messages lie under both,
//! the SDK's words among them, translated once for every widget.
//! A message none of them translates reads
//! in the English the widget hands over.
//!
//! The pack is the device's own word on a widget,
//! so its entry wins even where it comes from a parent pack
//! and the package's from a regional file: `zh`'s pack over the file for `zh-SG`.
//!
//! A language the device has no pack for is never read,
//! as its CLDR data is the pack's.
//!
//! A widget run outside a package has no translator file
//! and no uid a pack files it under,
//! so only the device's own messages are translated for it.
//!
//! The widget supplies that English as text, so its patterns
//! are parsed in a cache of the catalog's own, started over
//! past [`MAX_PARSED_PATTERNS`]: the language's shared cache
//! never evicts, and would grow with whatever a widget sends.

use std::collections::{BTreeMap, HashSet};
use std::fmt;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError, Weak};

use formatjs_icu_messageformat::Part;
use formatjs_intl::{MessageCatalog, MessageDescriptorRef, Messages};

use crate::{
    Intl, Language, LoadReport, MAX_PATTERN_BYTES_SENT, Translations, Values, english_catalog,
    fallback_chain,
};

/// How many messages a catalog's cache holds before it starts over.
///
/// A message can leave its translation and its English there,
/// each as its text and its parsed tree.
///
/// Both are bounded by [`crate::MAX_PATTERN_BYTES_FILED`]
/// and [`MAX_PATTERN_BYTES_SENT`], and the tree's depth
/// by [`crate::MAX_PATTERN_OPENERS`].
pub(crate) const MAX_PARSED_PATTERNS: usize = 128;

/// What tells the content of one translator file from another's.
pub type Digest = [u8; 32];

/// A translator file a widget's package carries.
pub struct TranslatorFile {
    /// The language it translates into,
    /// spelt as a pack's directory is: `zh`.
    pub(crate) language: String,
    pub(crate) digest: Digest,
    pub(crate) read: Box<dyn Fn() -> Result<Vec<u8>, String> + Send + Sync>,
}

impl TranslatorFile {
    /// `read` gives the bytes `digest` names, or why there are none.
    /// It may be asked after its maker is gone, by a catalog
    /// another holder of the same package shares.
    ///
    /// It is asked each time the catalog reads its package: at its first message,
    /// on a change of language and on each load of the translations.
    ///
    /// A file is asked for only where its language is that of the pack
    /// the device words its language with, or one that pack falls back to.
    ///
    /// Bounding what it returns is up to the reader.
    /// The catalog refuses to parse a file longer
    /// than [`crate::packs::MAX_TRANSLATOR_FILE_BYTES`].
    ///
    /// It runs while its catalog is locked,
    /// so it must not call back into a catalog.
    #[must_use]
    pub fn new(
        language: impl Into<String>,
        digest: Digest,
        read: impl Fn() -> Result<Vec<u8>, String> + Send + Sync + 'static,
    ) -> Self {
        Self {
            language: language.into(),
            digest,
            read: Box::new(read),
        }
    }
}

impl fmt::Debug for TranslatorFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TranslatorFile")
            .field("language", &self.language)
            .finish_non_exhaustive()
    }
}

/// What a widget's translations are read from.
#[derive(Debug)]
struct Package {
    /// The widget's, which a language pack files its translations of it under.
    /// `None` where whoever started the widget does not know it.
    uid: Option<String>,
    /// As the holder that asked last handed them over:
    /// an earlier holder's readers may reach into a package
    /// that an upgrade has since removed.
    ///
    /// Shared out to whoever reads them, so the lock is held
    /// for the handing over and never while a file is read.
    files: Mutex<Arc<[TranslatorFile]>>,
}

type PackageKey = (Option<String>, Vec<(String, Digest)>);

/// A widget's translations.
///
/// A package's are shared by every instance of its widget.
/// A widget run outside a package has none, and a catalog to itself.
pub struct WidgetCatalog {
    package: Option<Package>,
    wording: Mutex<Option<Wording>>,
    /// A widget may send a message the parser is not handed
    /// with every frame, so only the first is logged.
    reported_refusal: AtomicBool,
    /// As is only the first time its messages outgrow the cache,
    /// which a widget wording new text with each frame does again and again.
    reported_restart: AtomicBool,
    /// And only the first message formatjs panics on.
    reported_panic: AtomicBool,
}

impl fmt::Debug for WidgetCatalog {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WidgetCatalog")
            .field("package", &self.package)
            .finish_non_exhaustive()
    }
}

/// A widget's messages in one language,
/// over one load of the translations.
///
/// It keeps that load's CLDR data alive
/// until the next message asked of its catalog.
struct Wording {
    intl: Intl,
    catalog: Arc<MessageCatalog>,
    /// `None` where no pack words the language.
    system: Option<System>,
    /// Each message the formatters have been handed,
    /// by hash: what the cache they share may hold.
    parsed: HashSet<u64>,
    /// The messages formatjs panicked on, kept from it from then on:
    /// a widget words the same message with every frame.
    panicked: HashSet<u64>,
}

/// The device's own messages, under the widget's.
///
/// A formatter beside the widget's rather than entries in its catalog:
/// the pack's catalog is shared, and each widget would copy it whole.
struct System {
    intl: Intl,
    messages: Arc<Messages>,
    /// The widget's own, which win.
    over: Option<Arc<Messages>>,
}

impl System {
    fn words(&self, id: &str) -> bool {
        let widgets_own = self.over.as_ref().is_some_and(|own| own.contains_key(id));
        !widgets_own && self.messages.contains_key(id)
    }
}

impl WidgetCatalog {
    /// The catalog of the package that carries `files`,
    /// the same one for every caller while any of them holds it.
    /// A package is told from another by its uid
    /// and by each file's language and digest,
    /// so one upgraded in place gets a catalog of its own.
    ///
    /// It is freed with its last holder,
    /// and the next to ask for it reads the package again.
    ///
    /// `uid` is the widget's, which a language pack
    /// files its translations of it under.
    /// Without one, only the package's own files translate it,
    /// and with no file either the widget is of no package
    /// and has [`Self::of_no_package`]'s catalog to itself.
    ///
    /// The catalog reads through the files of whoever asked for it last,
    /// and may do so after that holder is gone:
    /// a file's reader gives the bytes its digest names, whoever asks.
    #[must_use]
    pub fn shared(uid: Option<&str>, files: Vec<TranslatorFile>) -> Arc<Self> {
        static HELD: Mutex<BTreeMap<PackageKey, Weak<WidgetCatalog>>> = Mutex::new(BTreeMap::new());
        // Nothing tells one such widget from another,
        // and sharing would give them one cache and one set of warnings.
        if uid.is_none() && files.is_empty() {
            return Arc::new(Self::of_no_package());
        }
        let mut contents: Vec<(String, Digest)> = files
            .iter()
            .map(|file| (file.language.clone(), file.digest))
            .collect();
        contents.sort();
        let key = (uid.map(str::to_owned), contents);
        let files: Arc<[TranslatorFile]> = files.into();
        let (catalog, replaced) = {
            let mut held = HELD.lock().unwrap_or_else(PoisonError::into_inner);
            held.retain(|_, catalog| catalog.strong_count() > 0);
            if let Some(catalog) = held.get(&key).and_then(Weak::upgrade) {
                let replaced = catalog.package.as_ref().map(|package| {
                    let mut current = package.files.lock().unwrap_or_else(PoisonError::into_inner);
                    std::mem::replace(&mut *current, files)
                });
                (catalog, replaced)
            } else {
                let catalog = Arc::new(Self::of(Some(Package {
                    uid: key.0.clone(),
                    files: Mutex::new(files),
                })));
                held.insert(key, Arc::downgrade(&catalog));
                (catalog, None)
            }
        };
        // With both locks let go: what a reader holds on to may take its time going.
        drop(replaced);
        catalog
    }

    /// The catalog of a widget run outside a package.
    ///
    /// It words the English the widget hands over, in every language:
    /// there are no translator files to read,
    /// and no uid a language pack could file the widget under.
    #[must_use]
    pub fn of_no_package() -> Self {
        Self::of(None)
    }

    fn of(package: Option<Package>) -> Self {
        Self {
            package,
            wording: Mutex::new(None),
            reported_refusal: AtomicBool::new(false),
            reported_restart: AtomicBool::new(false),
            reported_panic: AtomicBool::new(false),
        }
    }

    /// What a log line knows the widget by.
    fn widget(&self) -> &str {
        match &self.package {
            None => "outside a package",
            Some(Package { uid: None, .. }) => "of no known uid",
            Some(Package { uid: Some(uid), .. }) => uid,
        }
    }

    /// The message `id` in `language`: the pack's translation
    /// of it for this widget, else the package's, else the device's own,
    /// else `default_message`.
    ///
    /// The English also stands for a translation that does not format.
    /// Where the English does not format either, as with a value left out,
    /// the text is the first of those patterns as it is written.
    ///
    /// English past [`MAX_PATTERN_BYTES_SENT`] or [`crate::MAX_PATTERN_OPENERS`]
    /// is never parsed and reads as written in every language, translated or not:
    /// a translation would have no English to give way to.
    /// A message formatjs panics on reads as written too.
    ///
    /// `translations` are those in effect, [`Translations::shared`],
    /// never a load kept from earlier: the catalog holds one wording,
    /// and two loads asked in turn would each start it anew.
    #[must_use]
    pub fn format(
        &self,
        translations: &Translations,
        language: Language,
        id: &str,
        default_message: &str,
        values: &Values<String>,
    ) -> String {
        self.worded(
            translations,
            language,
            id,
            default_message,
            str::to_owned,
            |intl, descriptor| intl.format_message_to_string_or_default_ref(descriptor, values),
        )
    }

    /// The translation of the message `id`, which takes no values,
    /// into `language`: the pack's of it for this widget,
    /// else the package's, else the device's own.
    ///
    /// `None` where none of them translates it.
    ///
    /// For English that is plain text rather than a pattern,
    /// which its holder keeps.
    ///
    /// `id` and `translations` are as in [`Self::format`].
    #[must_use]
    pub fn translation(
        &self,
        translations: &Translations,
        language: Language,
        id: &str,
    ) -> Option<String> {
        // In place of its English, so that a message
        // without a translation reads as its id.
        let text = self.format(translations, language, id, id, &Values::new());
        (text != id).then_some(text)
    }

    /// [`Self::format`] in parts, its values' objects among them,
    /// and what reads as written one literal part.
    #[must_use]
    pub fn format_to_parts<T: Clone>(
        &self,
        translations: &Translations,
        language: Language,
        id: &str,
        default_message: &str,
        values: &Values<T>,
    ) -> Vec<Part<T>> {
        self.worded(
            translations,
            language,
            id,
            default_message,
            |verbatim| vec![Part::Literal(verbatim.to_owned())],
            |intl, descriptor| intl.format_message_to_parts_or_default(descriptor, values),
        )
    }

    fn worded<R>(
        &self,
        translations: &Translations,
        language: Language,
        id: &str,
        default_message: &str,
        verbatim: impl Fn(&str) -> R,
        format: impl FnOnce(&Intl, MessageDescriptorRef<'_>) -> R,
    ) -> R {
        if let Some(why) = crate::pattern_refusal(default_message, MAX_PATTERN_BYTES_SENT) {
            if !self.reported_refusal.swap(true, Ordering::Relaxed) {
                tracing::warn!(
                    widget = %self.widget(),
                    id,
                    "widget message reads as written: its English {why}"
                );
            }
            return verbatim(default_message);
        }
        let message = {
            let mut hasher = DefaultHasher::new();
            (id, default_message).hash(&mut hasher);
            hasher.finish()
        };
        let mut held = self.wording.lock().unwrap_or_else(PoisonError::into_inner);
        let current = held
            .take()
            .filter(|wording| wording.intl.wording() == (language, translations.version()));
        let wording = match current {
            Some(wording) if wording.holds(message) => wording,
            Some(full) => {
                if !self.reported_restart.swap(true, Ordering::Relaxed) {
                    tracing::warn!(
                        widget = %self.widget(),
                        "widget has worded more than {MAX_PARSED_PATTERNS} distinct messages, \
                         so its formatter starts over each time it passes that many"
                    );
                }
                full.restarted(translations, language)
            }
            None => {
                let (catalog, report) = self.read(translations, language);
                for finding in report.skipped.iter().chain(&report.invalid) {
                    tracing::warn!(
                        widget = %self.widget(),
                        "widget translation left out, \
                         its file named as in the widget's source: {finding}"
                    );
                }
                for finding in &report.incomplete {
                    tracing::warn!(
                        widget = %self.widget(),
                        "widget translation kept, its missing plural forms reading as `other`, \
                         its file named as in the widget's source: {finding}"
                    );
                }
                Wording::new(translations, language, catalog)
            }
        };
        let worded = held
            .insert(wording)
            .format(message, id, default_message, format);
        worded.unwrap_or_else(|panic| {
            if let Some(panic) = panic
                && !self.reported_panic.swap(true, Ordering::Relaxed)
            {
                tracing::warn!(
                    widget = %self.widget(),
                    id,
                    "widget message reads as written: {panic}"
                );
            }
            verbatim(default_message)
        })
    }

    /// The package's messages for `language`
    /// with the pack's over them, and what was left out.
    /// Outside a package, no message and nothing left out.
    pub(crate) fn read(
        &self,
        translations: &Translations,
        language: Language,
    ) -> (Arc<MessageCatalog>, LoadReport) {
        let mut report = LoadReport::default();
        let mut catalog = english_catalog();
        let Some(package) = &self.package else {
            return (Arc::new(catalog), report);
        };
        let pack_contents = translations.pack_contents(language);
        let pack = pack_contents.map(|(pack, _)| pack);
        let plurals = pack_contents.and_then(|(_, contents)| contents.plurals.as_ref());
        // From the pack the device words this language with:
        // a nearer file would speak a language the rest of the screen does not.
        // Without a pack no file is read, and each file's language is still checked.
        let chain: Vec<Language> = pack.map_or_else(Vec::new, |pack| {
            fallback_chain(language)
                .into_iter()
                .skip_while(|step| *step != pack)
                .collect()
        });
        let files = Arc::clone(&package.files.lock().unwrap_or_else(PoisonError::into_inner));
        let mut messages = crate::packs::read_widget_package(&files, &chain, plurals, &mut report);
        if let Some(pack) = pack {
            let filed_by_the_pack = package
                .uid
                .as_deref()
                .and_then(|uid| translations.widget(uid, language));
            messages.extend(filed_by_the_pack.unwrap_or_default());
            let filed = catalog.insert(pack.tag(), messages);
            filed.expect("BUG: a Language's tag parses");
        }
        (Arc::new(catalog), report)
    }

    #[cfg(test)]
    pub(crate) fn parsed(&self) -> usize {
        let held = self.wording.lock().unwrap_or_else(PoisonError::into_inner);
        held.as_ref().map_or(0, |wording| wording.parsed.len())
    }
}

impl Wording {
    fn new(translations: &Translations, language: Language, catalog: Arc<MessageCatalog>) -> Self {
        let (written, formatting) = translations.formatting(language);
        let context = formatting.quantities.data().context();
        let formatter = |catalog: &Arc<MessageCatalog>| {
            formatting.intl(
                language,
                written,
                translations.version(),
                catalog.clone(),
                &context,
            )
        };
        let system = translations.pack_contents(language).and_then(|(pack, _)| {
            Some(System {
                intl: formatter(&formatting.catalog),
                messages: formatting.catalog.messages(pack.tag())?,
                over: catalog.messages(pack.tag()),
            })
        });
        Self {
            intl: formatter(&catalog),
            catalog,
            system,
            parsed: HashSet::new(),
            panicked: HashSet::new(),
        }
    }

    /// The same messages over a formatter whose cache is empty.
    ///
    /// What formatjs panicked on stays kept from it, or it would panic anew
    /// each time the cache starts over. Past as many as the cache holds
    /// they are let go: the set would grow with whatever a widget sends.
    fn restarted(self, translations: &Translations, language: Language) -> Self {
        let mut fresh = Self::new(translations, language, self.catalog);
        if self.panicked.len() <= MAX_PARSED_PATTERNS {
            fresh.panicked = self.panicked;
        }
        fresh
    }

    /// Whether `message` fits in what the formatter's cache may hold.
    /// One kept from formatjs always does, as it takes no room there.
    fn holds(&self, message: u64) -> bool {
        self.panicked.contains(&message)
            || self.parsed.contains(&message)
            || self.parsed.len() < MAX_PARSED_PATTERNS
    }

    /// The message worded, or why formatjs could not be handed it:
    /// what it panicked with, the first time, and nothing after.
    fn format<R>(
        &mut self,
        message: u64,
        id: &str,
        default_message: &str,
        format: impl FnOnce(&Intl, MessageDescriptorRef<'_>) -> R,
    ) -> Result<R, Option<String>> {
        if self.panicked.contains(&message) {
            return Err(None);
        }
        self.parsed.insert(message);
        let intl = self
            .system
            .as_ref()
            .filter(|system| system.words(id))
            .map_or(&self.intl, |system| &system.intl);
        crate::caught(|| format(intl, MessageDescriptorRef::new(id, default_message))).map_err(
            |panic| {
                self.panicked.insert(message);
                Some(format!("formatjs panicked on it: {panic}"))
            },
        )
    }
}
