//! The setup card: a system widget the Deck runs in a placed widget's tile
//! while that widget waits for a setting only its owner can give.
//! It names the widget and shows a QR code to the widget's settings in the web app.

use bmc_intl::{Intl, format_message};
use bmc_widget_manifest::Manifest;
use serde_json::{Map, Value};
use uuid::{Uuid, uuid};

use super::params_migration;
use crate::scene::Widget;
use crate::web_links;

/// The card's manifest uid, as `widgets-wasm/setup-card/manifest.json` declares it.
pub(crate) const SETUP_CARD_UID: Uuid = uuid!("85c5472d-3eaa-421d-9d99-502fc5a22028");

const WIDGET_NAME: &str = "widget_name";
const LINK_PATH: &str = "link_path";
const SCAN_HINT: &str = "scan_hint";
const SCAN_HINT_COMPACT: &str = "scan_hint_compact";
const NETWORK_HINT: &str = "network_hint";
const OFFLINE_HINT: &str = "offline_hint";
/// Every param the card takes, each one its manifest declares.
#[cfg(any(test, feature = "manifest-tests"))]
pub(crate) const CARD_PARAMS: [&str; 6] = [
    WIDGET_NAME,
    LINK_PATH,
    SCAN_HINT,
    SCAN_HINT_COMPACT,
    NETWORK_HINT,
    OFFLINE_HINT,
];

/// Whether `widget`, of the package `manifest` describes, waits for its owner to give a required setting:
/// the params it would launch with leave a required field without a value.
/// A widget still owed a migration is not judged; its migrator may yet fill the field.
pub(crate) fn needs_setup(widget: &Widget, manifest: &Manifest) -> bool {
    !params_migration::migration_owed(widget, manifest)
        && bmc_field_schema::lacks_required_value(
            &manifest.params,
            &params_migration::launch_params(widget, manifest),
        )
}

/// The params the card shows `widget` with, its copy worded by `intl`.
pub(crate) fn card_params(widget: &Widget, manifest: &Manifest, intl: &Intl) -> Map<String, Value> {
    let scan_hint = format_message!(
        intl,
        default_message: "Scan to set up",
        description: "On the Deck's screen, in place of a widget that needs a setting: under the widget's name, beside a QR code that opens the widget's settings on a phone",
    );
    let scan_hint_compact = format_message!(
        intl,
        default_message: "Scan on the Deck's Wi-Fi",
        description: "On the Deck's smallest widget tile, in place of a widget that needs a setting: the one line under a QR code that opens the widget's settings, which a phone reaches only on the same Wi-Fi as the Deck",
    );
    let network_hint = format_message!(
        intl,
        default_message: "Use a phone on the same Wi-Fi",
        description: "On the Deck's screen, in place of a widget that needs a setting: under \"Scan to set up\", saying the QR code opens only on a phone on the same Wi-Fi as the Deck",
    );
    let offline_hint = format_message!(
        intl,
        default_message: "Connect the Deck to Wi-Fi first",
        description: "On the Deck's screen, in place of a widget that needs a setting: under the widget's name, in place of the QR code while the Deck is on no network a phone can reach",
    );
    Map::from_iter([
        (
            WIDGET_NAME.to_owned(),
            Value::from(manifest.name.to_string()),
        ),
        (
            LINK_PATH.to_owned(),
            Value::from(web_links::widget_setup_path(widget.id)),
        ),
        (SCAN_HINT.to_owned(), Value::from(scan_hint)),
        (SCAN_HINT_COMPACT.to_owned(), Value::from(scan_hint_compact)),
        (NETWORK_HINT.to_owned(), Value::from(network_hint)),
        (OFFLINE_HINT.to_owned(), Value::from(offline_hint)),
    ])
}

#[cfg(test)]
mod tests;
