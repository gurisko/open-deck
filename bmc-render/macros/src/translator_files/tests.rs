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

use super::translator_paths;

/// A crate whose `lang/` holds `files`, each an empty JSON object.
fn crate_with_lang(files: &[&str]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("BUG: a temporary directory");
    let lang = dir.path().join("lang");
    std::fs::create_dir(&lang).expect("BUG: a writable temporary directory");
    for file in files {
        std::fs::write(lang.join(file), "{}").expect("BUG: a writable temporary directory");
    }
    dir
}

#[test]
fn a_directory_outside_the_crate_or_not_named_plainly_is_refused() {
    let dir = crate_with_lang(&["zh.json"]);
    for rel_dir in ["", "..", "../lang", "/lang", "./lang", "lang/.."] {
        let refused = translator_paths(dir.path(), rel_dir).expect_err(rel_dir);
        assert!(refused.contains("by plain names"), "{rel_dir:?}: {refused}");
    }
}

#[test]
fn the_json_files_are_found_in_name_order_and_the_rest_passed_over() {
    let dir = crate_with_lang(&["de.json", "zh.json", "README.md", "cs.json", "pt.json"]);
    let found = translator_paths(dir.path(), "lang").expect("BUG: a readable directory");
    let lang = dir.path().join("lang");
    let expected = ["cs.json", "de.json", "pt.json", "zh.json"].map(|file| lang.join(file));
    assert_eq!(found, expected);
}

#[test]
fn a_directory_named_as_a_translator_file_is_refused() {
    let dir = crate_with_lang(&["cs.json"]);
    std::fs::create_dir(dir.path().join("lang/zh.json"))
        .expect("BUG: a writable temporary directory");
    let refused = translator_paths(dir.path(), "lang").expect_err("BUG: zh.json is a directory");
    assert!(
        refused.ends_with("zh.json` is no regular file"),
        "{refused}"
    );
}

#[test]
fn a_missing_directory_is_named() {
    let dir = tempfile::tempdir().expect("BUG: a temporary directory");
    let refused = translator_paths(dir.path(), "lang").expect_err("BUG: no lang/");
    assert!(refused.starts_with("failed to list"), "{refused}");
}
