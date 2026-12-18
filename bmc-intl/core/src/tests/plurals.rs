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

use bmc_intl_pattern::PluralCategories;
use formatjs_icu_messageformat_parser::types::ValidPluralRule::{Few, Many, One, Other, Two};

use super::fixture_blob;
use crate::{Data, Language};

fn czech() -> Language {
    Language::parse("cs").expect("BUG: `cs` is a tag")
}

#[test]
fn a_packs_plural_categories_are_its_own_languages() {
    let data = Data::with_pack_blob(czech(), fixture_blob("cs").into())
        .expect("BUG: the cs fixture opens");
    assert_eq!(
        data.plural_categories(czech())
            .expect("BUG: the fixture carries plural rules"),
        PluralCategories {
            cardinal: vec![One, Few, Many, Other],
            ordinal: vec![Other],
        }
    );
}

#[test]
fn a_language_without_its_pack_falls_back_to_roots_other_alone() {
    assert_eq!(
        Data::builtin()
            .plural_categories(czech())
            .expect("BUG: the base data carries root's plural rules"),
        PluralCategories {
            cardinal: vec![Other],
            ordinal: vec![Other],
        },
        "so Czech's own categories can only have come from its pack"
    );
}

#[test]
fn englishs_plural_categories_come_from_the_base_data() {
    assert_eq!(
        Data::builtin()
            .plural_categories(Language::EN)
            .expect("BUG: the base data carries English"),
        PluralCategories {
            cardinal: vec![One, Other],
            ordinal: vec![One, Two, Few, Other],
        }
    );
}

#[test]
fn a_regional_pack_takes_its_parents_plural_categories() {
    // A made-up region: CLDR has no `cs_SK`,
    // so only the fallback to `cs` can answer.
    let regional = Language::parse("cs-SK").expect("BUG: `cs-SK` is a tag");
    let data = Data::with_pack_blob(regional, fixture_blob("cs").into())
        .expect("BUG: the cs fixture opens");
    assert_eq!(
        data.plural_categories(regional)
            .expect("BUG: the fixture carries plural rules"),
        PluralCategories {
            cardinal: vec![One, Few, Many, Other],
            ordinal: vec![Other],
        },
        "Czech's, not root's `other` alone"
    );
}
