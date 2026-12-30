//! The names a widget package may have, so a signed index and an upload are held to the same grammar.

/// Package-name prefix shared with `nix/packages.nix`.
pub const PACKAGE_NAME_PREFIX: &str = "widget-";

/// Nix refuses store names over 211 bytes. Two names at this cap keep
/// `bmc-widget-<maintainer>_<widget>` well below it,
/// so a long name is a rejection the uploader sees, not an import failure.
pub const MAX_WIDGET_NAME_LEN: usize = 64;

/// A widget's or a maintainer's folder name.
#[must_use]
pub fn is_widget_name(name: &str) -> bool {
    let mut chars = name.chars();
    name.len() <= MAX_WIDGET_NAME_LEN
        && chars
            .next()
            .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// `widget-<name>` or `widget-<maintainer>_<name>`, each part a [`is_widget_name`].
#[must_use]
pub fn is_widget_package_name(name: &str) -> bool {
    let Some(folders) = name.strip_prefix(PACKAGE_NAME_PREFIX) else {
        return false;
    };
    match folders.split_once('_') {
        Some((maintainer, name)) => is_widget_name(maintainer) && is_widget_name(name),
        None => is_widget_name(folders),
    }
}
