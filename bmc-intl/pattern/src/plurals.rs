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

//! A message's plural branches against its language's CLDR categories.
//!
//! The runtime picks an exact `=N` branch first, then the branch
//! for the number's category, then `other`: a missing category's
//! numbers read in the `other` form, and a branch for a category
//! the language lacks is never picked.

use std::fmt;

use formatjs_icu_messageformat_parser::MessageFormatElement;
use formatjs_icu_messageformat_parser::types::{PluralElement, PluralType, ValidPluralRule};

/// The categories a language's CLDR rules sort numbers into,
/// cardinal for a plural and ordinal for a selectordinal.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PluralCategories {
    pub cardinal: Vec<ValidPluralRule>,
    pub ordinal: Vec<ValidPluralRule>,
}

impl PluralCategories {
    fn of(&self, plural: &PluralElement) -> &[ValidPluralRule] {
        match plural.plural_type {
            PluralType::Cardinal => &self.cardinal,
            PluralType::Ordinal => &self.ordinal,
        }
    }
}

/// Each plural and selectordinal of `elements` short of a branch
/// for one of `language`'s `categories`, a clause each, joined by `; `.
#[must_use]
pub fn missing_plural_branches(
    elements: &[MessageFormatElement],
    categories: &PluralCategories,
    language: impl fmt::Display,
) -> Option<String> {
    clauses(elements, |plural| {
        let missing: Vec<&ValidPluralRule> = categories
            .of(plural)
            .iter()
            .filter(|category| !plural.options.contains_key(*category))
            .collect();
        let named = branches(&missing)?;
        let exact: Vec<&str> = missing
            .iter()
            .filter_map(|category| exact_for(category))
            .filter(|exact| has_exact(plural, exact))
            .collect();
        let numbers: Vec<&str> = exact
            .iter()
            .map(|exact| exact.trim_start_matches('='))
            .collect();
        let hint = match (&exact[..], &numbers[..]) {
            ([], _) => String::new(),
            ([one], [number]) => {
                format!(" (`{one}` matches {number} alone and stands in for no category)")
            }
            _ => format!(
                " ({} match {} alone and stand in for no category)",
                listed(&exact),
                numbers.join(" and ")
            ),
        };
        Some(format!(
            "the {} lacks the {named} {language} needs{hint}",
            described(plural)
        ))
    })
}

/// Each plural and selectordinal of `elements` with a branch
/// for a category `language`'s `categories` lack, a clause
/// each, joined by `; `.
#[must_use]
pub fn dead_plural_branches(
    elements: &[MessageFormatElement],
    categories: &PluralCategories,
    language: impl fmt::Display,
) -> Option<String> {
    clauses(elements, |plural| {
        let held = categories.of(plural);
        let dead: Vec<&ValidPluralRule> = plural
            .options
            .keys()
            // The parser files any word that names no category as an exact
            // selector too, though only `=N` matches a number.
            .filter(
                |branch| !matches!(branch, ValidPluralRule::Exact(exact) if exact.starts_with('=')),
            )
            .filter(|branch| !held.contains(branch))
            .collect();
        let named = branches(&dead)?;
        let exact: Vec<&str> = dead
            .iter()
            .filter_map(|branch| exact_for(branch))
            .filter(|exact| !has_exact(plural, exact))
            .collect();
        let them = if dead.len() == 1 { "it" } else { "them" };
        let fix = match exact[..] {
            [] => format!("drop {them}"),
            [one] => format!("drop {them}, or write `{one}` for that number alone"),
            _ => format!(
                "drop {them}, or write {} for those numbers alone",
                listed(&exact)
            ),
        };
        Some(format!(
            "the {} has the {named} {language} never picks; {fix}",
            described(plural)
        ))
    })
}

/// What `clause` says of each plural in `elements`, joined by `; `.
fn clauses(
    elements: &[MessageFormatElement],
    clause: impl Fn(&PluralElement) -> Option<String>,
) -> Option<String> {
    let said: Vec<String> = plurals(elements).into_iter().filter_map(clause).collect();
    (!said.is_empty()).then(|| said.join("; "))
}

/// Every plural and selectordinal in `elements`,
/// those inside another's branches, a select's or a tag included.
fn plurals(elements: &[MessageFormatElement]) -> Vec<&PluralElement> {
    elements
        .iter()
        .flat_map(|element| match element {
            MessageFormatElement::Plural(plural) => std::iter::once(plural)
                .chain(
                    plural
                        .options
                        .values()
                        .flat_map(|option| plurals(&option.value)),
                )
                .collect(),
            MessageFormatElement::Select(select) => select
                .options
                .values()
                .flat_map(|option| plurals(&option.value))
                .collect(),
            MessageFormatElement::Tag(tag) => plurals(&tag.children),
            MessageFormatElement::Literal(_)
            | MessageFormatElement::Argument(_)
            | MessageFormatElement::Number(_)
            | MessageFormatElement::Date(_)
            | MessageFormatElement::Time(_)
            | MessageFormatElement::Pound(_) => Vec::new(),
        })
        .collect()
}

/// `the plural on {count}`, `the selectordinal on {place}`.
fn described(plural: &PluralElement) -> String {
    let kind = match plural.plural_type {
        PluralType::Cardinal => "plural",
        PluralType::Ordinal => "selectordinal",
    };
    format!("{kind} on {{{}}}", plural.value)
}

/// `` `few` branch ``, `` `few` and `many` branches ``; none for no categories.
fn branches(categories: &[&ValidPluralRule]) -> Option<String> {
    let named: Vec<&str> = categories
        .iter()
        .map(|category| category.as_str())
        .collect();
    match named[..] {
        [] => None,
        [one] => Some(format!("`{one}` branch")),
        _ => Some(format!("{} branches", listed(&named))),
    }
}

/// `` `a` ``, `` `a` and `b` ``, `` `a`, `b` and `c` ``.
fn listed(names: &[&str]) -> String {
    let quoted: Vec<String> = names.iter().map(|name| format!("`{name}`")).collect();
    match quoted.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => quoted.concat(),
    }
}

/// The exact value a translator writes for a category named after one number.
fn exact_for(category: &ValidPluralRule) -> Option<&'static str> {
    match category {
        ValidPluralRule::Zero => Some("=0"),
        ValidPluralRule::One => Some("=1"),
        ValidPluralRule::Two => Some("=2"),
        ValidPluralRule::Few
        | ValidPluralRule::Many
        | ValidPluralRule::Other
        | ValidPluralRule::Exact(_) => None,
    }
}

fn has_exact(plural: &PluralElement, exact: &str) -> bool {
    plural
        .options
        .contains_key(&ValidPluralRule::Exact(exact.to_owned()))
}

#[cfg(test)]
mod tests {
    use formatjs_icu_messageformat_parser::types::ValidPluralRule::{Few, Many, One, Other, Two};

    use super::{PluralCategories, dead_plural_branches, missing_plural_branches};
    use crate::parse_pattern;

    fn czech() -> PluralCategories {
        PluralCategories {
            cardinal: vec![One, Few, Many, Other],
            ordinal: vec![Other],
        }
    }

    fn english() -> PluralCategories {
        PluralCategories {
            cardinal: vec![One, Other],
            ordinal: vec![One, Two, Few, Other],
        }
    }

    fn other_alone() -> PluralCategories {
        PluralCategories {
            cardinal: vec![Other],
            ordinal: vec![Other],
        }
    }

    fn missing(pattern: &str, categories: &PluralCategories, language: &str) -> Option<String> {
        let parsed = parse_pattern(pattern).expect("BUG: a test pattern parses");
        missing_plural_branches(&parsed, categories, language)
    }

    fn dead(pattern: &str, categories: &PluralCategories, language: &str) -> Option<String> {
        let parsed = parse_pattern(pattern).expect("BUG: a test pattern parses");
        dead_plural_branches(&parsed, categories, language)
    }

    #[test]
    fn a_plural_short_of_its_languages_categories_names_each_it_lacks() {
        assert_eq!(
            missing("{n, plural, one {{n} den} other {{n} dní}}", &czech(), "cs").as_deref(),
            Some("the plural on {n} lacks the `few` and `many` branches cs needs")
        );
        assert_eq!(
            missing(
                "{n, plural, one {{n} den} few {{n} dny} many {{n} dne} other {{n} dní}}",
                &czech(),
                "cs"
            ),
            None
        );
    }

    #[test]
    fn a_language_with_other_alone_needs_nothing_more() {
        assert_eq!(
            missing("{n, plural, other {{n} 天}}", &other_alone(), "zh"),
            None
        );
    }

    #[test]
    fn an_exact_value_stands_in_for_no_category_and_says_so() {
        assert_eq!(
            missing(
                "{n, plural, =1 {jeden den} few {{n} dny} many {{n} dne} other {{n} dní}}",
                &czech(),
                "cs"
            )
            .as_deref(),
            Some(
                "the plural on {n} lacks the `one` branch cs needs \
                 (`=1` matches 1 alone and stands in for no category)"
            )
        );
    }

    #[test]
    fn an_exact_value_for_no_missing_category_gives_no_hint() {
        assert_eq!(
            missing(
                "{n, plural, =5 {pět} one {{n} den} other {{n} dní}}",
                &czech(),
                "cs"
            )
            .as_deref(),
            Some("the plural on {n} lacks the `few` and `many` branches cs needs")
        );
    }

    #[test]
    fn a_plural_in_a_select_a_tag_or_another_plural_is_held_too() {
        for (pattern, lacking) in [
            (
                "{g, select, other {{n, plural, one {{n} den} few {{n} dny} other {{n} dní}}}}",
                "the plural on {n} lacks the `many` branch cs needs",
            ),
            (
                "<b>{n, plural, one {{n} den} few {{n} dny} other {{n} dní}}</b>",
                "the plural on {n} lacks the `many` branch cs needs",
            ),
            (
                "{n, plural, one {{h, plural, one {{h} hodina} other {{h} hodin}}} \
                 few {{n} dny} many {{n} dne} other {{n} dní}}",
                "the plural on {h} lacks the `few` and `many` branches cs needs",
            ),
        ] {
            assert_eq!(
                missing(pattern, &czech(), "cs").as_deref(),
                Some(lacking),
                "{pattern}"
            );
        }
    }

    #[test]
    fn each_deficient_plural_has_a_clause_of_its_own() {
        assert_eq!(
            missing(
                "{d, plural, one {{d} den} other {{d} dní}} \
                 {h, plural, one {{h} hodina} few {{h} hodiny} other {{h} hodin}}",
                &czech(),
                "cs"
            )
            .as_deref(),
            Some(
                "the plural on {d} lacks the `few` and `many` branches cs needs; \
                 the plural on {h} lacks the `many` branch cs needs"
            )
        );
    }

    #[test]
    fn a_selectordinal_is_held_to_the_ordinal_categories() {
        assert_eq!(
            missing("{n, selectordinal, other {{n}.}}", &czech(), "cs"),
            None,
            "Czech ordinals have `other` alone"
        );
        assert_eq!(
            missing(
                "{n, selectordinal, one {{n}st} other {{n}th}}",
                &english(),
                "en"
            )
            .as_deref(),
            Some("the selectordinal on {n} lacks the `two` and `few` branches en needs")
        );
    }

    #[test]
    fn a_branch_for_a_category_the_language_lacks_is_named_with_its_exact_value() {
        assert_eq!(
            dead(
                "{n, plural, one {{n} 个} other {{n} 个}}",
                &other_alone(),
                "zh"
            )
            .as_deref(),
            Some(
                "the plural on {n} has the `one` branch zh never picks; \
                 drop it, or write `=1` for that number alone"
            )
        );
        assert_eq!(
            dead(
                "{n, plural, zero {none} one {{n} day} few {{n} days} other {{n} days}}",
                &english(),
                "en"
            )
            .as_deref(),
            Some(
                "the plural on {n} has the `zero` and `few` branches en never picks; \
                 drop them, or write `=0` for that number alone"
            )
        );
    }

    #[test]
    fn a_dead_branch_beside_its_exact_value_is_only_told_to_go() {
        assert_eq!(
            dead(
                "{n, plural, =1 {一个} one {{n} 个} other {{n} 个}}",
                &other_alone(),
                "zh"
            )
            .as_deref(),
            Some("the plural on {n} has the `one` branch zh never picks; drop it"),
            "a second `=1` would not parse"
        );
    }

    #[test]
    fn a_selector_naming_no_category_is_a_dead_branch_named_as_written() {
        assert_eq!(
            dead(
                "{n, plural, one {{n} item} ones {{n} items} other {{n} items}}",
                &english(),
                "en"
            )
            .as_deref(),
            Some("the plural on {n} has the `ones` branch en never picks; drop it")
        );
        assert_eq!(
            dead(
                "{n, plural, one {{n} den} fwe {{n} dny} many {{n} dne} other {{n} dní}}",
                &czech(),
                "cs"
            )
            .as_deref(),
            Some("the plural on {n} has the `fwe` branch cs never picks; drop it")
        );
    }

    #[test]
    fn an_exact_value_or_a_category_the_language_has_is_no_dead_branch() {
        assert_eq!(
            dead(
                "{n, plural, =0 {žádný} one {{n} den} few {{n} dny} many {{n} dne} other {{n} dní}}",
                &czech(),
                "cs"
            ),
            None
        );
        assert_eq!(
            dead(
                "{n, selectordinal, one {{n}st} two {{n}nd} few {{n}rd} other {{n}th}}",
                &english(),
                "en"
            ),
            None,
            "English ordinals have `two` and `few`, though its cardinals do not"
        );
    }
}
