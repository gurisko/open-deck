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

//! `intl extract`: the messages of each surface,
//! synced into its translator files by id.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use bmc_shared_utils::language::Language;

use crate::surface::{self, Reported, Surface, SurfaceName};
use crate::{console, formatjs, translator};

/// Extract each surface, warning of the files left alone,
/// and remove the pseudo-locale files no widget files.
///
/// # Errors
/// A missing tool, or an extraction or translator file that fails.
pub fn run(surfaces: &[SurfaceName], repo: &Path) -> Result<ExitCode, String> {
    formatjs::require_pinned(repo)?;
    let id_pattern = formatjs::id_pattern(repo)?;
    let selected = surface::select(surfaces, repo)?;
    for surface in &selected {
        let left_alone = extract_surface(surface, &id_pattern)?;
        surface.warn_not_read_in_full(repo, &left_alone);
    }
    for stray in surface::stray_widget_pseudo_files(surfaces, repo, &selected)? {
        std::fs::remove_file(&stray).map_err(|error| console::at(&stray, error))?;
        console::ok(&format!(
            "{}: removed, no widget files its pseudo-locale here",
            console::path(surface::relative(repo, &stray))
        ));
    }
    Ok(ExitCode::SUCCESS)
}

/// Extract `surface`, sync each of its translator files through
/// [`translator::merge`], and write the pseudo-locale's whole.
/// A file with entries a device does not read is left alone, and returned.
///
/// A surface with no messages gets a warning and no pseudo-locale
/// file, and loses one left from its last message.
///
/// # Errors
/// The extraction's failure, or a translator
/// file that cannot be read, written or removed.
pub fn extract_surface(surface: &Surface, id_pattern: &str) -> Result<Vec<Reported>, String> {
    let extracted = surface.messages(&formatjs::extract(surface, id_pattern)?);
    let judged = surface.translators.judged()?;
    let (syncing, kept): (Vec<_>, Vec<_>) = judged.partly.iter().partition(|file| file.syncs());
    let left_alone: Vec<Reported> = kept
        .into_iter()
        .map(surface::Partly::reported)
        .chain(judged.refused.iter().cloned())
        .collect();
    let synced: Vec<&PathBuf> = judged
        .files
        .iter()
        .chain(syncing.into_iter().map(|file| &file.file))
        .collect();
    for translator_file in &synced {
        let merged = translator::merge(&extracted, &translator::read_entries(translator_file)?);
        translator::write_json(translator_file, &merged)?;
    }
    if extracted.is_empty() {
        match std::fs::remove_file(&surface.pseudo_file) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(console::at(&surface.pseudo_file, error)),
        }
        console::warn(&surface.no_messages());
        return Ok(left_alone);
    }
    translator::write_json(
        &surface.pseudo_file,
        &translator::pseudo_entries(&extracted),
    )?;
    let languages: Vec<String> = synced
        .iter()
        .map(|file| surface.translators.language_of(file))
        .chain([Language::EN_XA.tag()])
        .map(|language| console::lit(&language))
        .collect();
    let synced = format!("translator files synced: {}", languages.join(", "));
    console::ok(&format!(
        "{}: {} messages extracted, {synced}",
        console::name(&surface.name),
        console::lit(&extracted.len().to_string())
    ));
    Ok(left_alone)
}
