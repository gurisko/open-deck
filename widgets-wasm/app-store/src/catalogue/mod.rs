//! What the store's screens list, drawn from the catalogue the host sends:
//! its shelves, its search, the widgets with updates and the ones installed,
//! and what a widget's button offers.

#[cfg(test)]
mod tests;

use std::collections::BTreeMap;

use bmc_wasm_sdk::store::InstallableWidget;

/// The store's own package, which lists itself in the catalogue.
pub const STORE_PACKAGE: &str = "widget-app-store";
/// The packages every Deck ships, which move with the firmware
/// and which the user may not remove: `BUILTIN_PACKAGES` in `bmc-nix`.
pub const BUILT_IN: [&str; 1] = ["widget-clock"];
/// The shelf of a widget that names no category at all.
const FALLBACK_CATEGORY: &str = "misc";

/// What a Discover shelf holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShelfKind {
    Featured,
    /// The widgets of one store category, by its slug.
    Category(String),
}

/// One Discover shelf: its kind and its widgets, as indices into the catalogue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShelfSpec {
    pub kind: ShelfKind,
    pub widgets: Vec<usize>,
}

/// The catalogue as the screens lay it out, worked out once per catalogue:
/// sorting by folded names costs more than drawing a frame.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Arranged {
    pub discover: Vec<ShelfSpec>,
    pub installed: Vec<usize>,
    pub updates: Vec<usize>,
}

impl Arranged {
    #[must_use]
    pub fn of(widgets: &[InstallableWidget]) -> Self {
        Self {
            discover: discover(widgets),
            installed: installed_widgets(widgets),
            updates: updates(widgets),
        }
    }
}

/// What a widget's one button does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Install,
    Update,
    Remove,
    /// A built-in widget, which offers nothing.
    None,
}

#[must_use]
pub fn is_built_in(package: &str) -> bool {
    BUILT_IN.contains(&package)
}

/// The store category a widget shelves under: the store's own,
/// else the manifest's for a widget no store lists.
#[must_use]
pub fn shelf_category(widget: &InstallableWidget) -> &str {
    [&widget.store_category, &widget.category]
        .into_iter()
        .find(|category| !category.is_empty())
        .map_or(FALLBACK_CATEGORY, String::as_str)
}

/// Whether the catalogue lists a widget, rather than the device naming one installed from a package file.
/// The host answers a catalogue it could not fetch with those alone.
fn catalogued(widget: &InstallableWidget) -> bool {
    !widget.installed
        || !widget.category.is_empty()
        || !widget.store_category.is_empty()
        || !widget.description.is_empty()
}

/// Whether a listing came from the catalogue, rather than the device's own list
/// it answers with when the catalogue cannot be fetched.
#[must_use]
pub fn reached(widgets: &[InstallableWidget]) -> bool {
    widgets.iter().any(catalogued)
}

/// The `kept` catalogue with what is installed now, as the host lists it when it cannot reach one:
/// the user-installed widgets alone, each at its installed version. Built-in widgets stay as kept.
#[must_use]
pub fn with_installed_now(
    kept: Vec<InstallableWidget>,
    now: &[InstallableWidget],
) -> Vec<InstallableWidget> {
    let installed_now = |package: &str| now.iter().find(|widget| widget.package == package);
    let mut merged: Vec<InstallableWidget> = kept
        .into_iter()
        .map(|widget| {
            if is_built_in(&widget.package) {
                return widget;
            }
            let installed_version = installed_now(&widget.package)
                .map(|now| now.installed_version.clone())
                .unwrap_or_default();
            let installed = !installed_version.is_empty();
            // The host said which version is newer, for the version installed then;
            // a widget at any other version now has no update the copy can vouch for.
            let update_available = widget.update_available
                && installed
                && installed_version == widget.installed_version;
            InstallableWidget {
                installed,
                update_available,
                installed_version,
                ..widget
            }
        })
        .collect();
    let uploaded: Vec<InstallableWidget> = now
        .iter()
        .filter(|widget| !merged.iter().any(|kept| kept.package == widget.package))
        .cloned()
        .collect();
    merged.extend(uploaded);
    merged
}

/// The largest catalogue kept for when the store cannot be reached, in bytes.
pub const KEPT_LIMIT: usize = 256 * 1024;

#[must_use]
pub fn worth_keeping(json: &str) -> bool {
    json.len() <= KEPT_LIMIT
}

/// The offered widgets' search text, folded once per catalogue.
pub struct SearchIndex(Vec<(usize, String)>);

impl SearchIndex {
    #[must_use]
    pub fn new(widgets: &[InstallableWidget], shelf_title: impl Fn(&str) -> String) -> Self {
        Self(
            offered(widgets)
                .map(|(at, widget)| {
                    let category = shelf_category(widget);
                    let words = [
                        widget.name.as_str(),
                        widget.description.as_str(),
                        category,
                        &shelf_title(category),
                    ]
                    .join(" ");
                    (at, fold(&words))
                })
                .collect(),
        )
    }

    /// The offered widgets whose text holds every word of `query`,
    /// ignoring case and accents, in catalogue order.
    #[must_use]
    pub fn find(&self, query: &str) -> Vec<usize> {
        let query = fold(query);
        let words: Vec<&str> = query.split_whitespace().collect();
        if words.is_empty() {
            return Vec::new();
        }
        self.0
            .iter()
            .filter(|(_, text)| words.iter().all(|word| text.contains(word)))
            .map(|&(at, _)| at)
            .collect()
    }
}

/// The widgets Discover and search offer: what the catalogue lists, but the store itself.
fn offered(widgets: &[InstallableWidget]) -> impl Iterator<Item = (usize, &InstallableWidget)> {
    widgets
        .iter()
        .enumerate()
        .filter(|(_, widget)| catalogued(widget) && widget.package != STORE_PACKAGE)
}

/// Sorts `picked` by name as a reader would, ignoring case and accents.
fn by_name(widgets: &[InstallableWidget], picked: &mut [usize]) {
    picked.sort_by_cached_key(|&at| fold(&widgets[at].name));
}

/// The Featured shelf in rank order, when anything is featured,
/// then a shelf per category in slug order, each by name.
#[must_use]
pub fn discover(widgets: &[InstallableWidget]) -> Vec<ShelfSpec> {
    let mut featured: Vec<(u32, usize)> = offered(widgets)
        .filter_map(|(at, widget)| Some((widget.featured?, at)))
        .collect();
    featured.sort_by_cached_key(|&(rank, at)| (rank, fold(&widgets[at].name)));
    let mut categories: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (at, widget) in offered(widgets) {
        categories
            .entry(shelf_category(widget))
            .or_default()
            .push(at);
    }
    let mut shelves = Vec::new();
    if !featured.is_empty() {
        shelves.push(ShelfSpec {
            kind: ShelfKind::Featured,
            widgets: featured.into_iter().map(|(_, at)| at).collect(),
        });
    }
    for (slug, mut picked) in categories {
        by_name(widgets, &mut picked);
        shelves.push(ShelfSpec {
            kind: ShelfKind::Category(slug.to_owned()),
            widgets: picked,
        });
    }
    shelves
}

/// The installed widgets with a newer version on offer, by name;
/// built-in ones update with the firmware instead.
#[must_use]
pub fn updates(widgets: &[InstallableWidget]) -> Vec<usize> {
    let mut picked: Vec<usize> = widgets
        .iter()
        .enumerate()
        .filter(|(_, widget)| widget.update_available && !is_built_in(&widget.package))
        .map(|(at, _)| at)
        .collect();
    by_name(widgets, &mut picked);
    picked
}

/// Every installed widget by name, those installed from a package file included.
#[must_use]
pub fn installed_widgets(widgets: &[InstallableWidget]) -> Vec<usize> {
    let mut picked: Vec<usize> = widgets
        .iter()
        .enumerate()
        .filter(|(_, widget)| widget.installed)
        .map(|(at, _)| at)
        .collect();
    by_name(widgets, &mut picked);
    picked
}

#[must_use]
pub fn action(widget: &InstallableWidget) -> Action {
    if is_built_in(&widget.package) {
        Action::None
    } else if widget.update_available {
        Action::Update
    } else if widget.package == STORE_PACKAGE {
        // Removing the store from inside it would close the screen the user is on.
        Action::None
    } else if widget.installed {
        Action::Remove
    } else {
        Action::Install
    }
}

/// The offered widgets whose name, description or category holds every word of `query`;
/// see [`SearchIndex::find`]. `shelf_title` gives a category's title as the user reads it,
/// which matches beside its slug.
#[must_use]
pub fn search(
    widgets: &[InstallableWidget],
    query: &str,
    shelf_title: impl Fn(&str) -> String,
) -> Vec<usize> {
    SearchIndex::new(widgets, shelf_title).find(query)
}

/// Accented Latin letters and the letter each folds to.
const FOLDS: [(&str, char); 15] = [
    ("áàâäãåāăą", 'a'),
    ("çćčĉċ", 'c'),
    ("ďđ", 'd'),
    ("éèêëēĕėęě", 'e'),
    ("ğĝġģ", 'g'),
    ("íìîïīĭįı", 'i'),
    ("ľĺļŀł", 'l'),
    ("ñńňņ", 'n'),
    ("óòôöõōŏőø", 'o'),
    ("ŕřŗ", 'r'),
    ("śšşŝș", 's'),
    ("ťţț", 't'),
    ("úùûüūŭůűų", 'u'),
    ("ýÿ", 'y'),
    ("žźż", 'z'),
];

/// `text` in lower case with its Latin accents stripped, so a search ignores both.
#[must_use]
pub fn fold(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(|letter| {
            FOLDS
                .iter()
                .find(|(accented, _)| accented.contains(letter))
                .map_or(letter, |&(_, base)| base)
        })
        .collect()
}

/// Where a widget's source lives, as the widget page names it: its host and path.
#[must_use]
pub fn source_label(source: &str) -> &str {
    source
        .strip_prefix("https://")
        .or_else(|| source.strip_prefix("http://"))
        .unwrap_or(source)
}
