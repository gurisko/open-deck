//! The App Store as one more package server:
//! its widgets install and update through the same index merge as the core's.
//!
//! The Deck's server list comes from the factory image,
//! so the firmware adds the store's entry itself at startup.

use std::path::Path;

use bmc_nix::registration::{OtherServers, RegisterError, prepare_registration};
use bmc_nix::servers_config::load_servers_config_opt;
use bmc_nix::types::{ServerEntry, ServerSource};
use tracing::{info, warn};

use crate::packages::default_servers_config_path;

pub const APP_STORE_SERVER_ID: &str = "app-store";

/// The rolling pointer release holds the store's newest signed index.
pub const APP_STORE_INDEX_URL: &str =
    "https://github.com/gurisko/open-deck/releases/download/app-store/nix-package-index.v1.json";

/// Public half of the Ed25519 key the store's CI signs its index with, as `name:base64`.
/// Empty until the key exists: the firmware registers no store while it is.
pub const APP_STORE_INDEX_PUBLIC_KEY: &str = "";

#[derive(Debug, PartialEq, Eq)]
pub enum StoreRegistration {
    Registered {
        priority: u32,
    },
    AlreadyRegistered,
    NoPublicKey,
    /// Neither the runtime registry nor its shipped default exists.
    NoServersConfig,
    /// No other server is enabled: someone cleared the list on purpose,
    /// and a store entry would make it look configured again.
    NoOtherServer,
}

/// Adds the store's entry to the registry at `servers_config_path`
/// unless it is there already, enabled or not: a disabled entry is someone's choice.
/// The entry is optional, so a store that cannot be reached never stops an update,
/// and it ranks below every other server.
///
/// # Errors
///
/// Returns [`RegisterError`] when the registry cannot be read or written.
pub fn register_app_store_server(
    servers_config_path: &Path,
    public_key: &str,
) -> Result<StoreRegistration, RegisterError> {
    if public_key.trim().is_empty() {
        return Ok(StoreRegistration::NoPublicKey);
    }
    let default_path = default_servers_config_path(servers_config_path);
    let Some(config) = load_servers_config_opt(servers_config_path, &default_path)? else {
        return Ok(StoreRegistration::NoServersConfig);
    };
    if config.servers.iter().any(|s| s.id == APP_STORE_SERVER_ID) {
        return Ok(StoreRegistration::AlreadyRegistered);
    }
    if !config.servers.iter().any(|s| s.enabled) {
        return Ok(StoreRegistration::NoOtherServer);
    }
    let priority = config
        .servers
        .iter()
        .map(|s| s.priority)
        .chain([config.factory.priority])
        .max()
        .unwrap_or(0)
        .saturating_add(1);
    let entry = ServerEntry {
        id: APP_STORE_SERVER_ID.to_owned(),
        source: ServerSource::Index {
            index_url: APP_STORE_INDEX_URL.to_owned(),
        },
        known_public_key: public_key.to_owned(),
        priority,
        enabled: true,
        required: false,
        signed_index: true,
    };
    prepare_registration(
        servers_config_path,
        &default_path,
        entry,
        None,
        OtherServers::Keep,
    )?
    .persist()?;
    Ok(StoreRegistration::Registered { priority })
}

/// [`register_app_store_server`] with the shipped key, logging the outcome:
/// a store that cannot be registered leaves the core's updates as they are.
pub fn ensure_app_store_server(servers_config_path: &Path) {
    match register_app_store_server(servers_config_path, APP_STORE_INDEX_PUBLIC_KEY) {
        Ok(StoreRegistration::Registered { priority }) => {
            info!(priority, "registered the App Store package server");
        }
        Ok(StoreRegistration::AlreadyRegistered) => {}
        Ok(StoreRegistration::NoPublicKey) => {
            info!("no App Store public key in this build; not registering the store");
        }
        Ok(StoreRegistration::NoServersConfig) => {
            warn!(
                path = %servers_config_path.display(),
                "no package server registry; not registering the App Store"
            );
        }
        Ok(StoreRegistration::NoOtherServer) => {
            info!("no package server is enabled; not registering the App Store");
        }
        Err(error) => warn!(%error, "could not register the App Store package server"),
    }
}

#[cfg(test)]
mod tests;
