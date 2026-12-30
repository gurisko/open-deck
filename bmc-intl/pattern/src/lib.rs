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

//! What the runtime takes as a message pattern: the limits it refuses one past,
//! the parse it guards against formatjs panicking, a translation's checks,
//! its plural branches against its language's categories, and the pattern of plain text.
//!
//! The runtime and the tools that verify translator files share these,
//! so nothing passes a check that a device leaves out.

mod plurals;

pub use plurals::{PluralCategories, dead_plural_branches, missing_plural_branches};

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Once;

use formatjs_icu_messageformat::Options;
use formatjs_icu_messageformat_parser::parser::Parser;
use formatjs_icu_messageformat_parser::{ArgumentKind, MessageFormatElement, message_arguments};

/// The most `{` and `<` a pattern the parser is handed may hold,
/// five times those of the busiest message that ships.
///
/// The parser recurses once per nesting level with no limit
/// of its own, and a pattern nested thousands deep overflows
/// the stack, which nothing can catch.
///
/// Each level opens with one of the two, closed or not,
/// so their count bounds the depth. A quoted one counts too,
/// and so does the `<` of a closing tag,
/// which only refuses a pattern sooner.
pub const MAX_PATTERN_OPENERS: usize = 64;

/// The longest English a widget may send to be worded,
/// several times the longest copy the device draws.
pub const MAX_PATTERN_BYTES_SENT: usize = 2_048;

/// The longest translation or source a translator file may hold,
/// five times the longest help text a shipped widget's manifest has.
pub const MAX_PATTERN_BYTES_FILED: usize = 8_192;

/// Why `pattern` is not the parser's to read, if it is not.
#[must_use]
pub fn pattern_refusal(pattern: &str, max_bytes: usize) -> Option<String> {
    if pattern.len() > max_bytes {
        return Some(format!(
            "holds {} bytes, past the {max_bytes} it may",
            pattern.len()
        ));
    }
    let openers = pattern
        .bytes()
        .filter(|byte| matches!(byte, b'{' | b'<'))
        .count();
    (openers > MAX_PATTERN_OPENERS)
        .then(|| format!("holds {openers} of `{{` and `<`, past the {MAX_PATTERN_OPENERS} it may"))
}

/// What formatjs makes of the text `read` hands it, or what it panicked with.
///
/// Its parsers take a count of characters for a byte offset,
/// and panic on some text in a multi-byte script:
/// - ahead of a quoted argument style, in formatjs_icu_messageformat_parser 1.1.1,
///   `bump_until`. `探探探探探探探{n, number, 'x'}` panics.
///   Another length of text ahead may panic, misparse or parse;
/// - after a number skeleton's stem, in formatjs_icu_skeleton_parser 0.1.2: `{n, number, ::E探}`.
///
/// The panic hook stays silent on this thread while `read` runs,
/// so a caught panic is reported by its caller, not logged as a crash.
/// Panics on other threads still reach the hook.
/// The hook is wrapped once, around whichever is installed at the first call;
/// one installed later replaces the wrapper, and caught panics reach it again.
///
/// # Errors
///
/// What formatjs panicked with, and where.
pub fn caught<T>(read: impl FnOnce() -> T) -> Result<T, Panic> {
    catch_unwind(AssertUnwindSafe(|| quietly(read))).map_err(|payload| Panic {
        said: payload
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| payload.downcast_ref::<&str>().copied())
            .unwrap_or("no message")
            .to_owned(),
        at: RAISED_AT.try_with(Cell::take).ok().flatten(),
    })
}

/// A panic [`caught`] stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Panic {
    pub said: String,
    /// Where it was raised, as the silenced hook saw it.
    pub at: Option<String>,
}

impl fmt::Display for Panic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.at {
            Some(at) => write!(f, "{}, at {at}", self.said),
            None => f.write_str(&self.said),
        }
    }
}

thread_local! {
    static QUIET: Cell<bool> = const { Cell::new(false) };
    static RAISED_AT: Cell<Option<String>> = const { Cell::new(None) };
}

/// `read` run with the panic hook silent on this thread,
/// the hook keeping only where a panic was raised.
fn quietly<T>(read: impl FnOnce() -> T) -> T {
    /// The flag as it was before, put back when `read` returns
    /// or unwinds, so a nested call leaves its caller silent.
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            QUIET.set(self.0);
        }
    }
    static QUIET_HOOK: Once = Once::new();
    QUIET_HOOK.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if QUIET.get() {
                let at = info.location().map(ToString::to_string);
                let _ = RAISED_AT.try_with(|raised| raised.set(at));
            } else {
                previous(info);
            }
        }));
    });
    // A location left by a panic something else caught is not this call's.
    let _ = RAISED_AT.try_with(|raised| raised.set(None));
    let _restore = Restore(QUIET.replace(true));
    read()
}

/// `pattern` parsed exactly as the runtime parses it.
///
/// # Errors
///
/// Why it does not parse, or what formatjs panicked with.
pub fn parse_pattern(pattern: &str) -> Result<Vec<MessageFormatElement>, String> {
    caught(|| Parser::new(pattern, Options::default_parser_options()).parse())
        .map_err(|panic| format!("formatjs panicked on it: {panic}"))?
        .map_err(|error| error.to_string())
}

/// The argument a message places a line break with.
/// A translation may leave it out: a break
/// its language does not need carries no value.
pub const LINE_BREAK_ARGUMENT: &str = "br";

/// Whether `translation` uses exactly the arguments its `source` uses,
/// across every branch, each only in a role its value fills:
/// one it adds goes unfilled when the message formats, one it drops loses a value,
/// and one in a role the source does not give it, such as a tag turned plain,
/// is handed a value formatjs refuses.
///
/// A translation may leave out a role the source also uses the argument in.
/// It may place a count plain, as a language without plurals writes `{n}`,
/// and a select's value plain, as a select's own branch may already print it.
/// That leniency is a device's, for third-party packs no `intl verify` checks:
/// this repo's files are held to the English's shape, each argument's kind kept.
///
/// Leaving out a [`LINE_BREAK_ARGUMENT`] the source only places plain
/// is allowed everywhere, `intl verify` included.
///
/// A source that is not a pattern cannot be compared and passes.
fn same_arguments(source: &str, translation: &[MessageFormatElement]) -> Result<(), String> {
    let Ok(source) = parse_pattern(source) else {
        return Ok(());
    };
    let (mut wanted, given) = (message_arguments(&source), message_arguments(translation));
    let plain_line_break = wanted
        .get(LINE_BREAK_ARGUMENT)
        .is_some_and(|kinds| kinds.iter().all(|kind| *kind == ArgumentKind::Value));
    if plain_line_break && !given.contains_key(LINE_BREAK_ARGUMENT) {
        wanted.remove(LINE_BREAK_ARGUMENT);
    }
    let filled = |name: &String, kind: &ArgumentKind| {
        wanted.get(name).is_some_and(|roles| {
            roles.contains(kind)
                || (*kind == ArgumentKind::Value
                    && (roles.contains(&ArgumentKind::Number)
                        || roles.contains(&ArgumentKind::Select)))
        })
    };
    if wanted.keys().eq(given.keys())
        && given
            .iter()
            .all(|(name, kinds)| kinds.iter().all(|kind| filled(name, kind)))
    {
        return Ok(());
    }
    let listed = |arguments: &BTreeMap<String, BTreeSet<ArgumentKind>>| {
        arguments
            .iter()
            .flat_map(|(name, kinds)| kinds.iter().map(move |kind| placeholder(name, *kind)))
            .collect::<Vec<_>>()
            .join(", ")
    };
    Err(format!(
        "the source's arguments are [{}], the translation's [{}]",
        listed(&wanted),
        listed(&given)
    ))
}

/// How `name` reads in a pattern in the role `kind`.
fn placeholder(name: &str, kind: ArgumentKind) -> String {
    match kind {
        ArgumentKind::Value => format!("{{{name}}}"),
        ArgumentKind::Number => format!("{{{name}}} as a count or number"),
        ArgumentKind::DateTime => format!("{{{name}}} as a date or time"),
        ArgumentKind::Select => format!("{{{name}}} as a select"),
        ArgumentKind::Tag => format!("<{name}>"),
    }
}

/// A pack's translation as the runtime will take it: ICU MessageFormat that parses,
/// with the same arguments as the `source` beside it, in roles they fill,
/// when the entry carries one,
/// and neither of the two past [`MAX_PATTERN_BYTES_FILED`] or [`MAX_PATTERN_OPENERS`].
///
/// Returns the translation as parsed, for any further check.
///
/// # Errors
///
/// Why the runtime leaves the translation out.
pub fn check_translation(
    source: Option<&str>,
    translation: &str,
) -> Result<Vec<MessageFormatElement>, String> {
    if let Some(why) = pattern_refusal(translation, MAX_PATTERN_BYTES_FILED) {
        return Err(format!("it {why}"));
    }
    if let Some(why) = source.and_then(|source| pattern_refusal(source, MAX_PATTERN_BYTES_FILED)) {
        return Err(format!("its source {why}"));
    }
    let parsed = parse_pattern(translation)?;
    if let Some(source) = source {
        same_arguments(source, &parsed)?;
    }
    Ok(parsed)
}

/// `text` as a pattern that says it back,
/// with no arguments and no tags.
#[must_use]
pub fn literal_pattern(text: &str) -> String {
    let mut pattern = String::with_capacity(text.len());
    let mut quoted = false;
    for character in text.chars() {
        match character {
            // A doubled apostrophe is one, inside a quote or out.
            '\'' => pattern.push_str("''"),
            special @ ('{' | '}' | '<' | '>') => {
                if !quoted {
                    pattern.push('\'');
                    quoted = true;
                }
                pattern.push(special);
            }
            plain => {
                if quoted {
                    pattern.push('\'');
                    quoted = false;
                }
                pattern.push(plain);
            }
        }
    }
    if quoted {
        pattern.push('\'');
    }
    pattern
}

#[cfg(test)]
mod tests {
    use super::{MessageFormatElement, check_translation, literal_pattern, parse_pattern};

    #[test]
    fn a_translation_using_an_argument_in_another_role_is_refused() {
        assert_eq!(
            check_translation(Some("Press <b>here</b> to {act}"), "{act}: press {b}").map(|_| ()),
            Err(
                "the source's arguments are [{act}, <b>], the translation's [{act}, {b}]"
                    .to_owned()
            ),
            "a tag turned plain is handed a value formatjs refuses"
        );
        assert!(
            check_translation(Some("Press <b>here</b> to {act}"), "{act}: <b>press</b>").is_ok(),
            "the same roles in another order"
        );
        assert!(
            check_translation(Some("Press {b} to go"), "<b>按</b>").is_err(),
            "a plain argument turned into a tag"
        );
        assert!(
            check_translation(Some("{x} done"), "{x, plural, other {{x} 完成}}").is_err(),
            "a plain argument turned into a count, which an unchecked value may fill"
        );
        assert!(
            check_translation(
                Some("{s, select, on {On} other {Off}}"),
                "{s, plural, other {开}}"
            )
            .is_err(),
            "a select turned into a count"
        );
    }

    #[test]
    fn a_translation_may_place_a_count_or_a_selects_value_plain_or_leave_it_out() {
        for (source, translation) in [
            (
                "{count, plural, one {The file} other {The files}}",
                "{count, plural, other {{count} 个文件}}",
            ),
            (
                "{n, plural, one {a probe} other {{n} probes}}",
                "{n, plural, other {探针}}",
            ),
            (
                "{state, select, on {On} other {Off ({state})}}",
                "{state, select, on {开} other {关}}",
            ),
            (
                "{state, select, on {On} other {Off}}",
                "{state, select, other {{state}}}",
            ),
        ] {
            assert_eq!(
                check_translation(Some(source), translation).map(|_| ()),
                Ok(()),
                "{translation:?} for {source:?}"
            );
        }
    }

    const WITH_BREAK: &str = "Hello {name},{br}you have {count} probes";

    #[test]
    fn a_translation_may_keep_the_line_break() {
        assert!(
            check_translation(Some(WITH_BREAK), "你好 {name}，{br}你有 {count} 个探针").is_ok()
        );
    }

    #[test]
    fn a_translation_may_leave_out_the_line_break() {
        assert!(check_translation(Some(WITH_BREAK), "你好 {name}，你有 {count} 个探针").is_ok());
    }

    #[test]
    fn a_translation_may_not_leave_out_another_argument_beside_the_break() {
        assert!(check_translation(Some(WITH_BREAK), "你好，{br}你有 {count} 个探针").is_err());
    }

    #[test]
    fn a_translation_may_not_add_a_break_the_english_lacks() {
        assert!(check_translation(Some("Hello {name}"), "你好{br}{name}").is_err());
    }

    #[test]
    fn a_translation_may_not_leave_out_a_tag_named_br() {
        assert!(check_translation(Some("Hello <br>{name}</br>"), "你好{name}").is_err());
    }

    #[test]
    fn a_translation_may_not_leave_out_a_select_named_br() {
        assert!(check_translation(Some("{br, select, a {A} other {B}}"), "甲").is_err());
    }

    #[test]
    fn a_translation_may_not_leave_out_a_br_used_as_a_break_and_a_tag() {
        assert!(check_translation(Some("Hello {br}<br>{name}</br>"), "你好{name}").is_err());
    }

    #[test]
    fn a_pattern_parses_as_the_runtime_parses_it() {
        assert!(parse_pattern("Connect to {ssid}").is_ok());
        assert!(parse_pattern("Connect to {ssid").is_err());
        assert!(
            parse_pattern("{count, plural, one {{count} probe}}").is_err(),
            "the runtime requires an `other` branch"
        );
    }

    #[test]
    fn a_literal_pattern_says_its_text_back() {
        for text in [
            "Units",
            "the account's key",
            "{}",
            "{'}",
            "'{",
            "}'",
            "''",
            "<b>bold</b> > plain",
            "# heading\n\n- an item\n- 50 % of {max}\n",
            "探探探探探探探{n, 'x'}",
        ] {
            let pattern = literal_pattern(text);
            let parsed = parse_pattern(&pattern)
                .unwrap_or_else(|why| panic!("{pattern:?} does not parse: {why}"));
            let said: String = parsed
                .iter()
                .map(|element| {
                    let MessageFormatElement::Literal(literal) = element else {
                        panic!("{pattern:?} holds more than text: {element:?}");
                    };
                    literal.value.as_str()
                })
                .collect();
            assert_eq!(said, text, "from {pattern:?}");
        }
    }
}
