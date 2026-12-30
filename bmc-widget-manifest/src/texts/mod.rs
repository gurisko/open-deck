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

//! The texts of a manifest a person reads,
//! each with what its translator is told.

#[cfg(test)]
mod tests;

use base64::Engine as _;
use base64::prelude::BASE64_STANDARD;
use sha2::{Digest as _, Sha512};

use crate::{
    CredentialKey, CredentialSlot, DoubleParam, IntegerParam, ListItems, Manifest, ParamDefinition,
    ParamKey, ParamKind, ScalarKind, StringParam, Text, TimezoneParam,
};

/// One text of a manifest, as a message to translate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManifestText {
    /// Where the manifest has the text,
    /// such as `manifest.params.mode.name`.
    pub place: String,
    /// Plain text, not an ICU pattern.
    pub english: String,
    /// Where the text shows, for its translator.
    pub description: String,
}

impl ManifestText {
    /// The id translator files have the text under,
    /// by its English and its place.
    ///
    /// A package keeps the ids of the release that built it,
    /// so hashing anything else, or naming a place otherwise,
    /// loses the translations of every widget already built.
    #[must_use]
    pub fn id(&self) -> String {
        const LENGTH: usize = 10;
        let hashed = format!("{}#{}", self.english, self.place);
        let mut id = BASE64_STANDARD.encode(Sha512::digest(hashed));
        id.truncate(LENGTH);
        id
    }
}

/// What a person fills in, its parts named by `T`:
/// the manifest's keys, or keys with the English they go by.
#[derive(Clone, Copy, Debug)]
pub enum SettingAt<T> {
    /// A param.
    Param(T),
    /// Each item of a list param of scalars.
    Items(T),
    /// A field in each row of a list param.
    Field { list: T, field: T },
}

impl SettingAt<&str> {
    /// Where the manifest has the setting's texts.
    fn place(self) -> String {
        match self {
            Self::Param(param) => format!("manifest.params.{param}"),
            Self::Items(list) => format!("manifest.params.{list}.items"),
            Self::Field { list, field } => format!("manifest.params.{list}.items.fields.{field}"),
        }
    }
}

impl std::fmt::Display for SettingAt<&str> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Param(param) => write!(f, "param {param:?}"),
            Self::Items(list) => write!(f, "items of param {list:?}"),
            Self::Field { list, field } => write!(f, "field {field:?} of param {list:?}"),
        }
    }
}

fn option_label_place(owner: &str, value: impl std::fmt::Display) -> String {
    format!("{owner}.options.{value}.label")
}

/// A manifest key with the English it goes by.
#[derive(Clone, Copy)]
struct Named<'a> {
    key: &'a str,
    name: &'a str,
}

type Setting<'a> = SettingAt<Named<'a>>;

impl<'a> Setting<'a> {
    fn keys(self) -> SettingAt<&'a str> {
        match self {
            Self::Param(param) => SettingAt::Param(param.key),
            Self::Items(list) => SettingAt::Items(list.key),
            Self::Field { list, field } => SettingAt::Field {
                list: list.key,
                field: field.key,
            },
        }
    }
}

impl std::fmt::Display for Setting<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Param(param) => write!(f, "the setting “{}”", param.name),
            Self::Items(list) => write!(f, "an item of the list “{}”", list.name),
            Self::Field { list, field } => write!(
                f,
                "the field “{}” in each row of the list “{}”",
                field.name, list.name
            ),
        }
    }
}

impl Manifest {
    /// Every text a person reads, in the manifest's order, the empty ones left out.
    /// A param's default value is data and the author's name a name, so neither is here.
    #[must_use]
    pub fn texts(&self) -> Vec<ManifestText> {
        let mut found = Vec::new();
        self.clone().walk_texts(|text| {
            found.push(text.clone());
            None
        });
        found
    }

    /// The label of the option `value` of `of`, if the manifest gives one.
    #[must_use]
    pub fn option_label(
        &self,
        of: SettingAt<&str>,
        value: impl std::fmt::Display,
    ) -> Option<ManifestText> {
        let place = option_label_place(&of.place(), value);
        self.texts().into_iter().find(|text| text.place == place)
    }

    /// The manifest with [its texts](Self::texts)
    /// as `translate` words them.
    ///
    /// One it gives nothing for stays English.
    #[must_use]
    pub fn translated(&self, translate: impl FnMut(&ManifestText) -> Option<String>) -> Self {
        let mut manifest = self.clone();
        manifest.walk_texts(translate);
        manifest
    }

    fn walk_texts(&mut self, translate: impl FnMut(&ManifestText) -> Option<String>) {
        let mut walk = Walk {
            widget: self.name.to_string(),
            translate,
        };
        walk.text(
            "manifest.name",
            Some(&mut self.name),
            "its name in the web app",
        );
        walk.text(
            "manifest.subname",
            self.subname.as_mut(),
            "the short label beside its name in the web app",
        );
        walk.text(
            "manifest.description",
            Some(&mut self.description),
            "the one-line description of it in the web app",
        );
        walk.text(
            "manifest.config_help",
            self.config_help.as_mut(),
            "the help above its settings in the web app, in Markdown: \
             keep the headings, lists, links and line breaks, \
             and code in backticks as it is; \
             a setting or account it names goes by its own entry's translation",
        );
        for (key, param) in &mut self.params {
            walk.param(key, param);
        }
        for (key, slot) in &mut self.credentials {
            walk.credential(key, slot);
        }
    }
}

struct Walk<F> {
    /// The widget's English name,
    /// even once its own is translated.
    widget: String,
    translate: F,
}

impl<F: FnMut(&ManifestText) -> Option<String>> Walk<F> {
    /// The author's own description of a text follows the one made here.
    fn text(&mut self, place: &str, text: Option<&mut Text>, what: &str) {
        let Some(text) = text.filter(|text| !text.trim().is_empty()) else {
            return;
        };
        let mut description = format!("{} widget, {what}", self.widget);
        if let Some(note) = text.description() {
            description = format!("{description}; {note}");
        }
        let translated = (self.translate)(&ManifestText {
            place: place.to_owned(),
            english: text.to_string(),
            description,
        });
        if let Some(translated) = translated {
            *text = Text::from(translated);
        }
    }

    fn credential(&mut self, key: &CredentialKey, slot: &mut CredentialSlot) {
        let place = format!("manifest.credentials.{}", key.as_str());
        let label = slot.label.to_string();
        self.text(
            &format!("{place}.label"),
            Some(&mut slot.label),
            if slot.required {
                "the label of an account picker in the web app, \
                 also placed inside the sentence “Bind a … for this widget to work.”"
            } else {
                "the label of an account picker in the web app"
            },
        );
        self.text(
            &format!("{place}.description"),
            slot.description.as_mut(),
            &format!("the help under the account picker “{label}” in the web app"),
        );
    }

    fn param(&mut self, key: &ParamKey, param: &mut ParamDefinition) {
        let name = param.name.to_string();
        let named = Named {
            key: key.as_str(),
            name: &name,
        };
        let setting = Setting::Param(named);
        let place = setting.keys().place();
        self.text(
            &format!("{place}.name"),
            Some(&mut param.name),
            "the name of a setting in the web app",
        );
        self.help(&place, param.description.as_mut(), setting);
        match &mut param.kind {
            ParamKind::String(p) => self.string(&place, p, setting),
            ParamKind::Double(p) => self.double(&place, p, setting),
            ParamKind::Integer(p) => self.integer(&place, p, setting),
            ParamKind::Boolean(_) | ParamKind::File(_) => {}
            ParamKind::Timezone(p) => self.timezone(&place, p, setting),
            ParamKind::Array(array) => self.items(named, &mut array.items),
        }
    }

    fn items(&mut self, list: Named<'_>, items: &mut ListItems) {
        match items {
            ListItems::Scalar { kind, .. } => {
                let setting = Setting::Items(list);
                self.scalar(&setting.keys().place(), kind, setting);
            }
            ListItems::Object { object, .. } => {
                for (key, field) in &mut object.fields {
                    let name = field.name.to_string();
                    let setting = Setting::Field {
                        list,
                        field: Named {
                            key: key.as_str(),
                            name: &name,
                        },
                    };
                    let place = setting.keys().place();
                    self.text(
                        &format!("{place}.name"),
                        Some(&mut field.name),
                        &format!(
                            "the name of a field in each row of the list “{}” in the web app",
                            list.name
                        ),
                    );
                    self.help(&place, field.description.as_mut(), setting);
                    self.scalar(&place, &mut field.kind, setting);
                }
            }
        }
    }

    fn scalar(&mut self, place: &str, kind: &mut ScalarKind, setting: Setting<'_>) {
        match kind {
            ScalarKind::String(p) => self.string(place, p, setting),
            ScalarKind::Double(p) => self.double(place, p, setting),
            ScalarKind::Integer(p) => self.integer(place, p, setting),
            ScalarKind::Boolean(_) | ScalarKind::File(_) => {}
            ScalarKind::Timezone(p) => self.timezone(place, p, setting),
        }
    }

    fn string(&mut self, place: &str, param: &mut StringParam, setting: Setting<'_>) {
        self.placeholder(place, param.placeholder.as_mut(), setting);
        for option in &mut param.enum_values {
            self.option(place, &option.value, &mut option.label, setting);
        }
    }

    fn double(&mut self, place: &str, param: &mut DoubleParam, setting: Setting<'_>) {
        self.placeholder(place, param.placeholder.as_mut(), setting);
        self.unit(place, param.unit.as_mut(), setting);
        for option in &mut param.enum_values {
            self.option(place, option.value, &mut option.label, setting);
        }
    }

    fn integer(&mut self, place: &str, param: &mut IntegerParam, setting: Setting<'_>) {
        self.placeholder(place, param.placeholder.as_mut(), setting);
        self.unit(place, param.unit.as_mut(), setting);
        for option in &mut param.enum_values {
            self.option(place, option.value, &mut option.label, setting);
        }
    }

    fn timezone(&mut self, place: &str, param: &mut TimezoneParam, setting: Setting<'_>) {
        self.placeholder(place, param.placeholder.as_mut(), setting);
    }

    fn help(&mut self, place: &str, help: Option<&mut Text>, setting: Setting<'_>) {
        self.text(
            &format!("{place}.description"),
            help,
            &format!(
                "the help for {setting} in the web app; \
                 a setting or account it names goes by its own entry's translation"
            ),
        );
    }

    fn placeholder(&mut self, place: &str, placeholder: Option<&mut Text>, setting: Setting<'_>) {
        self.text(
            &format!("{place}.placeholder"),
            placeholder,
            &format!("the placeholder of {setting} while it is empty, in the web app"),
        );
    }

    fn unit(&mut self, place: &str, unit: Option<&mut Text>, setting: Setting<'_>) {
        self.text(
            &format!("{place}.unit"),
            unit,
            &format!(
                "the unit of {setting}, in brackets after a name in the web app; \
                 a symbol stays as it is"
            ),
        );
    }

    fn option(
        &mut self,
        place: &str,
        value: impl std::fmt::Display,
        label: &mut Text,
        setting: Setting<'_>,
    ) {
        self.text(
            &option_label_place(place, value),
            Some(label),
            &format!(
                "an option of {setting}, in the web app's settings \
                 and wherever the widget draws it"
            ),
        );
    }
}
