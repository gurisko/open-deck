use std::path::{Path, PathBuf};

use bmc_nix::types::{ServerSource, ServersConfig};

use super::*;

const KEY: &str = "app-store-test:AAAA";

const CORE_ONLY: &str = r#"{
  "factory": {"id": "factory", "base_url": "https://factory.example", "known_public_key": "factory:key", "priority": 0, "enabled": true},
  "servers": [{"id": "forge", "feed_url": "https://forge.example/nix-package-feed.v1.json", "known_public_key": "forge:key", "priority": 50, "enabled": true}]
}"#;

struct Registry {
    _dir: tempfile::TempDir,
    runtime: PathBuf,
}

impl Registry {
    fn new() -> Self {
        let dir = tempfile::tempdir().expect("BUG: tempdir");
        let runtime = dir.path().join("servers.json");
        Self { _dir: dir, runtime }
    }

    fn with_runtime(contents: &str) -> Self {
        let registry = Self::new();
        std::fs::write(&registry.runtime, contents).expect("BUG: write runtime registry");
        registry
    }

    fn with_default(contents: &str) -> Self {
        let registry = Self::new();
        std::fs::write(default_servers_config_path(&registry.runtime), contents)
            .expect("BUG: write default registry");
        registry
    }

    fn register(&self, key: &str) -> StoreRegistration {
        register_app_store_server(&self.runtime, key).expect("BUG: registration runs")
    }

    fn read(&self) -> ServersConfig {
        read_config(&self.runtime)
    }
}

fn read_config(path: &Path) -> ServersConfig {
    serde_json::from_str(&std::fs::read_to_string(path).expect("BUG: registry written"))
        .expect("BUG: registry parses")
}

fn store_entry(config: &ServersConfig) -> Option<&ServerEntry> {
    config.servers.iter().find(|s| s.id == APP_STORE_SERVER_ID)
}

#[test]
fn the_store_is_added_as_an_optional_index_server() {
    let registry = Registry::with_runtime(CORE_ONLY);

    registry.register(KEY);

    let config = registry.read();
    let store = store_entry(&config).expect("BUG: the store is registered");
    assert_eq!(
        (
            matches!(&store.source, ServerSource::Index { index_url } if index_url == APP_STORE_INDEX_URL),
            store.known_public_key.as_str(),
            store.required,
            store.enabled,
        ),
        (true, KEY, false, true),
        "a required store would stop core updates whenever GitHub is down"
    );
}

#[test]
fn the_store_index_is_taken_only_when_signed() {
    let registry = Registry::with_runtime(CORE_ONLY);

    registry.register(KEY);

    let config = registry.read();
    assert!(
        store_entry(&config)
            .expect("BUG: the store is registered")
            .signed_index,
        "an unsigned store index could name any cache and have its key trusted"
    );
}

#[test]
fn the_store_ranks_below_every_other_server() {
    let registry = Registry::with_runtime(CORE_ONLY);

    assert_eq!(
        registry.register(KEY),
        StoreRegistration::Registered { priority: 51 }
    );
}

#[test]
fn the_core_server_stays_as_it_was() {
    let registry = Registry::with_runtime(CORE_ONLY);

    registry.register(KEY);

    let config = registry.read();
    let core = config
        .servers
        .iter()
        .find(|s| s.id == "forge")
        .expect("BUG: the core server stays");
    assert_eq!(
        (core.priority, core.enabled, core.required),
        (50, true, true)
    );
}

#[test]
fn a_registry_from_the_shipped_default_keeps_its_factory_entry() {
    let registry = Registry::with_default(CORE_ONLY);

    registry.register(KEY);

    let config = registry.read();
    assert_eq!(
        (
            config.factory.id.as_str(),
            config.bootstrapped_factory,
            config.servers.len()
        ),
        ("factory", false, 2)
    );
}

#[test]
fn a_registered_store_is_left_alone() {
    let registry = Registry::with_runtime(CORE_ONLY);
    registry.register(KEY);
    let before = std::fs::read_to_string(&registry.runtime).expect("BUG: registry written");

    let outcome = registry.register("app-store-test:BBBB");

    assert_eq!(
        (
            outcome,
            std::fs::read_to_string(&registry.runtime).expect("BUG: registry written")
        ),
        (StoreRegistration::AlreadyRegistered, before)
    );
}

#[test]
fn a_store_the_owner_disabled_stays_disabled() {
    let registry = Registry::with_runtime(CORE_ONLY);
    registry.register(KEY);
    let disabled = std::fs::read_to_string(&registry.runtime)
        .expect("BUG: registry written")
        .replace(
            "\"enabled\": true,\n      \"required\": false",
            "\"enabled\": false,\n      \"required\": false",
        );
    std::fs::write(&registry.runtime, &disabled).expect("BUG: write registry");

    registry.register(KEY);

    assert!(
        !store_entry(&registry.read())
            .expect("BUG: the store stays registered")
            .enabled
    );
}

#[test]
fn no_key_registers_nothing() {
    let registry = Registry::with_runtime(CORE_ONLY);

    let outcome = registry.register("  ");

    assert_eq!(
        (outcome, store_entry(&registry.read()).is_some()),
        (StoreRegistration::NoPublicKey, false),
        "a store entry without its key would trust an index nobody can check"
    );
}

#[test]
fn no_registry_registers_nothing() {
    let registry = Registry::new();

    let outcome = registry.register(KEY);

    assert_eq!(
        (outcome, registry.runtime.exists()),
        (StoreRegistration::NoServersConfig, false)
    );
}

#[test]
fn a_cleared_server_list_stays_cleared() {
    let cleared = CORE_ONLY.replace(
        r#"[{"id": "forge", "feed_url": "https://forge.example/nix-package-feed.v1.json", "known_public_key": "forge:key", "priority": 50, "enabled": true}]"#,
        "[]",
    );
    let registry = Registry::with_runtime(&cleared);

    assert_eq!(registry.register(KEY), StoreRegistration::NoOtherServer);
}
