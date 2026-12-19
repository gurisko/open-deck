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

//! What a translation must be beside its English: not blank, a pattern
//! the runtime parses, within the length and nesting it parses at all,
//! with the same arguments of the same types, bar a line break it may leave out,
//! no locale-grouped `#`, no argument styled as a number, date or time,
//! and a plural branch for each category its language has and for no other.

use std::collections::{BTreeMap, BTreeSet};

use bmc_intl::Data;
use bmc_intl_pattern::{
    LINE_BREAK_ARGUMENT, MAX_PATTERN_BYTES_FILED, PluralCategories, caught, check_translation,
    dead_plural_branches, missing_plural_branches, parse_pattern, pattern_refusal,
};
use bmc_shared_utils::language::Language;
use formatjs_icu_messageformat_parser::types::Type;
use formatjs_icu_messageformat_parser::{
    ArgumentKind, MessageFormatElement, StructuralComparisonError, is_structurally_same,
    message_arguments,
};

use crate::translator::{Entries, Extraction};

/// The plural categories of a translator file's language, named by its tag.
#[derive(Debug)]
pub struct Plurals {
    pub language: String,
    pub categories: PluralCategories,
}

impl Plurals {
    /// Each plural of `parsed` short of a branch
    /// the language needs or with one it never picks.
    fn problems(&self, parsed: &[MessageFormatElement]) -> Option<String> {
        let clauses: Vec<String> = [
            missing_plural_branches(parsed, &self.categories, &self.language),
            dead_plural_branches(parsed, &self.categories, &self.language),
        ]
        .into_iter()
        .flatten()
        .collect();
        (!clauses.is_empty()).then(|| clauses.join("; "))
    }
}

/// The problems of each translated entry of `entries` against the English `extracted` holds,
/// its plurals held to `plurals`, in id order.
/// An untranslated entry, or one the extraction lacks, is the stale check's.
/// One whose English a device would not parse is passed over, as [`english`] reports it.
#[must_use]
pub fn translations(
    extracted: &Extraction,
    entries: &Entries,
    max_english_bytes: usize,
    plurals: Option<&Plurals>,
) -> Vec<String> {
    entries
        .iter()
        .filter_map(|(id, entry)| {
            Some((
                id,
                entry.translation.as_deref()?,
                &extracted.get(id)?.message,
            ))
        })
        // A device reads such a message as written and never looks at its translations.
        .filter(|(_, _, english)| english_refusal(english, max_english_bytes).is_none())
        .filter_map(|(id, translation, english)| {
            translation_problem(id, english, translation, plurals)
        })
        .collect()
}

/// The messages of `extracted`, in id order, whose English
/// is past `max_english_bytes`, nested deeper than a device parses,
/// respelled for en-XA past what a device parses,
/// or short of a branch for one of English's plural categories or with one it never picks.
#[must_use]
pub fn english(extracted: &Extraction, max_english_bytes: usize) -> Vec<String> {
    let plurals = Plurals {
        language: Language::EN.tag(),
        categories: Data::builtin()
            .plural_categories(Language::EN)
            .expect("BUG: the base data carries English's plural rules"),
    };
    extracted
        .iter()
        .filter_map(|(id, message)| {
            if let Some(why) = english_refusal(&message.message, max_english_bytes) {
                return Some(format!("{id}: the English {why}"));
            }
            if let Some(why) = respelling_refusal(&message.message) {
                return Some(format!("{id}: the English, respelled for en-XA, {why}"));
            }
            // English that does not parse is named against each translation.
            let parsed = parse_pattern(&message.message).ok()?;
            let why = plurals.problems(&parsed)?;
            Some(format!("{id}: in the English, {why}"))
        })
        .collect()
}

/// Why `english` is not a device's to parse on a surface whose English may run to `max_english_bytes`.
/// Never past the filed limit, beyond which the parser's stack would overflow.
fn english_refusal(english: &str, max_english_bytes: usize) -> Option<String> {
    pattern_refusal(english, max_english_bytes.min(MAX_PATTERN_BYTES_FILED))
}

/// Why the en-XA respelling of `english` is not a device's to parse.
/// The pseudo-locale stands in for a wordier language,
/// so the English leaves a translation that much room.
#[must_use]
pub fn respelling_refusal(english: &str) -> Option<String> {
    pattern_refusal(&bmc_intl_pseudo::respell(english), MAX_PATTERN_BYTES_FILED)
}

/// What a translation may not do in the translator's terms,
/// then the device's own verdict, so nothing passes here that a device leaves out,
/// and last its plural branches against `plurals`.
fn translation_problem(
    id: &str,
    english: &str,
    translation: &str,
    plurals: Option<&Plurals>,
) -> Option<String> {
    if translation.trim().is_empty() {
        return Some(format!(
            "{id}: the translation is blank; write one, or null to leave it untranslated"
        ));
    }
    // Before any parse: a pattern nested deep enough overflows the parser's stack,
    // which no guard catches.
    if let Some(why) = pattern_refusal(translation, MAX_PATTERN_BYTES_FILED) {
        return Some(format!("{id}: the translation {why}"));
    }
    let translated = match parse_pattern(translation) {
        Ok(ast) => ast,
        Err(error) => return Some(format!("{id}: {error}")),
    };
    if has_pound(&translated) {
        return Some(format!(
            "{id}: `#` in a plural branch is locale-grouped; write the argument by name"
        ));
    }
    if let Some(name) = styled_argument(&translated) {
        return Some(format!(
            "{id}: a number, date or time style on {{{name}}} ignores the device's preferences; \
             write it as {{{name}}}"
        ));
    }
    let mut source = match parse_pattern(english) {
        Ok(ast) => ast,
        Err(error) => return Some(format!("{id}: the English does not parse: {error}")),
    };
    if !message_arguments(&translated).contains_key(LINE_BREAK_ARGUMENT) {
        drop_line_breaks(&mut source);
    }
    match structurally_same(&source, &translated, id) {
        Ok(()) => match check_translation(Some(english), translation) {
            Ok(_) => plurals.and_then(|plurals| plurals.problems(&translated)),
            Err(why) => Some(why),
        }
        .map(|why| format!("{id}: {why}")),
        Err(Difference::Structure(difference)) => Some(format!(
            "{id}: {}",
            describe(&difference, &source, &translated)
        )),
        Err(Difference::Panic(text)) => Some(format!("{id}: {text}")),
    }
}

/// The difference in the translator's terms: which side lacks what.
fn describe(
    difference: &StructuralComparisonError,
    source: &[MessageFormatElement],
    translated: &[MessageFormatElement],
) -> String {
    match difference {
        StructuralComparisonError::MissingVariable {
            variable, var_type, ..
        } if message_arguments(translated).contains_key(variable) => format!(
            "{} is {} in the English but not in the translation",
            placeholder(variable, *var_type == Type::Tag),
            kind_name(*var_type)
        ),
        StructuralComparisonError::MissingVariable { .. }
        | StructuralComparisonError::DifferentVariableCount { .. } => {
            renamed(&message_arguments(source), &message_arguments(translated))
        }
    }
}

fn renamed(
    english: &BTreeMap<String, BTreeSet<ArgumentKind>>,
    translation: &BTreeMap<String, BTreeSet<ArgumentKind>>,
) -> String {
    let only_in = |side: &BTreeMap<String, BTreeSet<ArgumentKind>>,
                   other: &BTreeMap<String, BTreeSet<ArgumentKind>>| {
        side.iter()
            .filter(|(name, _)| !other.contains_key(*name))
            .map(|(name, kinds)| placeholder(name, kinds.contains(&ArgumentKind::Tag)))
            .collect::<Vec<_>>()
            .join(", ")
    };
    match (only_in(english, translation), only_in(translation, english)) {
        (dropped, added) if added.is_empty() => format!("the translation drops {dropped}"),
        (dropped, added) if dropped.is_empty() => {
            format!("the translation adds {added}, which the English does not have")
        }
        (dropped, added) => format!("the translation has {added} where the English has {dropped}"),
    }
}

/// `name` as a message writes it: `<b>` for a tag, `{count}` for an argument.
fn placeholder(name: &str, is_tag: bool) -> String {
    if is_tag {
        format!("<{name}>")
    } else {
        format!("{{{name}}}")
    }
}

fn kind_name(kind: Type) -> &'static str {
    match kind {
        Type::Literal => "text",
        Type::Argument => "a plain argument",
        Type::Number => "a number",
        Type::Date => "a date",
        Type::Time => "a time",
        Type::Select => "a select",
        Type::Plural => "a plural",
        Type::Pound => "a `#`",
        Type::Tag => "a tag",
    }
}

/// Strips every plain [`LINE_BREAK_ARGUMENT`] from `elements`, in every branch and tag,
/// so the English compares against a translation that needs no break.
fn drop_line_breaks(elements: &mut Vec<MessageFormatElement>) {
    elements.retain(|element| {
        !matches!(
            element,
            MessageFormatElement::Argument(argument) if argument.value == LINE_BREAK_ARGUMENT
        )
    });
    for element in elements {
        match element {
            MessageFormatElement::Plural(plural) => plural
                .options
                .values_mut()
                .for_each(|option| drop_line_breaks(&mut option.value)),
            MessageFormatElement::Select(select) => select
                .options
                .values_mut()
                .for_each(|option| drop_line_breaks(&mut option.value)),
            MessageFormatElement::Tag(tag) => drop_line_breaks(&mut tag.children),
            MessageFormatElement::Literal(_)
            | MessageFormatElement::Argument(_)
            | MessageFormatElement::Number(_)
            | MessageFormatElement::Date(_)
            | MessageFormatElement::Time(_)
            | MessageFormatElement::Pound(_) => {}
        }
    }
}

/// Whether a plural branch prints its count with `#`.
/// `#` formats the count for the locale ("1,234"), while `{count}` prints it as passed.
/// Outside a plural, `#` parses as plain text, so it never shows up here.
fn has_pound(elements: &[MessageFormatElement]) -> bool {
    find_element(elements, &|element| {
        matches!(element, MessageFormatElement::Pound(_)).then_some(())
    })
    .is_some()
}

/// The name of the first argument formatted by the language alone,
/// as `{x, number}`, `{x, date}` or `{x, time}`, which none of the device's preferences reach.
fn styled_argument(elements: &[MessageFormatElement]) -> Option<&str> {
    find_element(elements, &|element| match element {
        MessageFormatElement::Number(styled) => Some(styled.value.as_str()),
        MessageFormatElement::Date(styled) | MessageFormatElement::Time(styled) => {
            Some(styled.value.as_str())
        }
        MessageFormatElement::Literal(_)
        | MessageFormatElement::Argument(_)
        | MessageFormatElement::Plural(_)
        | MessageFormatElement::Select(_)
        | MessageFormatElement::Pound(_)
        | MessageFormatElement::Tag(_) => None,
    })
}

/// What `found` picks out of the first element it picks anything out of,
/// a plural's, a select's or a tag's included.
fn find_element<'a, T>(
    elements: &'a [MessageFormatElement],
    found: &impl Fn(&'a MessageFormatElement) -> Option<T>,
) -> Option<T> {
    elements.iter().find_map(|element| {
        found(element).or_else(|| match element {
            MessageFormatElement::Plural(plural) => plural
                .options
                .values()
                .find_map(|option| find_element(&option.value, found)),
            MessageFormatElement::Select(select) => select
                .options
                .values()
                .find_map(|option| find_element(&option.value, found)),
            MessageFormatElement::Tag(tag) => find_element(&tag.children, found),
            MessageFormatElement::Literal(_)
            | MessageFormatElement::Argument(_)
            | MessageFormatElement::Number(_)
            | MessageFormatElement::Date(_)
            | MessageFormatElement::Time(_)
            | MessageFormatElement::Pound(_) => None,
        })
    })
}

enum Difference {
    Structure(StructuralComparisonError),
    /// The parser's own text: its panic carries nothing typed to phrase.
    Panic(String),
}

/// `is_structurally_same`, with the panic it raises on a variable used
/// with two types in one message taken as the difference it is.
fn structurally_same(
    source: &[MessageFormatElement],
    translated: &[MessageFormatElement],
    id: &str,
) -> Result<(), Difference> {
    caught(|| is_structurally_same(source, translated, id.to_owned()))
        .map_err(|panic| Difference::Panic(panic.said))?
        .map_err(Difference::Structure)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::translator::{Entry, Extracted};
    use bmc_intl_pattern::MAX_PATTERN_BYTES_SENT;

    fn problems(cases: &[(&str, &str, Option<&str>)]) -> Vec<String> {
        problems_within(cases, MAX_PATTERN_BYTES_FILED)
    }

    /// The translation problems of `cases` on a surface whose English may run to `max_english_bytes`.
    fn problems_within(
        cases: &[(&str, &str, Option<&str>)],
        max_english_bytes: usize,
    ) -> Vec<String> {
        let (extracted, entries) = cases
            .iter()
            .map(|(id, english, translation)| {
                (
                    ((*id).to_owned(), Extracted::new(english)),
                    ((*id).to_owned(), Entry::new(english, *translation)),
                )
            })
            .unzip::<_, _, Extraction, Entries>();
        translations(&extracted, &entries, max_english_bytes, None)
    }

    #[test]
    fn a_translation_that_does_not_parse_hides_none_of_the_files_other_problems() {
        let english = "{n, plural, one {{n} day} other {{n} days}}";
        let found = problems(&[
            ("no-other", english, Some("{n, plural, one {{n} 天}}")),
            ("pound", english, Some("{n, plural, other {# 天}}")),
        ]);
        let ids: Vec<&str> = found
            .iter()
            .filter_map(|problem| problem.split_once(':').map(|(id, _)| id))
            .collect();
        assert_eq!(ids, ["no-other", "pound"], "{found:?}");
    }

    #[test]
    fn a_blank_translation_is_reported_and_an_untranslated_entry_is_not() {
        let found = problems(&[
            ("empty", "Clear", Some("")),
            ("spaces", "Clear", Some(" \u{a0}")),
            ("waiting", "Clear", None),
        ]);
        let ids: Vec<&str> = found
            .iter()
            .filter_map(|problem| problem.split_once(':').map(|(id, _)| id))
            .collect();
        assert_eq!(ids, ["empty", "spaces"], "{found:?}");
    }

    #[test]
    fn a_hash_in_a_plural_branch_is_reported_and_a_named_argument_is_not() {
        let found = problems(&[
            (
                "grouped",
                "{n, plural, one {{n} day} other {{n} days}}",
                Some("{n, plural, =0 {无} other {# 天}}"),
            ),
            (
                "ordinal",
                "{n, selectordinal, one {{n}st} other {{n}th}}",
                Some("{n, selectordinal, other {#.}}"),
            ),
            (
                "named",
                "{n, plural, one {{n} day} other {{n} days}}",
                Some("{n, plural, other {{n} 天}}"),
            ),
            ("plain_hash", "Item #{n}", Some("第 #{n} 项")),
            (
                "after_the_plural",
                "{n, plural, other {{n} days}} #",
                Some("{n, plural, other {{n} 天}} #"),
            ),
            (
                "quoted",
                "{n, plural, other {'#' {n}}}",
                Some("{n, plural, other {'#' {n}}}"),
            ),
            (
                "nested_select",
                "{n, plural, other {{g, select, other {#}}}}",
                Some("{n, plural, other {{g, select, other {#}}}}"),
            ),
            ("untranslated", "{n, plural, other {{n} days}}", None),
        ]);
        assert_eq!(
            found,
            [
                "grouped: `#` in a plural branch is locale-grouped; write the argument by name",
                "ordinal: `#` in a plural branch is locale-grouped; write the argument by name",
            ]
        );
    }

    #[test]
    fn a_translation_that_does_not_parse_is_named() {
        let found = problems(&[("broken", "Hello {name}", Some("你好 {name"))]);
        assert!(
            matches!(&found[..], [one] if one.starts_with("broken: ")),
            "{found:?}"
        );
    }

    #[test]
    fn a_translation_of_english_that_does_not_parse_is_named() {
        let found = problems(&[("broken", "Hello {name", Some("你好 {name}"))]);
        assert!(
            matches!(&found[..], [one] if one.starts_with("broken: the English does not parse: ")),
            "{found:?}"
        );
    }

    #[test]
    fn a_translation_with_other_arguments_or_types_is_named() {
        let found = problems(&[
            ("added", "Hello", Some("你好 {name}")),
            (
                "dropped",
                "Hello {name}, <b>{count}</b>",
                Some("你好 {count}"),
            ),
            ("renamed", "Hello {name}", Some("你好 {nom}")),
            ("retyped", "{count, number} items", Some("{count} 项")),
            ("same", "Hello {name}", Some("你好 {name}")),
            ("tag_retyped", "<b>Hi</b>", Some("{b} 你好")),
        ]);
        assert_eq!(
            found,
            [
                "added: the translation adds {name}, which the English does not have",
                "dropped: the translation drops <b>, {name}",
                "renamed: the translation has {nom} where the English has {name}",
                "retyped: {count} is a number in the English but not in the translation",
                "tag_retyped: <b> is a tag in the English but not in the translation",
            ]
        );
    }

    #[test]
    fn a_translation_may_leave_out_the_line_break_and_no_other_argument() {
        let found = problems(&[
            (
                "kept",
                "Hello {name},{br}welcome",
                Some("你好 {name}，{br}欢迎"),
            ),
            (
                "left_out",
                "Hello {name},{br}welcome",
                Some("你好 {name}，欢迎"),
            ),
            (
                "left_out_of_a_branch",
                "{count, plural, one {{count} probe{br}ready} other {{count} probes{br}ready}}",
                Some("{count, plural, other {{count} 个探针已就绪}}"),
            ),
            (
                "left_out_of_a_select",
                "{kind, select, miner {Miner{br}ready} other {Device{br}ready}}",
                Some("{kind, select, miner {矿机已就绪} other {设备已就绪}}"),
            ),
            (
                "left_out_of_a_tag",
                "<b>Miner{br}ready</b>",
                Some("<b>矿机已就绪</b>"),
            ),
            (
                "dropped",
                "Hello {name},{br}welcome",
                Some("你好，{br}欢迎"),
            ),
            ("added", "Hello {name}", Some("你好{br}{name}")),
            ("tag", "<br>Miner</br> ready", Some("矿机已就绪")),
            ("select", "{br, select, a {A} other {B}}", Some("甲")),
            (
                "break_and_tag",
                "Hello {br}<br>{name}</br>",
                Some("你好{name}"),
            ),
        ]);
        assert_eq!(
            found,
            [
                "added: the translation adds {br}, which the English does not have",
                "break_and_tag: the translation drops <br>",
                "dropped: the translation drops {name}",
                "select: the translation drops {br}",
                "tag: the translation drops <br>",
            ]
        );
    }

    #[test]
    fn a_translation_formatjs_panics_on_is_named_not_a_crash() {
        let found = problems(&[(
            "panics",
            "Probe {n, number, 'x'}",
            Some("探探探探探探探{n, number, 'x'}"),
        )]);
        assert!(
            matches!(&found[..], [one] if one.starts_with("panics: formatjs panicked on it")),
            "{found:?}"
        );
    }

    #[test]
    fn a_translation_the_device_leaves_out_for_its_length_is_named() {
        let long = format!("{{n}} {}", "探".repeat(MAX_PATTERN_BYTES_FILED));
        let found = problems(&[("long", "{n} probes", Some(&long))]);
        assert!(
            matches!(&found[..], [one] if one.starts_with("long: the translation holds") && one.contains("past the")),
            "{found:?}"
        );
    }

    #[test]
    fn a_translation_nested_past_the_parsers_reach_is_named_before_it_is_parsed() {
        let nested = "<a>".repeat(2_700);
        let found = problems(&[("nested", "Probe", Some(&nested))]);
        assert!(
            matches!(&found[..], [one] if one.starts_with("nested: the translation holds") && one.contains("of `{` and `<`")),
            "{found:?}"
        );
    }

    #[test]
    fn an_english_too_long_to_parse_is_named_as_the_english() {
        let long = "Probe ".repeat(MAX_PATTERN_BYTES_FILED);
        let extracted = Extraction::from([("long".to_owned(), Extracted::new(&long))]);
        let found = english(&extracted, MAX_PATTERN_BYTES_FILED);
        assert!(
            matches!(&found[..], [one] if one.starts_with("long: the English holds")),
            "{found:?}"
        );
    }

    #[test]
    fn an_english_whose_respelling_is_too_long_to_parse_is_named_as_the_english() {
        let long = "x".repeat(4_096);
        let extracted = Extraction::from([("long".to_owned(), Extracted::new(&long))]);
        let found = english(&extracted, MAX_PATTERN_BYTES_FILED);
        assert!(
            matches!(&found[..], [one] if one.starts_with("long: the English, respelled for en-XA, holds")),
            "{found:?}"
        );
    }

    #[test]
    fn a_translation_of_english_too_long_to_parse_leaves_it_to_the_english_check() {
        let long = "Probe ".repeat(MAX_PATTERN_BYTES_FILED);
        assert_eq!(
            problems(&[("long", &long, Some(&long))]),
            Vec::<String>::new(),
            "reported once per message, not once per translator file, however long its translation"
        );
    }

    #[test]
    fn english_past_the_filed_limit_is_caught_once_whatever_the_surfaces_limit() {
        let long = "x".repeat(MAX_PATTERN_BYTES_FILED + 1);
        let unbounded = usize::MAX;
        assert_eq!(
            problems_within(&[("long", &long, Some("{broken"))], unbounded),
            Vec::<String>::new(),
            "its translations are passed over"
        );
        let extracted = Extraction::from([("long".to_owned(), Extracted::new(&long))]);
        assert_eq!(
            english(&extracted, unbounded).len(),
            1,
            "and the English reported"
        );
    }

    #[test]
    fn a_widget_message_a_device_reads_as_written_has_its_translations_unchecked() {
        let opening = "Hello ";
        let english = format!(
            "{opening}{}",
            "x".repeat(MAX_PATTERN_BYTES_SENT + 1 - opening.len())
        );
        assert_eq!(
            problems_within(
                &[("long", &english, Some("{broken"))],
                MAX_PATTERN_BYTES_SENT
            ),
            Vec::<String>::new(),
            "the device never looks at a translation of English past what it parses"
        );
    }

    #[test]
    fn a_translation_may_not_style_an_argument() {
        for style in ["number", "date", "time"] {
            let cases = [
                ("{n} items".to_owned(), format!("{{n, {style}}} 项"), "n"),
                (
                    "{n, plural, other {{v} items}}".to_owned(),
                    format!("{{n, plural, other {{{{v, {style}}} 项}}}}"),
                    "v",
                ),
                (
                    "{n, plural, other {{n} items}}".to_owned(),
                    format!("{{n, {style}}} {{n, plural, other {{项}}}}"),
                    "n",
                ),
                (
                    "{k, select, other {{v}}}".to_owned(),
                    format!("{{k, select, other {{{{v, {style}}}}}}}"),
                    "v",
                ),
                (
                    "<b>{v}</b> items".to_owned(),
                    format!("<b>{{v, {style}}}</b> 项"),
                    "v",
                ),
            ];
            for (english, translation, name) in &cases {
                let found = problems(&[("styled", english, Some(translation))]);
                assert_eq!(
                    found,
                    [format!(
                        "styled: a number, date or time style on {{{name}}} \
                         ignores the device's preferences; write it as {{{name}}}"
                    )],
                    "{translation}"
                );
            }
        }
    }

    #[test]
    fn a_variable_used_with_two_types_is_a_problem_not_a_crash() {
        // formatjs panics on a tag and an argument of one name, in that order.
        let found = problems(&[("mixed", "{x} <x>a</x>", Some("<x>a</x> {x}"))]);
        assert!(
            matches!(&found[..], [only] if only.contains("conflicting types") && !only.contains("panicked")),
            "{found:?}"
        );
    }

    const DAYS: &str = "{n, plural, one {{n} day} other {{n} days}}";

    /// The problems of `cases` translated into Czech, held to its plural categories.
    fn in_czech(cases: &[(&str, &str, Option<&str>)]) -> Vec<String> {
        use formatjs_icu_messageformat_parser::types::ValidPluralRule::{Few, Many, One, Other};
        let (extracted, entries) = cases
            .iter()
            .map(|(id, english, translation)| {
                (
                    ((*id).to_owned(), Extracted::new(english)),
                    ((*id).to_owned(), Entry::new(english, *translation)),
                )
            })
            .unzip::<_, _, Extraction, Entries>();
        let czech = Plurals {
            language: "cs".to_owned(),
            categories: PluralCategories {
                cardinal: vec![One, Few, Many, Other],
                ordinal: vec![Other],
            },
        };
        translations(&extracted, &entries, MAX_PATTERN_BYTES_FILED, Some(&czech))
    }

    #[test]
    fn a_translation_short_of_a_plural_branch_or_with_one_never_picked_is_named() {
        let found = in_czech(&[
            (
                "short",
                DAYS,
                Some("{n, plural, one {{n} den} other {{n} dní}}"),
            ),
            (
                "dead",
                DAYS,
                Some(
                    "{n, plural, zero {žádný} one {{n} den} few {{n} dny} many {{n} dne} other {{n} dní}}",
                ),
            ),
            (
                "whole",
                DAYS,
                Some("{n, plural, one {{n} den} few {{n} dny} many {{n} dne} other {{n} dní}}"),
            ),
        ]);
        assert_eq!(
            found,
            [
                "dead: the plural on {n} has the `zero` branch cs never picks; \
                 drop it, or write `=0` for that number alone",
                "short: the plural on {n} lacks the `few` and `many` branches cs needs",
            ]
        );
    }

    #[test]
    fn a_plural_both_short_and_with_a_dead_branch_has_both_named_in_one_problem() {
        let found = in_czech(&[(
            "both",
            DAYS,
            Some("{n, plural, zero {žádný} one {{n} den} other {{n} dní}}"),
        )]);
        assert_eq!(
            found,
            [
                "both: the plural on {n} lacks the `few` and `many` branches cs needs; \
              the plural on {n} has the `zero` branch cs never picks; \
              drop it, or write `=0` for that number alone"
            ]
        );
    }

    #[test]
    fn a_translation_refused_otherwise_is_not_held_to_its_plurals_too() {
        let found = in_czech(&[(
            "renamed",
            DAYS,
            Some("{m, plural, one {{m} den} other {{m} dní}}"),
        )]);
        assert!(
            matches!(&found[..], [only] if !only.contains("branch")),
            "one problem, the arguments': {found:?}"
        );
    }

    #[test]
    fn english_short_of_englishs_plural_categories_or_with_a_dead_branch_is_named_as_the_english() {
        let extracted = Extraction::from([
            (
                "exact".to_owned(),
                Extracted::new("{n, plural, =1 {One item} other {{n} items}}"),
            ),
            (
                "zero".to_owned(),
                Extracted::new("{n, plural, zero {No items} one {{n} item} other {{n} items}}"),
            ),
            ("whole".to_owned(), Extracted::new(DAYS)),
        ]);
        assert_eq!(
            english(&extracted, MAX_PATTERN_BYTES_FILED),
            [
                "exact: in the English, the plural on {n} lacks the `one` branch en needs \
                 (`=1` matches 1 alone and stands in for no category)",
                "zero: in the English, the plural on {n} has the `zero` branch en never picks; \
                 drop it, or write `=0` for that number alone",
            ]
        );
    }
}
