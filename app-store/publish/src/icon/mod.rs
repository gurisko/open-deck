//! A widget's icon, read out of its built package for publishing.
//!
//! The package comes from an upstream flake, so the path its manifest names
//! is resolved only inside the package and every step of it is checked:
//! no absolute path, no `..`, no symlink anywhere on the way, a regular file
//! at the end. The bytes must also be the image their extension claims,
//! because the release serves them typed by that extension.

use std::io::Read as _;
use std::path::{Component, Path, PathBuf};

/// Larger than any icon a widget needs, small enough to refuse a stray asset.
pub const MAX_ICON_BYTES: u64 = 256 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Icon {
    pub bytes: Vec<u8>,
    /// The extension to publish under, lowercase, `jpeg` spelt `jpg`.
    pub extension: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum IconError {
    #[error("icon {0} is not a plain relative path inside the package")]
    NotRelative(PathBuf),
    #[error("icon {0} is not an svg, png, webp, jpg or jpeg file")]
    Extension(PathBuf),
    #[error("icon path passes through the symlink {0}")]
    Symlink(PathBuf),
    #[error("icon {0} is not a regular file")]
    NotFile(PathBuf),
    #[error("icon {0} resolves outside the package")]
    Escapes(PathBuf),
    #[error("icon {path} is {size} bytes, over the {MAX_ICON_BYTES}-byte cap")]
    TooLarge { path: PathBuf, size: u64 },
    #[error("icon {path} does not hold {extension} data")]
    Content {
        path: PathBuf,
        extension: &'static str,
    },
    #[error("reading icon {path}: {message}")]
    Io { path: PathBuf, message: String },
}

/// Read the icon at `relative` inside the package at `root`.
///
/// # Errors
///
/// When the path could leave the package, crosses a symlink, names
/// something other than a regular file, or the file is too large or not
/// the image its extension says.
pub fn read(root: &Path, relative: &Path) -> Result<Icon, IconError> {
    if relative.as_os_str().is_empty()
        || !relative
            .components()
            .all(|component| matches!(component, Component::Normal(_)))
    {
        return Err(IconError::NotRelative(relative.to_owned()));
    }
    let extension = extension(relative).ok_or_else(|| IconError::Extension(relative.to_owned()))?;

    let io = |path: &Path| {
        let path = path.to_owned();
        move |error: std::io::Error| IconError::Io {
            path,
            message: error.to_string(),
        }
    };
    let mut path = root.to_owned();
    let mut metadata = None;
    for component in relative.components() {
        path.push(component);
        let step = std::fs::symlink_metadata(&path).map_err(io(&path))?;
        if step.file_type().is_symlink() {
            return Err(IconError::Symlink(path));
        }
        metadata = Some(step);
    }
    let metadata = metadata.expect("BUG: a non-empty relative path has a component");
    if !metadata.file_type().is_file() {
        return Err(IconError::NotFile(path));
    }
    if metadata.len() > MAX_ICON_BYTES {
        return Err(IconError::TooLarge {
            path,
            size: metadata.len(),
        });
    }
    let canonical_root = root.canonicalize().map_err(io(root))?;
    if !path
        .canonicalize()
        .map_err(io(&path))?
        .starts_with(&canonical_root)
    {
        return Err(IconError::Escapes(path));
    }

    let mut bytes = Vec::new();
    std::fs::File::open(&path)
        .and_then(|file| file.take(MAX_ICON_BYTES + 1).read_to_end(&mut bytes))
        .map_err(io(&path))?;
    let size = u64::try_from(bytes.len()).expect("BUG: a read capped at 256 KiB fits a u64");
    if size > MAX_ICON_BYTES {
        return Err(IconError::TooLarge { path, size });
    }
    if !content_matches(&bytes, extension) {
        return Err(IconError::Content {
            path: relative.to_owned(),
            extension,
        });
    }
    Ok(Icon { bytes, extension })
}

fn extension(path: &Path) -> Option<&'static str> {
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    match extension.as_str() {
        "svg" => Some("svg"),
        "png" => Some("png"),
        "webp" => Some("webp"),
        "jpg" | "jpeg" => Some("jpg"),
        _ => None,
    }
}

fn content_matches(bytes: &[u8], extension: &str) -> bool {
    match extension {
        "png" => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        "jpg" => bytes.starts_with(b"\xff\xd8\xff"),
        "webp" => bytes.len() >= 12 && bytes.starts_with(b"RIFF") && bytes[8..12] == *b"WEBP",
        "svg" => has_svg_root(bytes),
        _ => false,
    }
}

/// Whether the first element is `<svg`, after an optional byte-order mark,
/// whitespace, XML declaration, comments and doctype.
fn has_svg_root(bytes: &[u8]) -> bool {
    let mut rest = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    loop {
        rest = rest.trim_ascii_start();
        let skipped = if rest.starts_with(b"<?") {
            skip_past(rest, b"?>")
        } else if rest.starts_with(b"<!--") {
            skip_past(rest, b"-->")
        } else if rest.len() >= 9 && rest[..9].eq_ignore_ascii_case(b"<!DOCTYPE") {
            skip_past(rest, b">")
        } else {
            break;
        };
        match skipped {
            Some(after) => rest = after,
            None => return false,
        }
    }
    rest.strip_prefix(b"<svg")
        .and_then(|after| after.first())
        .is_some_and(|next| next.is_ascii_whitespace() || *next == b'>' || *next == b'/')
}

fn skip_past<'a>(bytes: &'a [u8], end: &[u8]) -> Option<&'a [u8]> {
    bytes
        .windows(end.len())
        .position(|window| window == end)
        .map(|at| &bytes[at + end.len()..])
}

#[cfg(test)]
mod tests;
