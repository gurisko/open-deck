//! The binary cache as flat release assets.
//!
//! `nix copy --to file://…` writes `<hash>.narinfo` beside a `nar/` folder,
//! but release assets cannot sit in folders. Flattening copies each NAR up
//! and rewrites its narinfo's `URL:` line to the bare file name. The URL is
//! not part of what a narinfo signature covers, so the signature still holds.

use std::path::Path;

use anyhow::{Context as _, bail, ensure};

pub const CACHE_INFO: &str = "nix-cache-info";

/// The narinfo fields the store reads back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Narinfo {
    pub store_path: String,
    pub url: String,
    pub nar_size: usize,
    /// Base names of the store paths this one refers to.
    pub references: Vec<String>,
    pub signatures: Vec<String>,
}

impl Narinfo {
    /// Parse the `Key: value` lines of a narinfo.
    ///
    /// # Errors
    ///
    /// When a field the store needs is missing or malformed.
    pub fn parse(text: &str) -> anyhow::Result<Self> {
        let mut store_path = None;
        let mut url = None;
        let mut nar_size = None;
        let mut references = Vec::new();
        let mut signatures = Vec::new();
        for line in text.lines().filter(|line| !line.is_empty()) {
            let (key, value) = line
                .split_once(':')
                .map(|(key, value)| (key, value.strip_prefix(' ').unwrap_or(value)))
                .with_context(|| format!("narinfo line {line:?} is not 'Key: value'"))?;
            match key {
                "StorePath" => store_path = Some(value.to_owned()),
                "URL" => url = Some(value.to_owned()),
                "NarSize" => {
                    nar_size = Some(
                        value
                            .parse()
                            .with_context(|| format!("NarSize {value:?} is not a size"))?,
                    );
                }
                "References" => {
                    references = value.split_whitespace().map(ToOwned::to_owned).collect();
                }
                "Sig" => signatures.push(value.to_owned()),
                _ => {}
            }
        }
        Ok(Self {
            store_path: store_path.context("narinfo has no StorePath")?,
            url: url.context("narinfo has no URL")?,
            nar_size: nar_size.context("narinfo has no NarSize")?,
            references,
            signatures,
        })
    }
}

/// Copy the cache `nix copy` wrote at `cache_dir` into `out_dir` as flat
/// files, and return the narinfos it held.
///
/// # Errors
///
/// When a narinfo points outside `nar/` or a file cannot be copied.
pub fn flatten(cache_dir: &Path, out_dir: &Path) -> anyhow::Result<Vec<Narinfo>> {
    let mut narinfos = Vec::new();
    for dir_entry in std::fs::read_dir(cache_dir)
        .with_context(|| format!("reading the cache {}", cache_dir.display()))?
    {
        let path = dir_entry?.path();
        let Some(file_name) = path.file_name().and_then(|name| name.to_str()) else {
            bail!("{} is not a UTF-8 name", path.display());
        };
        if file_name == CACHE_INFO {
            std::fs::copy(&path, out_dir.join(CACHE_INFO))
                .with_context(|| format!("copying {}", path.display()))?;
            continue;
        }
        if !file_name.ends_with(".narinfo") {
            continue;
        }
        let text = std::fs::read_to_string(&path)
            .with_context(|| format!("reading {}", path.display()))?;
        let narinfo = Narinfo::parse(&text).with_context(|| format!("in {}", path.display()))?;
        let nar_name = narinfo
            .url
            .strip_prefix("nar/")
            .filter(|name| is_flat_name(name))
            .with_context(|| format!("{} has an unexpected URL {}", path.display(), narinfo.url))?
            .to_owned();
        // Two narinfos share a NAR when their contents are identical.
        let flat_nar = out_dir.join(&nar_name);
        if !flat_nar.exists() {
            std::fs::copy(cache_dir.join(&narinfo.url), &flat_nar)
                .with_context(|| format!("copying {}", narinfo.url))?;
        }
        std::fs::write(out_dir.join(file_name), with_url(&text, &nar_name))
            .with_context(|| format!("writing the flat {file_name}"))?;
        narinfos.push(Narinfo {
            url: nar_name,
            ..narinfo
        });
    }
    ensure!(
        out_dir.join(CACHE_INFO).is_file(),
        "{} holds no {CACHE_INFO}",
        cache_dir.display()
    );
    narinfos.sort_by(|a, b| a.store_path.cmp(&b.store_path));
    Ok(narinfos)
}

/// The narinfos of a flattened cache, sorted by store path.
///
/// # Errors
///
/// When the folder cannot be read or a narinfo does not parse.
pub fn read_flat(dir: &Path) -> anyhow::Result<Vec<Narinfo>> {
    let mut narinfos = Vec::new();
    for dir_entry in
        std::fs::read_dir(dir).with_context(|| format!("reading the cache {}", dir.display()))?
    {
        let path = dir_entry?.path();
        if path
            .extension()
            .is_some_and(|extension| extension == "narinfo")
        {
            let text = std::fs::read_to_string(&path)
                .with_context(|| format!("reading {}", path.display()))?;
            narinfos.push(Narinfo::parse(&text).with_context(|| format!("in {}", path.display()))?);
        }
    }
    narinfos.sort_by(|a, b| a.store_path.cmp(&b.store_path));
    Ok(narinfos)
}

/// Refuse any narinfo without a signature by the key named `key_name`.
///
/// # Errors
///
/// Naming the first store path the key has not signed.
pub fn check_signed(narinfos: &[Narinfo], key_name: &str) -> anyhow::Result<()> {
    let prefix = format!("{key_name}:");
    for narinfo in narinfos {
        ensure!(
            narinfo
                .signatures
                .iter()
                .any(|signature| signature.starts_with(&prefix)),
            "{} carries no signature by {key_name}",
            narinfo.store_path
        );
    }
    Ok(())
}

pub(crate) fn is_flat_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'.')
}

/// `text` with its `URL:` line pointing at `url`, every other line as it was.
fn with_url(text: &str, url: &str) -> String {
    let url_line = format!("URL: {url}");
    let mut rewritten = String::with_capacity(text.len());
    for line in text.lines() {
        rewritten.push_str(if line.starts_with("URL: ") {
            &url_line
        } else {
            line
        });
        rewritten.push('\n');
    }
    rewritten
}

#[cfg(test)]
mod tests;
