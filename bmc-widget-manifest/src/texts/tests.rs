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

use std::collections::BTreeSet;
use std::str::FromStr as _;

use crate::{Manifest, ManifestText, SettingAt};

/// Every kind of text a manifest can hold, each saying what it is.
const MANIFEST: &str = r#"{
            "uid": "550e8400-e29b-41d4-a716-446655440000",
            "version": "1.0.0",
            "name": "Widget name",
            "subname": "Subname",
            "description": "Description",
            "config_help": "Config help",
            "author": {"name": "Author"},
            "binary": "bin/test",
            "supported_viewports": [
                {"type": "rectangular", "min_width": 317, "max_width": 317,
                 "min_height": 238, "max_height": 238}
            ],
            "params": {
                "mode": {
                    "name": "Mode name",
                    "description": "Mode help",
                    "type": "string",
                    "default_value": "a",
                    "placeholder": "Mode placeholder",
                    "enum_values": [
                        {"value": "a", "label": "Mode A"},
                        {"value": "b", "label": "Mode B"}
                    ]
                },
                "limit": {
                    "name": "Limit name",
                    "type": "integer",
                    "default_value": 1,
                    "placeholder": "Limit placeholder",
                    "unit": "Limit unit",
                    "enum_values": [
                        {"value": 1, "label": "Limit one"},
                        {"value": 2, "label": "Limit two"}
                    ]
                },
                "ratio": {
                    "name": "Ratio name",
                    "type": "double",
                    "default_value": 0.5,
                    "unit": "Ratio unit",
                    "enum_values": [
                        {"value": 0.5, "label": "Ratio half"},
                        {"value": 1.0, "label": "Ratio whole"}
                    ]
                },
                "tags": {
                    "name": "Tags name",
                    "type": "array",
                    "max_items": 3,
                    "items": {
                        "type": "string",
                        "placeholder": "Tag placeholder",
                        "enum_values": [
                            {"value": "x", "label": "Tag X"},
                            {"value": "y", "label": "Tag Y"}
                        ]
                    }
                },
                "zone": {
                    "name": "Zone name",
                    "type": "timezone",
                    "default_value": "Europe/Prague",
                    "placeholder": "Zone placeholder"
                },
                "rows": {
                    "name": "Rows name",
                    "type": "array",
                    "max_items": 3,
                    "items": {
                        "type": "object",
                        "fields": {
                            "side": {
                                "name": "Side name",
                                "description": "Side help",
                                "type": "string",
                                "default_value": "l",
                                "enum_values": [
                                    {"value": "l", "label": "Side left"},
                                    {"value": "r", "label": "Side right"}
                                ]
                            },
                            "size": {
                                "name": "Size name",
                                "type": "integer",
                                "optional": true,
                                "placeholder": "Size placeholder",
                                "unit": "Size unit"
                            }
                        }
                    }
                }
            },
            "credentials": {
                "account": {
                    "type": "braiins-pool",
                    "label": "Slot label",
                    "description": "Slot help"
                }
            }
        }"#;

fn manifest() -> Manifest {
    Manifest::from_str(MANIFEST).expect("BUG: the test manifest must be valid")
}

#[test]
fn every_text_a_person_reads_is_found_with_its_place() {
    let manifest = manifest();
    let texts = manifest.texts();
    let found: Vec<_> = texts
        .iter()
        .map(|text| (&*text.place, &*text.english))
        .collect();
    assert_eq!(
        found,
        [
            ("manifest.name", "Widget name"),
            ("manifest.subname", "Subname"),
            ("manifest.description", "Description"),
            ("manifest.config_help", "Config help"),
            ("manifest.params.mode.name", "Mode name"),
            ("manifest.params.mode.description", "Mode help"),
            ("manifest.params.mode.placeholder", "Mode placeholder"),
            ("manifest.params.mode.options.a.label", "Mode A"),
            ("manifest.params.mode.options.b.label", "Mode B"),
            ("manifest.params.limit.name", "Limit name"),
            ("manifest.params.limit.placeholder", "Limit placeholder"),
            ("manifest.params.limit.unit", "Limit unit"),
            ("manifest.params.limit.options.1.label", "Limit one"),
            ("manifest.params.limit.options.2.label", "Limit two"),
            ("manifest.params.ratio.name", "Ratio name"),
            ("manifest.params.ratio.unit", "Ratio unit"),
            ("manifest.params.ratio.options.0.5.label", "Ratio half"),
            ("manifest.params.ratio.options.1.label", "Ratio whole"),
            ("manifest.params.tags.name", "Tags name"),
            ("manifest.params.tags.items.placeholder", "Tag placeholder"),
            ("manifest.params.tags.items.options.x.label", "Tag X"),
            ("manifest.params.tags.items.options.y.label", "Tag Y"),
            ("manifest.params.zone.name", "Zone name"),
            ("manifest.params.zone.placeholder", "Zone placeholder"),
            ("manifest.params.rows.name", "Rows name"),
            ("manifest.params.rows.items.fields.side.name", "Side name"),
            (
                "manifest.params.rows.items.fields.side.description",
                "Side help"
            ),
            (
                "manifest.params.rows.items.fields.side.options.l.label",
                "Side left"
            ),
            (
                "manifest.params.rows.items.fields.side.options.r.label",
                "Side right"
            ),
            ("manifest.params.rows.items.fields.size.name", "Size name"),
            (
                "manifest.params.rows.items.fields.size.placeholder",
                "Size placeholder"
            ),
            ("manifest.params.rows.items.fields.size.unit", "Size unit"),
            ("manifest.credentials.account.label", "Slot label"),
            ("manifest.credentials.account.description", "Slot help"),
        ]
    );
}

#[test]
fn a_texts_id_is_the_one_packages_already_hold() {
    let text = ManifestText {
        place: "manifest.params.mode.options.a.label".to_owned(),
        english: "Mode A".to_owned(),
        description: "Any description".to_owned(),
    };
    assert_eq!(text.id(), "c/PYl6NZy9");
}

#[test]
fn a_translated_text_stands_in_the_place_of_its_english() {
    let manifest = manifest();
    let translated = manifest.translated(|text| Some(format!("{} in Czech", text.english)));
    let expected: Vec<_> = manifest
        .texts()
        .into_iter()
        .map(|text| (text.place, format!("{} in Czech", text.english)))
        .collect();
    let found: Vec<_> = translated
        .texts()
        .into_iter()
        .map(|text| (text.place, text.english))
        .collect();
    assert_eq!(found, expected);
}

#[test]
fn a_text_with_no_translation_stays_english() {
    let manifest = manifest();
    assert_eq!(manifest.translated(|_| None).texts(), manifest.texts());
}

#[test]
fn an_empty_text_is_not_one_to_translate() {
    let mut manifest = manifest();
    manifest.subname = Some("  ".into());
    assert!(
        manifest
            .texts()
            .iter()
            .all(|text| !text.english.trim().is_empty())
    );
}

#[test]
fn texts_of_the_same_english_in_different_settings_are_told_apart() {
    let mut manifest = manifest();
    for param in manifest.params.values_mut() {
        param.description = Some("Same help".into());
    }
    let ids: BTreeSet<_> = manifest
        .texts()
        .iter()
        .filter(|text| text.english == "Same help")
        .map(ManifestText::id)
        .collect();
    assert_eq!(ids.len(), manifest.params.len());
}

/// An option's label sits in the param's kind, which serde reads apart from its name.
#[test]
fn an_authors_note_follows_the_description_and_keeps_the_id() {
    let described = MANIFEST
        .replace(
            r#""name": "Mode name""#,
            r#""name": {"message": "Mode name", "description": "what the mode switches"}"#,
        )
        .replace(
            r#""label": "Mode B""#,
            r#""label": {"message": "Mode B", "description": "the second mode"}"#,
        );
    let described = Manifest::from_str(&described).expect("BUG: described texts are valid");
    for (place, note) in [
        ("manifest.params.mode.name", "what the mode switches"),
        ("manifest.params.mode.options.b.label", "the second mode"),
    ] {
        let at = |manifest: &Manifest| {
            manifest
                .texts()
                .into_iter()
                .find(|text| text.place == place)
                .expect("BUG: the test manifest has the text")
        };
        let (plain, described) = (at(&manifest()), at(&described));
        assert_eq!(
            described.description,
            format!("{}; {note}", plain.description),
            "{place}"
        );
        assert_eq!(described.id(), plain.id(), "{place}");
    }
}

#[test]
fn an_option_label_is_found_for_a_param_its_items_and_a_row_field() {
    let manifest = manifest();
    let label = |of, value: &str| manifest.option_label(of, value).map(|text| text.english);
    assert_eq!(
        label(SettingAt::Param("mode"), "b").as_deref(),
        Some("Mode B")
    );
    assert_eq!(
        label(SettingAt::Items("tags"), "y").as_deref(),
        Some("Tag Y")
    );
    let side = SettingAt::Field {
        list: "rows",
        field: "side",
    };
    assert_eq!(label(side, "r").as_deref(), Some("Side right"));
    assert_eq!(label(SettingAt::Param("mode"), "z"), None);
}
