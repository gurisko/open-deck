//! Widget requests to browse the device's catalogue and install, uninstall or update widgets.

/// One store request the runtime publishes on the host-side channel.
/// The longest package name an install may give; longer is refused before it is read.
/// Well over the longest widget package, `widget-custom_` and a 64-byte widget name.
pub const MAX_STORE_PACKAGE_NAME_BYTES: u32 = 128;

/// The longest list of package names an update may give, one per line.
/// Sixteen of the longest names, and well inside one Wayland message.
pub const MAX_STORE_UPDATE_LIST_BYTES: u32 = 16 * (MAX_STORE_PACKAGE_NAME_BYTES + 1);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoreRequest {
    ListInstallable,
    Install {
        request_id: u32,
        package: String,
    },
    /// A widget package archive a fetch brought in.
    InstallFile {
        request_id: u32,
        package: bmc_widget_protocol::PackageFile,
    },
    Uninstall {
        request_id: u32,
        package: String,
    },
    /// No packages means every widget the user installed.
    Update {
        request_id: u32,
        packages: Vec<String>,
    },
    /// Take the widget off the screen, when the settings tray raised it above the scenes.
    Close,
}
