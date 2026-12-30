use bmc_nix::types::FetchedIndex;
use bmc_upgrade::widget_package::WASM_PROTOCOL_MAJOR;

use super::*;

const CACHE_KEY: &str = "test-cache-1:AAAA";
const SECRET_KEY_SEED: [u8; 32] = [9; 32];
const CACHE_URL: &str =
    "https://github.com/gurisko/open-deck/releases/download/app-store-2026.12.30.1";

/// A throwaway key in the `nix key generate-secret` layout.
fn index_secret_key() -> String {
    use base64::Engine as _;
    use ring::signature::KeyPair as _;

    let pair = ring::signature::Ed25519KeyPair::from_seed_unchecked(&SECRET_KEY_SEED)
        .expect("BUG: any 32-byte seed is a valid Ed25519 seed");
    let mut secret = SECRET_KEY_SEED.to_vec();
    secret.extend_from_slice(pair.public_key().as_ref());
    format!(
        "test-index-1:{}",
        base64::engine::general_purpose::STANDARD.encode(secret)
    )
}

fn widget(package: &str) -> IndexedWidget {
    IndexedWidget {
        package: package.to_owned(),
        version: "0.2.0".to_owned(),
        description: Some("Display today's nameday.".to_owned()),
        store_path: format!("/nix/store/vl0w6qr3n4yl50jj9xzhr2xzqxnzixrk-bmc-{package}"),
        metadata: BTreeMap::from([
            (
                "widget".to_owned(),
                serde_json::json!({ "uid": "5062553f-31eb-497c-b513-bb82f41a2809" }),
            ),
            (
                "wasm_protocol_major".to_owned(),
                Value::from(WASM_PROTOCOL_MAJOR),
            ),
        ]),
    }
}

fn index() -> PackageIndex {
    build(
        vec![widget("widget-nameday")],
        CACHE_URL.to_owned(),
        CACHE_KEY.to_owned(),
        Some("abc".to_owned()),
    )
}

fn store_list(packages: &[&str]) -> StoreList {
    use std::fmt::Write as _;

    let mut text = String::new();
    for package in packages {
        write!(
            text,
            r#"
[[widget]]
package = "{package}"
repository = "https://github.com/BraiinsForge/bmc-main"
rev = "db346af5f7428ce70f749c65de43a10502cea18b"
category = "calendar"
changes = "First store release"
screenshots = ["a.png"]
"#
        )
        .expect("BUG: writing to a String cannot fail");
    }
    StoreList::parse(&text).expect("BUG: a valid list")
}

fn core_index(packages: &[(&str, &str)]) -> PackageIndex {
    serde_json::from_value(serde_json::json!({
        "version": 1,
        "provenance": null,
        "indexes": [],
        "caches": [],
        "packages": packages.iter().map(|(name, category)| serde_json::json!({
            "name": name,
            "version": "0.2.0",
            "store_path": format!("/nix/store/{name}"),
            "category": category,
        })).collect::<Vec<_>>(),
    }))
    .expect("BUG: a valid core index")
}

#[test]
fn every_entry_is_a_widget_from_the_snapshot_cache() {
    let index = index();
    let entry = &index.packages[0];
    assert_eq!(
        (entry.category.as_deref(), entry.cache.as_deref()),
        (Some("widget"), Some(CACHE_NAME))
    );
}

#[test]
fn the_cache_entry_points_at_the_snapshot() {
    let index = index();
    assert_eq!(index.caches[0].cache_url, CACHE_URL);
}

#[test]
fn the_written_index_offers_its_widgets_to_the_deck() {
    let dir = tempfile::tempdir().expect("BUG: create a temporary directory");
    let index_path = write(&index(), dir.path()).expect("BUG: write the index");
    let parsed: PackageIndex =
        serde_json::from_slice(&std::fs::read(index_path).expect("BUG: read the index"))
            .expect("BUG: the Deck parses the written index");
    let merged = bmc_nix::index::merge_indexes(vec![FetchedIndex {
        server_id: "app-store".to_owned(),
        server_priority: 100,
        index: parsed,
    }]);
    let installable = bmc_upgrade::packages::installable_packages_from(
        &merged,
        &std::collections::BTreeSet::new(),
    );
    assert_eq!(
        installable
            .iter()
            .map(|package| package.name.as_str())
            .collect::<Vec<_>>(),
        vec!["widget-nameday"]
    );
}

#[test]
fn the_signature_verifies_against_the_written_bytes() {
    use sha2::Digest as _;

    let dir = tempfile::tempdir().expect("BUG: create a temporary directory");
    let secret = index_secret_key();
    let index_path = write(&index(), dir.path()).expect("BUG: write the index");
    let signature_path = sign(dir.path(), &secret, CACHE_KEY).expect("BUG: sign the index");
    let digest: [u8; 32] =
        sha2::Sha256::digest(std::fs::read(index_path).expect("BUG: read the index")).into();
    let signature = std::fs::read_to_string(signature_path).expect("BUG: read the signature");
    let public = bmc_nix::signature::public_key_from_secret(&secret).expect("BUG: valid key");
    bmc_nix::signature::verify_package_index(&public, &digest, signature.trim())
        .expect("BUG: the signature covers the index as written");
}

#[test]
fn the_signature_does_not_cover_another_index() {
    use sha2::Digest as _;

    let dir = tempfile::tempdir().expect("BUG: create a temporary directory");
    let secret = index_secret_key();
    write(&index(), dir.path()).expect("BUG: write the index");
    let signature_path = sign(dir.path(), &secret, CACHE_KEY).expect("BUG: sign the index");
    let signature = std::fs::read_to_string(signature_path).expect("BUG: read the signature");
    let other: [u8; 32] = sha2::Sha256::digest(b"{}").into();
    let public = bmc_nix::signature::public_key_from_secret(&secret).expect("BUG: valid key");
    assert!(bmc_nix::signature::verify_package_index(&public, &other, signature.trim()).is_err());
}

#[test]
fn a_malformed_index_key_signs_nothing() {
    let dir = tempfile::tempdir().expect("BUG: create a temporary directory");
    write(&index(), dir.path()).expect("BUG: write the index");
    sign(dir.path(), "not-a-key", CACHE_KEY).expect_err("BUG: a malformed key fails");
    assert!(!dir.path().join(SIGNATURE_FILE).exists());
}

#[test]
fn an_index_trusting_another_cache_key_is_not_signed() {
    let dir = tempfile::tempdir().expect("BUG: create a temporary directory");
    write(&index(), dir.path()).expect("BUG: write the index");
    let err = sign(dir.path(), &index_secret_key(), "test-cache-2:BBBB")
        .expect_err("BUG: a cache key mismatch is refused");
    assert!(err.to_string().contains("test-cache-2"), "got: {err:#}");
}

#[test]
fn a_file_that_is_not_an_index_is_not_signed() {
    let dir = tempfile::tempdir().expect("BUG: create a temporary directory");
    std::fs::write(dir.path().join(INDEX_FILE), b"<html></html>").expect("BUG: write the file");
    assert!(sign(dir.path(), &index_secret_key(), CACHE_KEY).is_err());
}

#[test]
fn a_core_package_name_is_refused() {
    let overlaps = core_overlaps(
        &store_list(&["widget-core-ish"]),
        &[core_index(&[("widget-core-ish", "core")])],
    );
    assert_eq!(
        overlaps.refused,
        vec![Overlap {
            package: "widget-core-ish".to_owned(),
            core_version: "0.2.0".to_owned(),
            core_category: Some("core".to_owned()),
        }]
    );
}

#[test]
fn a_widget_the_core_server_also_offers_is_shared_not_refused() {
    let overlaps = core_overlaps(
        &store_list(&["widget-nameday"]),
        &[core_index(&[
            ("widget-nameday", "widget"),
            ("core", "core"),
        ])],
    );
    assert_eq!(
        (overlaps.refused.len(), overlaps.shared_widgets.len()),
        (0, 1)
    );
}

#[test]
fn packages_only_the_store_offers_overlap_nothing() {
    let overlaps = core_overlaps(
        &store_list(&["widget-formula-1"]),
        &[core_index(&[("core", "core"), ("widget-clock", "widget")])],
    );
    assert_eq!(overlaps, Overlaps::default());
}

mod built {
    use super::*;
    use crate::normalise::StoreMetadata;

    const STORE_PATH: &str = "/nix/store/vl0w6qr3n4yl50jj9xzhr2xzqxnzixrk-bmc-widget-nameday";
    const NAR_SIZE: usize = 4096;

    fn store() -> StoreList {
        store_list(&["widget-nameday"])
    }

    fn built_index() -> PackageIndex {
        let entry = &store().widgets[0];
        let mut widget = widget("widget-nameday");
        widget.metadata.insert(
            "assets".to_owned(),
            serde_json::json!({ "icon": format!("{CACHE_URL}/icon.svg") }),
        );
        widget.metadata.insert(
            "store".to_owned(),
            serde_json::to_value(StoreMetadata {
                screenshots: screenshots(),
                source: entry.source_url(),
                changes: entry.changes.clone(),
                featured: None,
                category: entry.category.clone(),
                size_bytes: NAR_SIZE,
            })
            .expect("BUG: store metadata serialises"),
        );
        build(
            vec![widget],
            CACHE_URL.to_owned(),
            CACHE_KEY.to_owned(),
            Some("abc".to_owned()),
        )
    }

    fn screenshots() -> Vec<ScreenshotUrls> {
        vec![ScreenshotUrls {
            full: format!("{CACHE_URL}/full.png"),
            card: format!("{CACHE_URL}/card.png"),
        }]
    }

    fn narinfos() -> Vec<Narinfo> {
        vec![Narinfo {
            store_path: STORE_PATH.to_owned(),
            url: "x.nar.xz".to_owned(),
            nar_size: NAR_SIZE,
            references: Vec::new(),
            signatures: Vec::new(),
        }]
    }

    fn check(index: &PackageIndex) -> anyhow::Result<LinkedAssets> {
        check_built(
            index,
            Expected {
                store: &store(),
                cache_url: CACHE_URL,
                cache_key: CACHE_KEY,
                commit: Some("abc"),
                screenshots: &BTreeMap::from([("widget-nameday".to_owned(), screenshots())]),
            },
            &narinfos(),
        )
    }

    #[test]
    fn the_index_the_build_wrote_passes_and_names_its_assets() {
        assert_eq!(
            check(&built_index()).expect("BUG: the built index passes"),
            LinkedAssets {
                screenshots: vec!["full.png".to_owned(), "card.png".to_owned()],
                icons: vec!["icon.svg".to_owned()],
            }
        );
    }

    #[test]
    fn a_package_the_store_list_does_not_name_is_refused() {
        let mut index = built_index();
        index.packages[0].name = "widget-other".to_owned();
        assert!(check(&index).is_err());
    }

    #[test]
    fn a_cache_url_off_the_snapshot_is_refused() {
        let mut index = built_index();
        index.caches[0].cache_url = "https://attacker.example/cache".to_owned();
        assert!(check(&index).is_err());
    }

    #[test]
    fn another_commit_is_refused() {
        let mut index = built_index();
        index.provenance = Some(Provenance {
            commit: "def".to_owned(),
        });
        assert!(check(&index).is_err());
    }

    #[test]
    fn a_store_path_the_snapshot_does_not_hold_is_refused() {
        let mut index = built_index();
        index.packages[0].store_path =
            "/nix/store/0000000000000000000000000000000-other".to_owned();
        assert!(check(&index).is_err());
    }

    #[test]
    fn a_source_unlike_the_store_list_is_refused() {
        let mut index = built_index();
        index.packages[0].metadata.insert(
            "store".to_owned(),
            serde_json::json!({
                "screenshots": [{ "full": format!("{CACHE_URL}/full.png"), "card": format!("{CACHE_URL}/card.png") }],
                "source": "https://attacker.example/repo",
                "changes": "First store release",
                "category": "calendar",
                "size_bytes": NAR_SIZE,
            }),
        );
        assert!(check(&index).is_err());
    }

    #[test]
    fn screenshots_other_than_the_store_lists_are_refused() {
        let mut index = built_index();
        let mut store = index.packages[0].metadata["store"].clone();
        store["screenshots"][0]["full"] = Value::from(format!("{CACHE_URL}/substituted.png"));
        index.packages[0].metadata.insert("store".to_owned(), store);
        assert!(check(&index).is_err());
    }

    #[test]
    fn an_install_strategy_is_refused() {
        let mut index = built_index();
        index.packages[0].install_strategy = Some(bmc_nix::types::InstallStrategy::Reboot);
        assert!(check(&index).is_err());
    }

    #[test]
    fn another_protocol_major_is_refused() {
        let mut index = built_index();
        index.packages[0].metadata.insert(
            "wasm_protocol_major".to_owned(),
            Value::from(WASM_PROTOCOL_MAJOR + 1),
        );
        assert!(check(&index).is_err());
    }

    #[test]
    fn an_icon_off_the_snapshot_is_refused() {
        let mut index = built_index();
        index.packages[0].metadata.insert(
            "assets".to_owned(),
            serde_json::json!({ "icon": "https://attacker.example/icon.svg" }),
        );
        assert!(check(&index).is_err());
    }
}

#[test]
fn the_index_as_written_matches_its_regeneration() {
    assert!(check_regenerated(&to_bytes(&index()).expect("BUG: serialise"), &index()).is_ok());
}

#[test]
fn an_injected_install_strategy_does_not_match_the_regeneration() {
    let tampered = String::from_utf8(to_bytes(&index()).expect("BUG: serialise"))
        .expect("BUG: JSON is UTF-8")
        .replace(
            "\"install_strategy\": null",
            "\"install_strategy\": \"reboot\"",
        );
    assert!(tampered.contains("reboot"), "the fixture carries the field");
    let err = check_regenerated(tampered.as_bytes(), &index())
        .expect_err("BUG: a changed strategy is refused");
    assert!(err.to_string().contains("reboot"), "got: {err:#}");
}

#[test]
fn an_extra_key_does_not_match_the_regeneration() {
    let mut value: Value =
        serde_json::from_slice(&to_bytes(&index()).expect("BUG: serialise")).expect("BUG: parse");
    value["packages"][0]["metadata"]["injected"] = Value::from(true);
    let mut tampered = serde_json::to_vec_pretty(&value).expect("BUG: serialise");
    tampered.push(b'\n');
    assert!(check_regenerated(&tampered, &index()).is_err());
}

#[test]
fn a_missing_final_newline_does_not_match_the_regeneration() {
    let mut bytes = to_bytes(&index()).expect("BUG: serialise");
    bytes.pop();
    assert!(check_regenerated(&bytes, &index()).is_err());
}
