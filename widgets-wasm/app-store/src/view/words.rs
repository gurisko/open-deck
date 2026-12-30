//! The words more than one screen draws.

use bmc_wasm_sdk::figure::{CldrUnit, Figure, Part};
use bmc_wasm_sdk::format::FigureExt as _;
use bmc_wasm_sdk::store::InstallableWidget;
use bmc_wasm_sdk::{Intl, format_message};

use crate::catalogue::{self, Action};

const BYTES_PER_KILOBYTE: f64 = 1_000.0;
const BYTES_PER_MEGABYTE: f64 = 1_000_000.0;

/// The title of the shelf of store category `slug`, as the user reads it:
/// the store's own categories and the manifest's are worded, any other slug shows as it is.
#[must_use]
pub fn category_title(intl: &Intl, slug: &str) -> String {
    match slug {
        "calendar" => format_message!(
            intl,
            default_message: "Calendar",
            description: "App Store, the title of the shelf of calendar and dated-event widgets, and the category line under such a widget",
        ),
        "clock" => format_message!(
            intl,
            default_message: "Clock",
            description: "App Store, the title of the shelf of time and date widgets, and the category line under such a widget",
        ),
        "finance" => format_message!(
            intl,
            default_message: "Finance",
            description: "App Store, the title of the shelf of stock, currency and crypto price widgets, and the category line under such a widget",
        ),
        "knowledge" => format_message!(
            intl,
            default_message: "Knowledge",
            description: "App Store, the title of the shelf of facts and trivia widgets, and the category line under such a widget",
        ),
        "media" => format_message!(
            intl,
            default_message: "Media",
            description: "App Store, the title of the shelf of audio, video and image widgets, and the category line under such a widget",
        ),
        "mining" => format_message!(
            intl,
            default_message: "Mining",
            description: "App Store, the title of the shelf of Bitcoin mining widgets (miners, pools, the network), and the category line under such a widget",
        ),
        "space" => format_message!(
            intl,
            default_message: "Space",
            description: "App Store, the title of the shelf of space and astronomy widgets, and the category line under such a widget",
        ),
        "sport" | "sports" => format_message!(
            intl,
            default_message: "Sport",
            description: "App Store, the title of the shelf of sports results and live timing widgets, and the category line under such a widget",
        ),
        "utility" => format_message!(
            intl,
            default_message: "Utilities",
            description: "App Store, the title of the shelf of tools and system widgets, and the category line under such a widget",
        ),
        "weather" => format_message!(
            intl,
            default_message: "Weather",
            description: "App Store, the title of the shelf of weather and forecast widgets, and the category line under such a widget",
        ),
        "misc" => format_message!(
            intl,
            default_message: "Other",
            description: "App Store, the title of the shelf of widgets with no category, and the category line under such a widget",
        ),
        other => other.to_owned(),
    }
}

/// The line under a widget's card: whether it is installed or has an update, else its category.
#[must_use]
pub fn card_line(intl: &Intl, widget: &InstallableWidget) -> (String, bool) {
    if widget.update_available {
        let words = format_message!(
            intl,
            default_message: "Update available",
            description: "App Store, the line under an installed widget's card when the store offers a newer version; drawn in the accent",
        );
        (words, true)
    } else if widget.installed {
        let words = format_message!(
            intl,
            default_message: "Installed",
            description: "App Store, the line under the card of a widget the Deck has installed; drawn in the accent",
        );
        (words, true)
    } else {
        (
            category_title(intl, catalogue::shelf_category(widget)),
            false,
        )
    }
}

/// The label of the button that does `action`, `None` for a widget that offers nothing.
#[must_use]
pub fn action_label(intl: &Intl, action: Action) -> Option<String> {
    Some(match action {
        Action::Install => format_message!(
            intl,
            default_message: "Install",
            description: "App Store, the button on a widget's page that installs it; the Deck asks the user first",
        ),
        Action::Update => format_message!(
            intl,
            default_message: "Update",
            description: "App Store, the button on a widget's page or its row under Updates that installs its newer version; the Deck asks the user first",
        ),
        Action::Remove => format_message!(
            intl,
            default_message: "Remove",
            description: "App Store, the button on a widget's page or its row under Installed that uninstalls it; the Deck asks the user first",
        ),
        Action::None => return None,
    })
}

/// The download a widget's package makes, as the device writes sizes, such as 1.4 MB.
#[must_use]
pub fn size(bytes: u64) -> Option<String> {
    #[expect(
        clippy::cast_precision_loss,
        reason = "a widget package is far below 2^52 bytes"
    )]
    let bytes = bytes as f64;
    let figure = if bytes < BYTES_PER_MEGABYTE {
        Figure::new(
            bytes / BYTES_PER_KILOBYTE,
            Part::cldr(CldrUnit::DigitalKilobyte),
            0,
        )
    } else {
        Figure::new(
            bytes / BYTES_PER_MEGABYTE,
            Part::cldr(CldrUnit::DigitalMegabyte),
            1,
        )
    };
    figure.format_text()
}
