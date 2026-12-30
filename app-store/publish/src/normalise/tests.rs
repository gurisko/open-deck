use std::os::unix::fs::PermissionsExt as _;

use bmc_upgrade::widget_package::{WASM_PROTOCOL_MAJOR, expected_wrapper};

use super::*;
use crate::store_list::StoreList;

const STORE_PATH: &str = "/nix/store/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-bmc-widget-nameday";

fn entry() -> StoreEntry {
    StoreList::parse(
        r#"
[[widget]]
package = "widget-nameday"
repository = "https://github.com/BraiinsForge/bmc-main"
rev = "db346af5f7428ce70f749c65de43a10502cea18b"
directory = "widgets-wasm/nameday"
category = "calendar"
changes = "First store release"
screenshots = ["names.png"]
"#,
    )
    .expect("BUG: a valid list")
    .widgets
    .remove(0)
}

fn write(path: &Path, contents: &[u8], executable: bool) {
    std::fs::create_dir_all(path.parent().expect("BUG: a file has a parent"))
        .expect("BUG: create the fixture's directories");
    std::fs::write(path, contents).expect("BUG: write a fixture file");
    let mode = if executable { 0o755 } else { 0o644 };
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
        .expect("BUG: set a fixture file's mode");
}

/// The tree `nix/wasm-widgets.nix` builds for a profile-mode widget.
fn built_package(name: &str, version: &str, protocol_major: u16) -> tempfile::TempDir {
    let root = tempfile::tempdir().expect("BUG: create a temporary directory");
    let widget = root.path().join("lib/bmc-widgets").join(name);
    let manifest = format!(
        r#"{{
  "uid": "5062553f-31eb-497c-b513-bb82f41a2809",
  "version": "{version}",
  "name": "Nameday",
  "description": "Display today's nameday.",
  "binary": "bin/{name}",
  "supported_viewports": [{{"type": "rectangular", "min_width": 317, "max_width": 1280, "min_height": 238, "max_height": 480}}]
}}"#
    );
    write(&widget.join("manifest.json"), manifest.as_bytes(), false);
    write(
        &widget.join("bin").join(name),
        expected_wrapper(name, protocol_major).as_bytes(),
        true,
    );
    write(
        &widget.join(format!("lib/wasm/{name}.wasm")),
        b"\0asm\x01\0\0\0 body",
        false,
    );
    root
}

fn packaged(version: &str) -> Packaged {
    serde_json::from_value(serde_json::json!({
        "version": version,
        "description": "Display today's nameday.",
        "category": "widget",
        "metadata": {
            "widget": {
                "uid": "5062553f-31eb-497c-b513-bb82f41a2809",
                "display_name": "Nameday",
                "category": "calendar",
                "supported_viewports": [],
                "example": false
            },
            "assets": {
                "icon": "/nix/store/m1fbc1llca2fg8xci5r8mh14radwwbqx-asset.svg",
                "previews": { "full": "/nix/store/x-preview.png" }
            }
        }
    }))
    .expect("BUG: valid packaging fields")
}

fn widget() -> Value {
    serde_json::json!({
        "uid": "5062553f-31eb-497c-b513-bb82f41a2809",
        "display_name": "Nameday",
        "category": "calendar",
        "supported_viewports": []
    })
}

fn store_metadata() -> StoreMetadata {
    StoreMetadata {
        screenshots: vec![ScreenshotUrls {
            full: "https://example.com/full.png".to_owned(),
            card: "https://example.com/card.png".to_owned(),
        }],
        source: entry().source_url(),
        changes: "First store release".to_owned(),
        featured: None,
        category: "calendar".to_owned(),
        size_bytes: 1234,
    }
}

#[test]
fn closure_of_only_the_widget_passes() {
    check_closure("widget-nameday", STORE_PATH, &[STORE_PATH.to_owned()])
        .expect("BUG: the widget alone is a valid closure");
}

#[test]
fn closure_with_a_runtime_dependency_is_refused() {
    let glibc = "/nix/store/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb-glibc-2.40".to_owned();
    let err = check_closure(
        "widget-nameday",
        STORE_PATH,
        &[glibc.clone(), STORE_PATH.to_owned()],
    )
    .expect_err("BUG: a closure carrying glibc must be refused");
    assert!(
        matches!(&err, PackageCheckError::Closure { extra, .. } if *extra == vec![glibc]),
        "expected the extra path named, got {err:?}"
    );
}

#[test]
fn closure_without_the_widget_is_refused() {
    assert!(matches!(
        check_closure("widget-nameday", STORE_PATH, &[]),
        Err(PackageCheckError::ClosureMissesPackage { .. })
    ));
}

#[test]
fn a_package_built_for_the_firmware_major_passes() {
    let root = built_package("nameday", "0.2.0", WASM_PROTOCOL_MAJOR);
    let checked = check_package(
        &entry(),
        root.path(),
        &packaged("0.2.0"),
        WASM_PROTOCOL_MAJOR,
    )
    .expect("BUG: a well-formed package for this major passes");
    assert_eq!(
        checked,
        CheckedPackage {
            manifest: PathBuf::from("lib/bmc-widgets/nameday/manifest.json"),
            icon: None,
        }
    );
}

#[test]
fn a_checked_package_names_its_manifest_icon_inside_the_package() {
    let root = built_package("nameday", "0.2.0", WASM_PROTOCOL_MAJOR);
    let widget = root.path().join("lib/bmc-widgets/nameday");
    let manifest = std::fs::read_to_string(widget.join("manifest.json"))
        .expect("BUG: read the fixture manifest")
        .replacen('{', "{\n  \"icon\": \"assets/icon.svg\",", 1);
    write(&widget.join("manifest.json"), manifest.as_bytes(), false);
    write(&widget.join("assets/icon.svg"), b"<svg/>", false);
    assert_eq!(
        check_package(
            &entry(),
            root.path(),
            &packaged("0.2.0"),
            WASM_PROTOCOL_MAJOR
        )
        .expect("BUG: a package with an icon passes")
        .icon,
        Some(PathBuf::from("lib/bmc-widgets/nameday/assets/icon.svg"))
    );
}

#[test]
fn a_package_built_for_another_major_is_refused() {
    let other = WASM_PROTOCOL_MAJOR + 1;
    let root = built_package("nameday", "0.2.0", other);
    let err = check_package(
        &entry(),
        root.path(),
        &packaged("0.2.0"),
        WASM_PROTOCOL_MAJOR,
    )
    .expect_err("BUG: a package for another protocol major must be refused");
    assert!(
        matches!(
            err,
            PackageCheckError::Package {
                source: WidgetPackageError::ProtocolMajor { package, device },
                ..
            } if package == other && device == WASM_PROTOCOL_MAJOR
        ),
        "expected a protocol major refusal, got {err:?}"
    );
}

#[test]
fn a_package_named_unlike_its_entry_is_refused() {
    let root = built_package("calendar", "0.2.0", WASM_PROTOCOL_MAJOR);
    assert!(matches!(
        check_package(&entry(), root.path(), &packaged("0.2.0"), WASM_PROTOCOL_MAJOR),
        Err(PackageCheckError::PackageName { built, .. }) if built == "widget-calendar"
    ));
}

#[test]
fn packaging_that_disagrees_with_the_manifest_version_is_refused() {
    let root = built_package("nameday", "0.2.0", WASM_PROTOCOL_MAJOR);
    assert!(matches!(
        check_package(
            &entry(),
            root.path(),
            &packaged("0.3.0"),
            WASM_PROTOCOL_MAJOR
        ),
        Err(PackageCheckError::Version { .. })
    ));
}

#[test]
fn packaging_outside_the_widget_category_is_refused() {
    let root = built_package("nameday", "0.2.0", WASM_PROTOCOL_MAJOR);
    let mut core = packaged("0.2.0");
    core.category = Some("core".to_owned());
    assert!(matches!(
        check_package(&entry(), root.path(), &core, WASM_PROTOCOL_MAJOR),
        Err(PackageCheckError::NotWidget { .. })
    ));
}

#[test]
fn an_sdk_example_is_refused() {
    let root = built_package("nameday", "0.2.0", WASM_PROTOCOL_MAJOR);
    let mut example = packaged("0.2.0");
    example.metadata.insert(
        "widget".to_owned(),
        serde_json::json!({ "uid": "x", "example": true }),
    );
    assert!(matches!(
        check_package(&entry(), root.path(), &example, WASM_PROTOCOL_MAJOR),
        Err(PackageCheckError::Example { .. })
    ));
}

#[test]
fn normalised_metadata_stamps_the_proven_protocol_major() {
    let metadata = normalise_metadata(&widget(), WASM_PROTOCOL_MAJOR, None, &store_metadata());
    assert_eq!(
        bmc_upgrade::packages::protocol_major(&metadata),
        WASM_PROTOCOL_MAJOR
    );
}

#[test]
fn normalised_metadata_holds_only_the_keys_the_store_sets() {
    let metadata = normalise_metadata(
        &widget(),
        WASM_PROTOCOL_MAJOR,
        Some("https://example.com/icon.svg".to_owned()),
        &store_metadata(),
    );
    assert_eq!(
        metadata.keys().map(String::as_str).collect::<Vec<_>>(),
        vec!["assets", "store", "wasm_protocol_major", "widget"]
    );
}

#[test]
fn normalised_metadata_carries_the_widget_fields() {
    let metadata = normalise_metadata(&widget(), WASM_PROTOCOL_MAJOR, None, &store_metadata());
    assert_eq!(metadata["widget"], widget());
}

#[test]
fn manifest_fields_mirror_the_upstream_packaging() {
    let fields = manifest_fields(&serde_json::json!({
        "uid": "5062553f-31eb-497c-b513-bb82f41a2809",
        "version": "0.2.0",
        "name": "Nameday",
        "description": { "message": "Display today's nameday.", "description": "for translators" },
        "category": "calendar",
        "supported_viewports": [{ "type": "rectangular" }],
        "params": { "country": {} }
    }))
    .expect("BUG: a valid manifest");
    assert_eq!(
        fields,
        ManifestFields {
            version: "0.2.0".to_owned(),
            description: "Display today's nameday.".to_owned(),
            widget: serde_json::json!({
                "uid": "5062553f-31eb-497c-b513-bb82f41a2809",
                "display_name": "Nameday",
                "category": "calendar",
                "supported_viewports": [{ "type": "rectangular" }]
            }),
        }
    );
}

#[test]
fn manifest_fields_default_the_category_and_carry_a_subname() {
    let fields = manifest_fields(&serde_json::json!({
        "uid": "u",
        "version": "1.0.0",
        "name": "Clock",
        "subname": { "message": "World" },
        "description": "Tell the time."
    }))
    .expect("BUG: a valid manifest");
    assert_eq!(
        fields.widget,
        serde_json::json!({
            "uid": "u",
            "display_name": "Clock",
            "subname": "World",
            "category": "misc",
            "supported_viewports": []
        })
    );
}

#[test]
fn a_null_subname_is_no_subname() {
    let fields = manifest_fields(&serde_json::json!({
        "uid": "u",
        "version": "1.0.0",
        "name": "Clock",
        "subname": null,
        "description": "Tell the time."
    }))
    .expect("BUG: a null optional field is absent");
    assert!(fields.widget.get("subname").is_none());
}

#[test]
fn a_manifest_without_a_uid_has_no_fields() {
    assert!(
        manifest_fields(
            &serde_json::json!({ "version": "1.0.0", "name": "x", "description": "y" })
        )
        .is_err()
    );
}

#[test]
fn normalised_metadata_publishes_only_the_icon_at_its_url() {
    let metadata = normalise_metadata(
        &widget(),
        WASM_PROTOCOL_MAJOR,
        Some("https://example.com/icon.svg".to_owned()),
        &store_metadata(),
    );
    assert_eq!(
        metadata["assets"],
        serde_json::json!({ "icon": "https://example.com/icon.svg" })
    );
}

#[test]
fn normalised_metadata_drops_store_path_assets_without_an_icon() {
    let metadata = normalise_metadata(&widget(), WASM_PROTOCOL_MAJOR, None, &store_metadata());
    assert!(!metadata.contains_key("assets"));
}

#[test]
fn normalised_metadata_carries_the_store_object() {
    let metadata = normalise_metadata(&widget(), WASM_PROTOCOL_MAJOR, None, &store_metadata());
    assert_eq!(
        metadata["store"],
        serde_json::json!({
            "screenshots": [{
                "full": "https://example.com/full.png",
                "card": "https://example.com/card.png"
            }],
            "source": "https://github.com/BraiinsForge/bmc-main/tree/db346af5f7428ce70f749c65de43a10502cea18b/widgets-wasm/nameday",
            "changes": "First store release",
            "category": "calendar",
            "size_bytes": 1234
        })
    );
}
