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

//! The languages a run off the device words in:
//! the profile's packs and the pseudo-locale's,
//! the repo's own and none the machine happens to have.

use std::path::{Path, PathBuf};

use anyhow::{Result, ensure};
use bmc_intl::{Translations, packs};

/// The repo's `assets/intl`, or where the build baked a copy of its packs:
/// a tool built in the Nix sandbox runs where the tree is not.
#[must_use]
pub fn intl_dir() -> PathBuf {
    option_env!("BMC_INTL_DIR").map_or_else(
        || {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("..")
                .join(packs::INTL_DIR)
        },
        PathBuf::from,
    )
}

/// The profile's packs and the pseudo-locale's
/// under `intl_dir`, laid out as the repo's `assets/intl`.
#[must_use]
pub fn pack_roots(intl_dir: &Path) -> [PathBuf; 2] {
    [
        intl_dir.join(packs::PROFILE_DIR),
        intl_dir.join(packs::PSEUDO_DIR),
    ]
}

/// Install the packs of both [`pack_roots`] under `intl_dir`.
///
/// # Errors
/// A root that is not there, one that holds no pack,
/// or a pack that does not load cleanly: each would
/// leave messages in English with no word of it.
pub fn install(intl_dir: &Path) -> Result<()> {
    Translations::install(load(intl_dir)?);
    Ok(())
}

/// The packs under `intl_dir`, each of its two roots holding at least one.
fn load(intl_dir: &Path) -> Result<Translations> {
    let roots = pack_roots(intl_dir);
    for root in &roots {
        ensure!(root.is_dir(), "no directory at {}", root.display());
        let (_, report) = Translations::read(std::slice::from_ref(root));
        // A pack there but refused, a stale blob
        // for one, says why in the report.
        let why = if report.is_clean() {
            String::new()
        } else {
            format!(":\n{report}")
        };
        ensure!(
            !report.languages.is_empty(),
            "no language pack in {}{why}",
            root.display()
        );
    }
    let (translations, report) = Translations::load(&roots);
    ensure!(
        report.is_clean(),
        "the packs under {} do not load cleanly:\n{report}",
        intl_dir.display()
    );
    Ok(translations)
}

#[cfg(test)]
mod tests {
    use bmc_intl::packs::{INTL_DIR, PROFILE_DIR, PSEUDO_DIR};

    use super::load;

    fn repo_intl() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join(INTL_DIR)
    }

    #[test]
    fn the_repos_packs_load() {
        load(&repo_intl()).expect("BUG: the repo's packs load cleanly");
    }

    /// A directory holding the repo's `present` root, linked, and an empty `empty` one.
    fn one_root_empty(present: &str, empty: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("BUG: a temporary directory");
        std::os::unix::fs::symlink(repo_intl().join(present), dir.path().join(present))
            .expect("BUG: a writable temporary directory");
        std::fs::create_dir(dir.path().join(empty)).expect("BUG: a writable temporary directory");
        dir
    }

    #[test]
    fn a_missing_root_is_named() {
        let dir = tempfile::tempdir().expect("BUG: a temporary directory");
        std::os::unix::fs::symlink(repo_intl().join(PROFILE_DIR), dir.path().join(PROFILE_DIR))
            .expect("BUG: a writable temporary directory");
        let refused = load(dir.path()).expect_err("BUG: no pseudo root");
        assert!(
            refused.to_string()
                == format!("no directory at {}", dir.path().join(PSEUDO_DIR).display()),
            "{refused}"
        );
    }

    #[test]
    fn a_pack_beside_one_that_loads_still_fails_the_run() {
        let dir = one_root_empty(PROFILE_DIR, PSEUDO_DIR);
        let pseudo = dir.path().join(PSEUDO_DIR);
        std::os::unix::fs::symlink(
            repo_intl().join(PSEUDO_DIR).join("en-XA"),
            pseudo.join("en-XA"),
        )
        .expect("BUG: a writable temporary directory");
        std::fs::create_dir(pseudo.join("not-a-tag!"))
            .expect("BUG: a writable temporary directory");
        let refused = load(dir.path())
            .expect_err("BUG: a skipped pack")
            .to_string();
        assert!(
            refused.starts_with("the packs under") && refused.contains("not-a-tag!"),
            "{refused}"
        );
    }

    #[test]
    fn a_root_holding_no_pack_is_named_whichever_it_is() {
        for (present, empty) in [(PROFILE_DIR, PSEUDO_DIR), (PSEUDO_DIR, PROFILE_DIR)] {
            let dir = one_root_empty(present, empty);
            let refused = load(dir.path()).expect_err("BUG: one root holds nothing");
            assert!(
                refused.to_string()
                    == format!("no language pack in {}", dir.path().join(empty).display()),
                "{refused}"
            );
        }
    }
}
