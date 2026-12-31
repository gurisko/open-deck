//! Browse the device's signed widget catalogue and install its widgets,
//! install a widget package file the widget fetched, uninstall an installed widget,
//! or update installed widgets.
//!
//! The device asks its user before each install, uninstall or update, and one prompt shows at a time.
//!
//! A widget asks only in answer to its user: each tap on one of its elements allows one request,
//! made in the frame that reads the tap's click, or from the callback of a fetch started there.
//! A request with no tap left to answer returns `None`.
//!
//! A request ends in one of these refusals:
//!
//! - [`WidgetInstallStatus::Busy`]: another prompt, upgrade or install is running.
//!   Ask again later; nothing is held against the widget.
//! - [`WidgetInstallStatus::Declined`]: the user refused, or did not answer within 10 seconds.
//!   One refusal blocks nothing, so the next request prompts at once.
//! - [`WidgetInstallStatus::Blocked`]: the user blocked this app from asking.
//!   The block covers every instance of the app, lasts an hour, and ends when the device restarts.
//!   A second request within a minute of a refusal offers the user that block,
//!   so ask again only after the user acts, never in a loop.
//!
//! A package file install may also end in:
//!
//! - [`WidgetInstallStatus::Unavailable`]: the device does not install that archive,
//!   or holds this app's package files back after one failed before its prompt.
//!   The hold lasts a minute, doubles with each such failure up to an hour,
//!   and ends when the user allows an install.
//!
//! An uninstall may also end in:
//!
//! - [`WidgetInstallStatus::Unavailable`]: the package is not an installed widget a user may remove.
//!   A system package, a package that is not installed and an unknown name all read the same, and show no prompt.
//! - [`WidgetInstallStatus::Failed`]: the user allowed it, but a scene or the package could not be changed.
//!   A failed scene change leaves everything as it was. The widget is off its scenes before the package goes,
//!   so a failed package removal leaves it off them, with the package still installed.
//! - [`WidgetInstallStatus::Busy`] may also come after the user allowed it,
//!   when an upgrade, an install or a scene edit holds the device meanwhile.
//!   It leaves everything as it was, so asking again is safe.
//!
//! An update may also end in:
//!
//! - [`WidgetInstallStatus::Unavailable`]: nothing it names has an update, and no prompt shows.
//! - [`WidgetInstallStatus::NeedsFirmware`]: an update it names needs a newer core first, and no prompt shows.
//! - [`WidgetInstallStatus::Failed`]: the user allowed it, but it could not be installed;
//!   the widgets stay at the versions they had.
//! - [`WidgetInstallStatus::Busy`] may also come after the user allowed it,
//!   when another upgrade or install took the device meanwhile. Asking again is safe.
//!
//! Every request answers later, as system snapshot fields.
//! Read [`installable`] and [`latest_install`] in `on_system_update`,
//! or diff [`crate::system::current`] against [`crate::system::previous`] there.

pub use bmc_wasm_protocol::system::{WidgetInstallStatus, WidgetInstallView};

use crate::json::JsonDoc;

/// One widget the catalogue offers.
///
/// The fields after `installed` come from the App Store's listing,
/// and read empty for a widget no store lists or from a device that predates them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InstallableWidget {
    /// The name [`install`] takes.
    pub package: String,
    pub name: String,
    pub description: String,
    pub category: String,
    /// The version the catalogue offers.
    pub version: String,
    pub installed: bool,
    pub screenshots: Vec<Screenshot>,
    /// Where the widget's source lives, at the revision the store built.
    pub source: String,
    /// What [`Self::version`] changed.
    pub changes: String,
    /// Rank on the Featured shelf, lower first; `None` when not featured.
    pub featured: Option<u32>,
    /// The version installed, empty when not installed.
    pub installed_version: String,
    pub size_bytes: Option<u64>,
    /// The store shelf; empty when no store lists the widget,
    /// which then shelves under [`Self::category`].
    pub store_category: String,
    /// The catalogue offers a newer version than the installed one, which [`update`] takes.
    pub update_available: bool,
}

/// One screenshot of a store widget: URLs of a 1280×480 image and its 320×120 card.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Screenshot {
    pub full: String,
    pub card: String,
}

/// Ask for the catalogue; the answer arrives as [`installable`].
/// `false` when the host has no store.
#[cfg(target_arch = "wasm32")]
#[must_use]
pub fn request_list() -> bool {
    unsafe { wasm::host_store_list() != 0 }
}

/// Install `package` from the catalogue, in answer to a tap.
/// Returns the id [`latest_install`] reports under,
/// `None` when the host has no store or no tap to answer.
#[cfg(target_arch = "wasm32")]
#[must_use]
pub fn install(package: &str) -> Option<u32> {
    let len = u32::try_from(package.len()).ok()?;
    let request_id = unsafe { wasm::host_store_install(package.as_ptr(), len) };
    (request_id != 0).then_some(request_id)
}

/// Install the widget package archive a fetch kept on the host
/// with [`crate::net::FetchRequest::host_body`], from within that fetch's callback.
/// The fetch must have started in answer to a tap, which the install then spends.
/// The device shows the user the package's own name and says it is not from the catalogue;
/// a package that is installed already is refused.
/// Returns the id [`latest_install`] reports under,
/// `None` when the host has no store, no tap to answer, or refuses the body.
#[cfg(target_arch = "wasm32")]
#[must_use]
pub fn install_fetched(body: &crate::net::FetchBodyRef<'_>) -> Option<u32> {
    let request_id = unsafe { wasm::host_store_install_fetched(body.request_id_wire()) };
    (request_id != 0).then_some(request_id)
}

/// Uninstall the installed widget `package`, as [`installable`] names it
/// (`installed` is `true`, which includes a widget installed from a package file):
/// the widget comes off every scene, then its package goes.
/// A fullscreen scene of it is removed, and a combined scene loses its instances and is removed once empty.
/// The widget's settings and credentials stay, so a later install finds them; there is no undo.
/// A widget may name its own package; it is then stopped before the last status.
/// Returns the id [`latest_install`] reports under,
/// `None` when the host has no store or no tap to answer.
#[cfg(target_arch = "wasm32")]
#[must_use]
pub fn uninstall(package: &str) -> Option<u32> {
    let len = u32::try_from(package.len()).ok()?;
    let request_id = unsafe { wasm::host_store_uninstall(package.as_ptr(), len) };
    (request_id != 0).then_some(request_id)
}

/// Update the installed widgets `packages` names, as [`installable`] names them,
/// to the versions the catalogue offers, in answer to a tap;
/// an empty list updates every widget the user installed.
/// The user is asked once for the whole list, and widgets the device ships are left as they are.
/// When nothing named has an update, the request ends [`WidgetInstallStatus::Unavailable`]
/// without a prompt, or [`WidgetInstallStatus::NeedsFirmware`] when an update waits for a newer core.
/// Returns the id [`latest_install`] reports under,
/// `None` when the host has no store or no tap to answer,
/// or a name is empty or holds a line break.
#[cfg(target_arch = "wasm32")]
#[must_use]
pub fn update(packages: &[&str]) -> Option<u32> {
    let list = update_list(packages)?;
    let len = u32::try_from(list.len()).ok()?;
    let request_id = unsafe { wasm::host_store_update(list.as_ptr(), len) };
    (request_id != 0).then_some(request_id)
}

/// Whether the widget shows full screen above the scenes, opened from the settings tray,
/// so it may [`close`] itself; `false` in a scene's tile.
#[must_use]
pub fn raised() -> bool {
    crate::system::current().raised().unwrap_or(false)
}

/// Take the widget off the screen in answer to a tap, showing the scene it covered again.
/// Only a [`raised`] widget is taken off; the device ignores any other.
/// `false` when the host has no store or no tap to answer.
#[cfg(target_arch = "wasm32")]
#[must_use]
pub fn close() -> bool {
    unsafe { wasm::host_store_close() != 0 }
}

/// `packages` one per line, as the host reads them;
/// `None` for a name a line cannot hold, which an empty one would read as "all".
#[cfg(any(target_arch = "wasm32", test))]
fn update_list(packages: &[&str]) -> Option<String> {
    if packages
        .iter()
        .any(|package| package.is_empty() || package.contains('\n'))
    {
        return None;
    }
    Some(packages.join("\n"))
}

/// The catalogue from the latest answer, `None` until one arrives.
#[must_use]
pub fn installable() -> Option<Vec<InstallableWidget>> {
    Some(parse(crate::system::current().installable_widgets()?))
}

/// The catalogue in `json`, as [`installable`] reads it from the system snapshot's
/// `installable_widgets`: for a copy the widget kept, such as the last catalogue it reached.
#[must_use]
pub fn parse_installable(json: &str) -> Vec<InstallableWidget> {
    parse(json)
}

/// The latest status of the latest install, uninstall or update.
#[must_use]
pub fn latest_install() -> Option<WidgetInstallView> {
    crate::system::current().widget_install()
}

/// The most widgets not installed a catalogue is read to; the rest are dropped.
pub const MAX_ENTRIES: usize = 512;
/// The most screenshots an entry is read to.
pub const MAX_SCREENSHOTS: usize = 8;
/// The longest package name, version, category or widget name read, in bytes.
pub const MAX_NAME: usize = 128;
/// The longest description, change note or source address read, in bytes.
pub const MAX_TEXT: usize = 2048;
/// The longest screenshot address read, in bytes.
pub const MAX_URL: usize = 2048;

/// The catalogue in `json`, each string and list capped, since the listing is the store's,
/// not the widget's: a string past its cap reads empty, or drops its entry or screenshot
/// where the field is required, and offers and screenshots past theirs are dropped.
fn parse(json: &str) -> Vec<InstallableWidget> {
    let doc = JsonDoc::parse(json.as_bytes());
    let count = doc.len("").unwrap_or(0);
    let mut widgets = Vec::new();
    let mut offered = 0;
    for index in 0..count {
        let path = |name: &str| {
            let mut path = String::new();
            ufmt::uwrite!(&mut path, "/{}/{}", index, name)
                .expect("BUG: String uWrite cannot fail");
            path
        };
        let installed = doc.bool(&path("installed")).unwrap_or(false);
        // The installed widgets are the device's own, so only the store's offers are capped.
        if !installed {
            if offered == MAX_ENTRIES {
                continue;
            }
            offered += 1;
        }
        let name = |field: &str| doc.str_max(&path(field), MAX_NAME);
        let text = |field: &str| doc.str_max(&path(field), MAX_TEXT).unwrap_or_default();
        let number = |field: &str| doc.i64(&path(field));
        let Some(package) = name("package") else {
            continue;
        };
        widgets.push(InstallableWidget {
            package,
            name: name("name").unwrap_or_default(),
            description: text("description"),
            category: name("category").unwrap_or_default(),
            version: name("version").unwrap_or_default(),
            installed,
            screenshots: screenshots(&doc, &path("screenshots")),
            source: text("source"),
            changes: text("changes"),
            featured: number("featured").and_then(|rank| u32::try_from(rank).ok()),
            installed_version: name("installed_version").unwrap_or_default(),
            size_bytes: number("size_bytes").and_then(|bytes| u64::try_from(bytes).ok()),
            store_category: name("store_category").unwrap_or_default(),
            update_available: doc.bool(&path("update_available")).unwrap_or(false),
        });
    }
    widgets
}

/// The screenshots at `path`, skipping any without both sizes.
fn screenshots(doc: &JsonDoc, path: &str) -> Vec<Screenshot> {
    let count = doc.len(path).unwrap_or(0).min(MAX_SCREENSHOTS);
    (0..count)
        .filter_map(|index| {
            let size = |name: &str| {
                let mut at = String::new();
                ufmt::uwrite!(&mut at, "{}/{}/{}", path, index, name)
                    .expect("BUG: String uWrite cannot fail");
                doc.str_max(&at, MAX_URL)
            };
            Some(Screenshot {
                full: size("full")?,
                card: size("card")?,
            })
        })
        .collect()
}

#[cfg(target_arch = "wasm32")]
mod wasm {
    #[link(wasm_import_module = "env")]
    unsafe extern "C" {
        pub(super) fn host_store_list() -> u32;
        pub(super) fn host_store_install(package_ptr: *const u8, package_len: u32) -> u32;
        pub(super) fn host_store_install_fetched(fetch_request_id: u32) -> u32;
        pub(super) fn host_store_uninstall(package_ptr: *const u8, package_len: u32) -> u32;
        pub(super) fn host_store_update(list_ptr: *const u8, list_len: u32) -> u32;
        pub(super) fn host_store_close() -> u32;
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    #[test]
    fn a_listed_widget_reads_back_with_its_fields() {
        let widgets = parse(
            r#"[{"package":"weather","name":"Weather","description":"Forecast",
                "category":"weather","version":"1.2.0","installed":true}]"#,
        );
        assert_eq!(
            widgets,
            vec![InstallableWidget {
                package: "weather".to_owned(),
                name: "Weather".to_owned(),
                description: "Forecast".to_owned(),
                category: "weather".to_owned(),
                version: "1.2.0".to_owned(),
                installed: true,
                ..InstallableWidget::default()
            }]
        );
    }

    #[test]
    fn a_store_listing_reads_back_with_its_fields() {
        let widgets = parse(
            r#"[{"package":"widget-formula-1","name":"Formula 1","description":"Races",
                "category":"info","version":"1.1.0","installed":true,
                "screenshots":[{"full":"https://example.test/f.png","card":"https://example.test/c.png"},
                               {"full":"https://example.test/no-card.png"}],
                "source":"https://example.test/src","changes":"2027 calendar","featured":2,
                "installed_version":"1.0.0","size_bytes":1450000,"store_category":"sport",
                "update_available":true}]"#,
        );
        assert_eq!(
            widgets,
            vec![InstallableWidget {
                package: "widget-formula-1".to_owned(),
                name: "Formula 1".to_owned(),
                description: "Races".to_owned(),
                category: "info".to_owned(),
                version: "1.1.0".to_owned(),
                installed: true,
                screenshots: vec![Screenshot {
                    full: "https://example.test/f.png".to_owned(),
                    card: "https://example.test/c.png".to_owned(),
                }],
                source: "https://example.test/src".to_owned(),
                changes: "2027 calendar".to_owned(),
                featured: Some(2),
                installed_version: "1.0.0".to_owned(),
                size_bytes: Some(1_450_000),
                store_category: "sport".to_owned(),
                update_available: true,
            }]
        );
    }

    #[test]
    fn an_absent_rank_and_size_read_as_none() {
        let widgets = parse(r#"[{"package":"weather","featured":null,"size_bytes":-1}]"#);
        assert_eq!((widgets[0].featured, widgets[0].size_bytes), (None, None));
    }

    #[test]
    fn an_update_list_puts_one_package_per_line() {
        assert_eq!(
            update_list(&["widget-weather", "widget-f1"]).as_deref(),
            Some("widget-weather\nwidget-f1")
        );
    }

    #[test]
    fn an_update_of_nothing_named_asks_for_every_widget() {
        assert_eq!(update_list(&[]).as_deref(), Some(""));
    }

    #[test]
    fn an_update_naming_an_empty_package_is_refused() {
        assert_eq!(
            update_list(&[""]),
            None,
            "an empty list on the wire means every widget"
        );
    }

    #[test]
    fn an_update_naming_a_line_break_is_refused() {
        assert_eq!(update_list(&["widget-weather\nwidget-f1"]), None);
    }

    fn entries(count: usize) -> String {
        let one = r#"{"package":"widget-a"}"#;
        let mut json = String::from("[");
        json.push_str(&vec![one; count].join(","));
        json.push(']');
        json
    }

    #[test]
    fn entries_past_the_cap_are_dropped() {
        assert_eq!(parse(&entries(MAX_ENTRIES + 5)).len(), MAX_ENTRIES);
    }

    #[test]
    fn an_installed_widget_past_the_cap_is_kept() {
        let mut json = entries(MAX_ENTRIES + 5);
        json.pop();
        json.push_str(r#",{"package":"widget-mine","installed":true}]"#);
        assert!(
            parse(&json)
                .iter()
                .any(|widget| widget.package == "widget-mine")
        );
    }

    #[test]
    fn screenshots_past_the_cap_are_dropped() {
        let shot = r#"{"full":"https://example.test/f.png","card":"https://example.test/c.png"}"#;
        let shots = [shot; MAX_SCREENSHOTS + 3].join(",");
        let json = [r#"[{"package":"widget-a","screenshots":["#, &shots, "]}]"].concat();
        assert_eq!(parse(&json)[0].screenshots.len(), MAX_SCREENSHOTS);
    }

    #[test]
    fn an_overlong_description_reads_empty() {
        let long = "x".repeat(MAX_TEXT + 1);
        let json = [r#"[{"package":"widget-a","description":""#, &long, r#""}]"#].concat();
        assert_eq!(parse(&json)[0].description, "");
    }

    #[test]
    fn an_entry_with_an_overlong_package_is_skipped() {
        let long = "x".repeat(MAX_NAME + 1);
        let json = [r#"[{"package":""#, &long, r#""}]"#].concat();
        assert_eq!(parse(&json), Vec::new());
    }

    #[test]
    fn a_screenshot_with_an_overlong_url_is_skipped() {
        let long = "x".repeat(MAX_URL + 1);
        let json = [
            r#"[{"package":"widget-a","screenshots":[{"full":""#,
            &long,
            r#"","card":"c"}]}]"#,
        ]
        .concat();
        assert!(parse(&json)[0].screenshots.is_empty());
    }

    #[test]
    fn an_entry_without_a_package_is_skipped() {
        assert_eq!(parse(r#"[{"name":"Nameless"}]"#), Vec::new());
    }
}
