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

//! The expansion of `widget_uid!`.

use std::path::{Path, PathBuf};

use quote::quote;

/// Only the uid: the manifest's other fields go unchecked here.
#[derive(serde::Deserialize)]
struct Manifest {
    uid: uuid::Uuid,
}

pub(crate) fn expand() -> proc_macro2::TokenStream {
    let crate_dir =
        std::env::var("CARGO_MANIFEST_DIR").expect("BUG: cargo sets it for every macro expansion");
    match manifest_uid(Path::new(&crate_dir)) {
        Ok(Some((uid, manifest))) => {
            let manifest = manifest.display().to_string();
            quote! {{
                const _TRACK: &[u8] = include_bytes!(#manifest);
                ::core::option::Option::Some(#uid)
            }}
        }
        Ok(None) => quote! { ::core::option::Option::None },
        Err(why) => syn::Error::new(proc_macro2::Span::call_site(), why).to_compile_error(),
    }
}

/// The canonical uid of `crate_dir`'s `manifest.json`,
/// with the manifest's path; `None` when there is no manifest.
fn manifest_uid(crate_dir: &Path) -> Result<Option<(String, PathBuf)>, String> {
    let manifest = crate_dir.join("manifest.json");
    let text = match std::fs::read_to_string(&manifest) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("failed to read `{}`: {error}", manifest.display())),
    };
    let Manifest { uid } = serde_json::from_str(&text).map_err(|error| {
        format!(
            "failed to read a UUID `uid` from `{}`: {error}",
            manifest.display()
        )
    })?;
    Ok(Some((uid.to_string(), manifest)))
}

#[cfg(test)]
mod tests {
    use super::manifest_uid;

    fn crate_with_manifest(manifest: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("BUG: a temporary directory");
        std::fs::write(dir.path().join("manifest.json"), manifest)
            .expect("BUG: a writable temporary directory");
        dir
    }

    #[test]
    fn a_uid_is_given_in_the_canonical_form_a_pack_files_it_under() {
        let dir = crate_with_manifest(
            r#"{"uid": "550E8400-E29B-41D4-A716-446655440208", "name": "Probe"}"#,
        );
        let (uid, _) = manifest_uid(dir.path())
            .expect("BUG: a readable manifest")
            .expect("BUG: a manifest is there");
        assert_eq!(uid, "550e8400-e29b-41d4-a716-446655440208");
    }

    #[test]
    fn a_crate_with_no_manifest_has_no_uid() {
        let dir = tempfile::tempdir().expect("BUG: a temporary directory");
        assert_eq!(manifest_uid(dir.path()), Ok(None));
    }

    #[test]
    fn a_manifest_without_a_uuid_fails_naming_itself() {
        for manifest in [
            "{}",
            r#"{"uid": "not-a-uuid"}"#,
            r#"{"uid": 7}"#,
            "not json",
        ] {
            let dir = crate_with_manifest(manifest);
            let refused = manifest_uid(dir.path()).expect_err("BUG: no uid to give");
            assert!(refused.contains("manifest.json"), "{manifest}: {refused}");
        }
    }
}
