//! A catalogue as the host sends one, for the gallery and the tests:
//! the store's first two listings, the built-in clock, the weather widget,
//! two widgets with no pictures yet, and the store itself.

use bmc_wasm_sdk::store::{InstallableWidget, Screenshot};

const SNAPSHOT: &str =
    "https://github.com/gurisko/open-deck/releases/download/app-store-2026.12.30.1";
const UPSTREAM: &str =
    "https://github.com/BraiinsForge/bmc-main/tree/db346af5f7428ce70f749c65de43a10502cea18b";

/// The URLs of a mock screenshot named `name`, full size and card.
#[must_use]
pub fn screenshot(name: &str) -> Screenshot {
    Screenshot {
        full: [SNAPSHOT, "/", name, ".png"].concat(),
        card: [SNAPSHOT, "/", name, "-card.png"].concat(),
    }
}

fn widget(package: &str, name: &str, description: &str) -> InstallableWidget {
    InstallableWidget {
        package: package.to_owned(),
        name: name.to_owned(),
        description: description.to_owned(),
        category: "misc".to_owned(),
        version: "0.1.0".to_owned(),
        ..InstallableWidget::default()
    }
}

/// The mock catalogue: two updates wait, Formula 1 is not installed.
#[must_use]
pub fn catalogue() -> Vec<InstallableWidget> {
    vec![
        InstallableWidget {
            category: "sports".to_owned(),
            screenshots: ["formula-1-race", "formula-1-next-race", "formula-1-driver"]
                .map(screenshot)
                .to_vec(),
            source: [UPSTREAM, "/widgets-wasm/formula-1"].concat(),
            changes: "2027 calendar".to_owned(),
            featured: Some(1),
            size_bytes: Some(1_450_000),
            store_category: "sport".to_owned(),
            ..widget(
                "widget-formula-1",
                "Formula 1",
                "Next race countdown, the live running order and the championship standings.",
            )
        },
        InstallableWidget {
            category: "calendar".to_owned(),
            version: "0.2.0".to_owned(),
            installed: true,
            installed_version: "0.1.0".to_owned(),
            update_available: true,
            screenshots: vec![screenshot("nameday-names")],
            source: [UPSTREAM, "/widgets-wasm/nameday"].concat(),
            changes: "Czech and Slovak names, fixes the leap day".to_owned(),
            featured: Some(2),
            size_bytes: Some(620_000),
            store_category: "calendar".to_owned(),
            ..widget(
                "widget-nameday",
                "Nameday",
                "Whose name day it is today and tomorrow, in Czech and Slovak.",
            )
        },
        InstallableWidget {
            category: "weather".to_owned(),
            version: "0.3.0".to_owned(),
            installed: true,
            installed_version: "0.2.0".to_owned(),
            update_available: true,
            screenshots: vec![screenshot("weather-full")],
            source: "https://github.com/gurisko/open-deck/tree/master/widgets-wasm/weather"
                .to_owned(),
            changes: "Hourly wind on the large tile".to_owned(),
            featured: Some(3),
            size_bytes: Some(2_100_000),
            store_category: "weather".to_owned(),
            ..widget(
                "widget-weather",
                "Weather",
                "Current conditions and forecast for a chosen location",
            )
        },
        InstallableWidget {
            category: "clock".to_owned(),
            installed: true,
            installed_version: "0.1.0".to_owned(),
            store_category: "clock".to_owned(),
            ..widget(
                "widget-clock",
                "Clock",
                "Analog and digital clock with multiple sizes and styles",
            )
        },
        InstallableWidget {
            category: "space".to_owned(),
            version: "0.3.1".to_owned(),
            screenshots: vec![screenshot("spacex-launch")],
            featured: Some(4),
            store_category: "space".to_owned(),
            ..widget(
                "widget-spacex-launch",
                "SpaceX launch",
                "A countdown to the next SpaceX launch, with its rocket and pad.",
            )
        },
        InstallableWidget {
            category: "space".to_owned(),
            screenshots: vec![screenshot("iss-position")],
            featured: Some(5),
            store_category: "space".to_owned(),
            ..widget(
                "widget-iss-position",
                "ISS position",
                "Where the International Space Station is over the Earth right now.",
            )
        },
        InstallableWidget {
            category: "utility".to_owned(),
            installed: true,
            installed_version: "0.1.0".to_owned(),
            ..widget(
                "widget-app-store",
                "App Store",
                "Browse, install, update and remove widgets from the Deck's catalogue",
            )
        },
    ]
}
