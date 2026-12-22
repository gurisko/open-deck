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

//! A text a person reads, with what its author tells the translator.

use std::borrow::Cow;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::de::{Error as _, MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Value, json};

/// Plain English, written either as a string
/// or as `{ "message": …, "description": … }`,
/// the description saying what the text is to its translator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Text {
    message: String,
    description: Option<String>,
}

impl Text {
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.message
    }

    /// What the author tells the translator, if anything.
    #[must_use]
    pub fn description(&self) -> Option<&str> {
        self.description.as_deref()
    }
}

impl From<String> for Text {
    fn from(message: String) -> Self {
        Self {
            message,
            description: None,
        }
    }
}

impl From<&str> for Text {
    fn from(message: &str) -> Self {
        Self::from(message.to_owned())
    }
}

impl From<Text> for String {
    fn from(text: Text) -> Self {
        text.message
    }
}

impl std::ops::Deref for Text {
    type Target = str;

    fn deref(&self) -> &str {
        &self.message
    }
}

impl PartialEq<&str> for Text {
    fn eq(&self, other: &&str) -> bool {
        self.message == *other
    }
}

impl std::fmt::Display for Text {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

#[derive(Serialize, Deserialize)]
struct Described<M> {
    message: M,
    description: M,
}

impl Serialize for Text {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match &self.description {
            None => serializer.serialize_str(&self.message),
            Some(description) => Described {
                message: &self.message,
                description,
            }
            .serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for Text {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Written;

        impl<'de> Visitor<'de> for Written {
            type Value = Text;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a string, or an object with a `message` and a `description`")
            }

            fn visit_str<E: serde::de::Error>(self, message: &str) -> Result<Text, E> {
                Ok(Text::from(message))
            }

            fn visit_string<E: serde::de::Error>(self, message: String) -> Result<Text, E> {
                Ok(Text::from(message))
            }

            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Text, A::Error> {
                let Described {
                    message,
                    description,
                } = Described::<String>::deserialize(
                    serde::de::value::MapAccessDeserializer::new(map),
                )?;
                if description.trim().is_empty() {
                    return Err(A::Error::custom("a text's `description` must not be blank"));
                }
                Ok(Text {
                    message,
                    description: Some(description),
                })
            }
        }

        deserializer.deserialize_any(Written)
    }
}

impl JsonSchema for Text {
    fn schema_name() -> Cow<'static, str> {
        "Text".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        Text::schema_of(&json!({ "type": "string" }))
    }
}

/// Schemas for a field whose English is bounded, for `#[schemars(schema_with = …)]`.
/// A bound beside a `$ref` to [`Text`] would reach the plain string alone,
/// since JSON Schema judges a length on strings only.
impl Text {
    #[must_use]
    pub fn at_most<const MAX: usize>(_: &mut SchemaGenerator) -> Schema {
        Text::schema_of(&json!({ "type": "string", "maxLength": MAX }))
    }

    #[must_use]
    pub fn optional_at_most<const MAX: usize>(generator: &mut SchemaGenerator) -> Schema {
        nullable(Text::at_most::<MAX>(generator))
    }

    #[must_use]
    pub fn optional_non_empty(_: &mut SchemaGenerator) -> Schema {
        nullable(Text::schema_of(
            &json!({ "type": "string", "minLength": 1 }),
        ))
    }

    /// Either form, its English held to the `english` string schema.
    fn schema_of(english: &Value) -> Schema {
        let mut message = english.clone();
        message["description"] = "The text itself.".into();
        json_schema!({
            "description": "Plain English, or an object giving it with a note for its translator.",
            "anyOf": [
                english,
                {
                    "type": "object",
                    "properties": {
                        "message": message,
                        "description": {
                            "type": "string",
                            "minLength": 1,
                            "description": "What the text is, for its translator."
                        }
                    },
                    "required": ["message", "description"]
                }
            ]
        })
    }
}

fn nullable(mut schema: Schema) -> Schema {
    schema
        .get_mut("anyOf")
        .and_then(Value::as_array_mut)
        .expect("BUG: a text's schema is an `anyOf` of its forms")
        .push(json!({ "type": "null" }));
    schema
}

#[cfg(test)]
mod tests {
    use super::Text;

    #[test]
    fn a_plain_string_reads_and_writes_as_one() {
        let text: Text = serde_json::from_str(r#""Sizing""#).expect("BUG: a string is a text");
        assert_eq!((text.as_str(), text.description()), ("Sizing", None));
        assert_eq!(
            serde_json::to_string(&text).expect("BUG: a text writes"),
            r#""Sizing""#
        );
    }

    #[test]
    fn a_described_text_keeps_its_description_both_ways() {
        let written = r#"{"message":"Sizing","description":"how the image fills the widget"}"#;
        let text: Text = serde_json::from_str(written).expect("BUG: a described text");
        assert_eq!(
            (text.as_str(), text.description()),
            ("Sizing", Some("how the image fills the widget"))
        );
        assert_eq!(
            serde_json::to_string(&text).expect("BUG: a text writes"),
            written
        );
    }

    #[test]
    fn an_object_without_a_description_or_with_a_blank_one_is_refused() {
        for written in [
            r#"{"message":"Sizing"}"#,
            r#"{"message":"Sizing","description":" "}"#,
            "7",
        ] {
            assert!(
                serde_json::from_str::<Text>(written).is_err(),
                "{written} read as a text"
            );
        }
    }
}
