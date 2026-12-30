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

//! The expansion of `include_translator_files!`.

use std::path::{Path, PathBuf};

use bmc_ui::PackageAssetKind;
use quote::quote;
use syn::LitStr;

use crate::{asset_file, asset_tag, manifest_dir, static_asset_source};

#[cfg(test)]
mod tests;

pub(crate) fn embed(root: &syn::Path, path_lit: &LitStr) -> syn::Result<proc_macro2::TokenStream> {
    let refused = |why: String| syn::Error::new(path_lit.span(), why);
    let rel_dir = path_lit.value();
    let files = translator_paths(Path::new(&manifest_dir()), &rel_dir).map_err(refused)?;

    let mut entries = Vec::new();
    for file in &files {
        let language = file
            .file_stem()
            .and_then(|stem| stem.to_str())
            .ok_or_else(|| refused(format!("`{}` names no language", file.display())))?;
        let json = asset_file::read(file, path_lit.span())?;
        let asset = bmc_ui::TranslatorAsset {
            language,
            file: &json,
        };
        let payload = asset.to_bytes().ok_or_else(|| {
            refused(format!(
                "`{}` is named longer than a translator file's language may be",
                file.display()
            ))
        })?;
        let name = asset_tag(&format!("{rel_dir}/{language}.json"));
        let source = static_asset_source(
            root,
            PackageAssetKind::TranslatorFile,
            &name,
            &payload,
            &quote! { &[#(#payload),*] },
        );
        let abs_path = file.display().to_string();
        entries.push(quote! {
            {
                const _TRACK: &[u8] = include_bytes!(#abs_path);
                #root::Translation {
                    source: #source,
                    language: #language,
                }
            }
        });
    }
    Ok(quote! { &[#(#entries),*] })
}

/// The translator files in `crate_dir`'s `rel_dir`, sorted.
fn translator_paths(crate_dir: &Path, rel_dir: &str) -> Result<Vec<PathBuf>, String> {
    // The crate's own and no ancestor's, unlike an asset's path:
    // a name this common would find another crate's directory.
    // Joining would let a root or a `..` lead out of the crate.
    let inside_the_crate = Path::new(rel_dir)
        .components()
        .all(|component| matches!(component, std::path::Component::Normal(_)));
    if rel_dir.is_empty() || !inside_the_crate {
        return Err(format!(
            "`{rel_dir}` must name a directory inside the crate by plain names, with no root, `.` or `..`"
        ));
    }
    let dir = crate_dir.join(rel_dir);
    let unlisted = |error: std::io::Error| format!("failed to list `{}`: {error}", dir.display());
    let mut files = Vec::new();
    for entry in std::fs::read_dir(&dir).map_err(unlisted)? {
        // An entry that does not read fails the build:
        // passed over, its language would go untranslated with no word of it.
        let path = entry.map_err(unlisted)?.path();
        let is_json = path
            .extension()
            .is_some_and(|extension| extension == "json");
        if !is_json {
            continue;
        }
        // So does a translator file that cannot be examined or is no file to read,
        // judged behind any link, as reading it is.
        let found = std::fs::metadata(&path)
            .map_err(|error| format!("failed to examine `{}`: {error}", path.display()))?;
        if !found.is_file() {
            return Err(format!("`{}` is no regular file", path.display()));
        }
        files.push(path);
    }
    files.sort();
    Ok(files)
}
