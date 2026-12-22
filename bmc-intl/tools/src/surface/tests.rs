// Copyright (C) 2026  Braiins Forge s.r.o.
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU General Public License for more details.
//
// You should have received a copy of the GNU General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.
//
// Braiins Systems s.r.o. and Braiins Forge s.r.o. each reserve the right
// to grant any party a license to this program, or any part thereof,
// under any terms, and such a grant shall be considered distinct from
// the grant above.

use std::collections::BTreeSet;

use bmc_intl::packs::{profile_root, pseudo_root};
use bmc_intl_pattern::MAX_PATTERN_BYTES_SENT;
use bmc_widget_manifest::ManifestText;

use super::discovery::{
    Dependency, Found, Package, Target, found_in, host_crates, host_surface, load_manifest,
    refuse_shared, sources_of, widget_crates, widget_pseudo_dir, widget_surface, widget_uid,
};
use super::*;

fn package(
    root: &Path,
    name: &str,
    path: &str,
    deps: &[&str],
    kind: &str,
    dep_kind: Option<&str>,
) -> Package {
    Package {
        name: name.to_owned(),
        manifest_path: root.join(path).join("Cargo.toml"),
        dependencies: deps
            .iter()
            .map(|dep| Dependency {
                name: (*dep).to_owned(),
                kind: dep_kind.map(str::to_owned),
                path: None,
            })
            .collect(),
        targets: vec![Target {
            kind: vec![kind.to_owned()],
        }],
    }
}

/// A library at `path` under `root`, depending on `deps` by path, each `(path, kind)`.
fn member(root: &Path, path: &str, deps: &[(&str, Option<&str>)]) -> Package {
    Package {
        name: path.to_owned(),
        manifest_path: root.join(path).join("Cargo.toml"),
        dependencies: deps
            .iter()
            .map(|(dep, kind)| Dependency {
                name: (*dep).to_owned(),
                kind: kind.map(str::to_owned),
                path: Some(root.join(dep)),
            })
            .collect(),
        targets: vec![Target {
            kind: vec!["lib".to_owned()],
        }],
    }
}

/// A widget found at `dir` under the crate `name`, its manifest naming `uid`.
fn found(dir: &str, name: &str, uid: &str) -> Found {
    Found {
        dir: dir.into(),
        uid: uid.to_owned(),
        surface: Surface {
            name: name.to_owned(),
            ..probe_surface(Path::new("/widgets"), "src/**/*.rs")
        },
    }
}

#[test]
fn two_widgets_under_one_crate_name_are_refused_by_their_directories() {
    let refused = refuse_shared(&[
        found("widgets-wasm/probe", "probe", "uid-a"),
        found("widgets-wasm/other", "other", "uid-b"),
        found("widgets-wasm-examples/probe", "probe", "uid-c"),
    ]);
    assert_eq!(
        refused,
        Err(
            "widgets-wasm/probe and widgets-wasm-examples/probe share the crate name probe"
                .to_owned()
        )
    );
}

#[test]
fn two_widgets_under_one_uid_are_refused_by_their_directories() {
    let refused = refuse_shared(&[
        found("widgets-wasm/probe", "probe", "uid-a"),
        found("widgets-wasm-examples/copy", "copy", "uid-a"),
    ]);
    assert_eq!(
        refused,
        Err("widgets-wasm/probe and widgets-wasm-examples/copy share the uid uid-a".to_owned())
    );
}

#[test]
fn widgets_sharing_nothing_pass() {
    let passed = refuse_shared(&[
        found("widgets-wasm/probe", "probe", "uid-a"),
        found("widgets-wasm-examples/other", "other", "uid-b"),
    ]);
    assert_eq!(passed, Ok(()));
}

#[test]
fn a_widget_surface_files_where_a_device_reads_under_the_widget_limit() {
    let repo = Path::new("/repo");
    let widgets = repo.join("widgets-wasm");
    let probe = member(&widgets, "probe", &[]);
    let surface = widget_surface(repo, &probe, std::slice::from_ref(&probe), "uid-a");
    assert_eq!(
        surface.pseudo_file,
        pseudo_root(repo).join("en-XA/widgets/probe.uid-a.json")
    );
    assert_eq!(
        surface.translators,
        Translators::Dir(widgets.join("probe/lang")),
        "the directory `intl_handle!()` embeds"
    );
    assert_eq!(surface.max_english_bytes, MAX_PATTERN_BYTES_SENT);
}

#[test]
fn a_pack_calls_for_a_shipped_widgets_file_and_not_for_an_examples() {
    let repo = Path::new("/repo");
    let ships_beside = |workspace: &str| {
        let probe = member(&repo.join(workspace), "probe", &[]);
        widget_surface(repo, &probe, std::slice::from_ref(&probe), "uid-a").ships_beside
    };
    assert_eq!(ships_beside("widgets-wasm"), Some(profile_root(repo)));
    assert_eq!(ships_beside("widgets-wasm-examples"), None);
}

#[test]
fn a_pseudo_locale_file_no_widget_files_is_stray_to_a_run_over_every_widget() {
    let dir = tempfile::tempdir().expect("BUG: a temporary directory");
    let repo = dir.path();
    let probe = member(&repo.join("widgets-wasm"), "probe", &[]);
    let surfaces = [widget_surface(
        repo,
        &probe,
        std::slice::from_ref(&probe),
        "uid-a",
    )];
    let stray = widget_pseudo_dir(repo).join("uid-gone.json");
    for file in [
        &surfaces[0].pseudo_file,
        &stray,
        &widget_pseudo_dir(repo).join("README.md"),
    ] {
        crate::translator::write_json(file, &crate::translator::Entries::new())
            .expect("BUG: a writable temporary directory");
    }
    let found = |names: &[SurfaceName]| {
        stray_widget_pseudo_files(names, repo, &surfaces).expect("BUG: a listable directory")
    };
    assert_eq!(found(&[SurfaceName::Widgets]), std::slice::from_ref(&stray));
    assert_eq!(found(&[]), [stray], "no names is every surface");
    assert_eq!(
        found(&[SurfaceName::Host]),
        Vec::<PathBuf>::new(),
        "a run without the widgets cannot tell"
    );
}

#[test]
fn a_packs_widget_file_is_unchecked_to_a_run_over_the_widgets() {
    let dir = tempfile::tempdir().expect("BUG: a temporary directory");
    let repo = dir.path();
    let file = profile_root(repo).join("zh/widgets/probe.uid-a.json");
    crate::translator::write_json(&file, &crate::translator::Entries::new())
        .expect("BUG: a writable temporary directory");
    std::fs::write(profile_root(repo).join("README.md"), "")
        .expect("BUG: a writable temporary directory");
    let found = |names: &[SurfaceName]| {
        unchecked_pack_widget_files(names, repo).expect("BUG: listable directories")
    };
    assert_eq!(found(&[SurfaceName::Widgets]), std::slice::from_ref(&file));
    assert_eq!(found(&[]), [file], "no names is every surface");
    assert_eq!(found(&[SurfaceName::Host]), Vec::<PathBuf>::new());
}

#[test]
fn a_directory_named_by_a_roundabout_path_is_its_checkouts_toplevel() {
    let dir = tempfile::tempdir().expect("BUG: a temporary directory");
    let root = dir.path();
    let init = git(root, &["init", "-q"]).expect("BUG: git on PATH");
    assert!(init.status.success(), "git init in a temporary directory");
    std::fs::create_dir(root.join("sub")).expect("BUG: a writable temporary directory");
    assert_eq!(
        repo_root(&root.join("sub/../sub")),
        std::fs::canonicalize(root).expect("BUG: the directory exists"),
        "the root cargo names packages under"
    );
}

#[test]
fn only_a_member_with_a_manifest_beside_it_is_a_widget() {
    let dir = tempfile::tempdir().expect("BUG: a temporary directory");
    let repo = dir.path();
    let workspace = repo.join("widgets-wasm");
    let members = [
        member(&workspace, "", &[]),
        member(&workspace, "probe", &[("lib/data", None)]),
        member(&workspace, "lib/data", &[]),
    ];
    let uid = "550e8400-e29b-41d4-a716-446655440000";
    write_manifest(&workspace.join("probe"), uid);
    let found: Vec<(PathBuf, String)> = found_in(repo, &members)
        .expect("BUG: the fixture manifest loads")
        .into_iter()
        .map(|widget| (widget.dir, widget.uid))
        .collect();
    assert_eq!(
        found,
        [(PathBuf::from("widgets-wasm/probe"), uid.to_owned())],
        "the workspace's root package and a library are no widgets"
    );
}

#[test]
fn a_widget_found_has_its_manifests_texts_for_messages() {
    let dir = tempfile::tempdir().expect("BUG: a temporary directory");
    let repo = dir.path();
    let probe = member(&repo.join("widgets-wasm"), "probe", &[]);
    write_manifest(probe.dir(), "550e8400-e29b-41d4-a716-446655440000");
    let found =
        found_in(repo, std::slice::from_ref(&probe)).expect("BUG: the fixture manifest loads");
    let filed: BTreeSet<(&str, &str)> = found[0]
        .surface
        .manifest
        .iter()
        .map(|(id, extracted)| (&**id, &*extracted.message))
        .collect();
    let manifest =
        load_manifest(&probe.dir().join("manifest.json")).expect("BUG: the fixture manifest loads");
    let ids: Vec<String> = manifest.texts().iter().map(ManifestText::id).collect();
    assert_eq!(
        filed,
        BTreeSet::from([(&*ids[0], "Probe"), (&*ids[1], "The probe''s fixture")]),
        "plain text is filed as a pattern that says it"
    );
}

#[test]
fn a_widget_uid_is_filed_in_canonical_form() {
    let uid = "550e8400-e29b-41d4-a716-446655440000";
    let dir = tempfile::tempdir().expect("BUG: a temporary directory");
    let manifest = load_manifest(&write_manifest(dir.path(), &uid.to_uppercase()))
        .expect("BUG: the fixture manifest loads");
    assert_eq!(
        widget_uid(&manifest),
        uid,
        "a device looks the uid up in lowercase only"
    );
}

/// A manifest the loader accepts, naming `uid`, written into `dir`.
fn write_manifest(dir: &Path, uid: &str) -> PathBuf {
    let manifest = serde_json::json!({
        "uid": uid,
        "version": "0.1.0",
        "name": "Probe",
        "description": "The probe's fixture",
        "binary": "bin/probe",
        "supported_viewports": [{
            "type": "rectangular",
            "min_width": 317,
            "max_width": 317,
            "min_height": 238,
            "max_height": 238,
            "min_dpi": 1,
            "max_dpi": 1,
        }],
    });
    std::fs::create_dir_all(dir).expect("BUG: a writable temporary directory");
    let path = dir.join("manifest.json");
    std::fs::write(&path, manifest.to_string()).expect("BUG: a writable temporary directory");
    path
}

/// A cargo workspace at `repo/workspace` whose one member is the widget `name`.
fn write_widget_workspace(repo: &Path, workspace: &str, name: &str, uid: &str) {
    let root = repo.join(workspace);
    let widget = root.join(name);
    std::fs::create_dir_all(widget.join("src")).expect("BUG: a writable temporary directory");
    let files = [
        (
            root.join("Cargo.toml"),
            indoc::formatdoc! {r#"
                [workspace]
                members = ["{name}"]
                resolver = "2"
            "#},
        ),
        (
            widget.join("Cargo.toml"),
            indoc::formatdoc! {r#"
                [package]
                name = "{name}"
                version = "0.1.0"
                edition = "2021"
            "#},
        ),
        (widget.join("src/lib.rs"), String::new()),
    ];
    for (path, text) in files {
        std::fs::write(path, text).expect("BUG: a writable temporary directory");
    }
    write_manifest(&widget, uid);
}

#[test]
fn only_the_shipped_selection_leaves_the_example_widgets_out() {
    let dir = tempfile::tempdir().expect("BUG: a temporary directory");
    let repo = dir.path();
    write_widget_workspace(
        repo,
        "widgets-wasm",
        "shipped",
        "550e8400-e29b-41d4-a716-446655440000",
    );
    write_widget_workspace(
        repo,
        "widgets-wasm-examples",
        "example",
        "550e8400-e29b-41d4-a716-446655440001",
    );
    let names = |surfaces: Vec<Surface>| -> Vec<String> {
        surfaces.into_iter().map(|surface| surface.name).collect()
    };
    let widgets = [SurfaceName::Widgets];

    assert_eq!(
        names(select(&widgets, repo).expect("BUG: the fixture workspaces load")),
        ["example", "shipped"]
    );
    assert_eq!(
        names(select_shipped(&widgets, repo).expect("BUG: the fixture workspaces load")),
        ["shipped"]
    );
}

#[test]
fn a_widget_takes_the_sources_of_the_members_it_depends_on_through_any_other() {
    let root = Path::new("/widgets");
    let members = [
        member(
            root,
            "probe",
            &[
                ("lib/a", None),
                ("lib/fixture", Some("dev")),
                ("../sdk", None),
            ],
        ),
        member(root, "lib/a", &[("lib/b", None)]),
        member(root, "lib/b", &[("lib/a", None)]),
        member(root, "lib/fixture", &[]),
        member(root, "other", &[]),
    ];
    assert_eq!(
        sources_of(&widget_crates(&members[0], &members)),
        [
            "/widgets/lib/a/src/**/*.rs",
            "/widgets/lib/b/src/**/*.rs",
            "/widgets/probe/src/**/*.rs"
        ],
        "a test-only member, a member it does not use and a crate outside are left out"
    );
}

#[test]
fn a_widget_surface_skips_the_tests_of_each_crate_it_reads_and_nothing_above() {
    let root = Path::new("/tests/widgets");
    let members = [
        member(root, "probe", &[("lib/a", None)]),
        member(root, "lib/a", &[]),
    ];
    let mut ignore = widget_surface(root, &members[0], &members, "uid").ignore;
    ignore.sort();
    assert_eq!(
        ignore,
        [
            "/tests/widgets/lib/a/src/**/tests.rs",
            "/tests/widgets/lib/a/src/**/tests/**",
            "/tests/widgets/probe/src/**/tests.rs",
            "/tests/widgets/probe/src/**/tests/**",
        ]
    );
}

#[test]
fn the_web_surface_is_its_fix_commands_name() {
    let surfaces =
        select(&[SurfaceName::Web], Path::new("/repo")).expect("BUG: the web reads no cargo");
    let [web] = &surfaces[..] else {
        panic!("only the surface named: {surfaces:?}");
    };
    assert_eq!(web.fix_command, "just intl::extract web");
}

#[test]
fn each_pack_with_the_surfaces_file_is_one_language() {
    let dir = tempfile::tempdir().expect("BUG: a temporary directory");
    let root = dir.path();
    for file in [
        probe_translator_file(root, "zh"),
        probe_translator_file(root, "cs"),
        root.join("packs/de/web.json"),
    ] {
        crate::translator::write_json(&file, &crate::translator::Entries::new())
            .expect("BUG: a writable temporary directory");
    }
    let surface = probe_surface(root, "src/**/*.rs");
    let files = surface
        .translators
        .judged()
        .expect("BUG: a listable directory")
        .files;
    let languages: Vec<String> = files
        .iter()
        .map(|file| surface.translators.language_of(file))
        .collect();
    assert_eq!(
        languages,
        ["cs", "zh"],
        "a pack without the surface's file is skipped"
    );
}

#[test]
fn each_json_file_in_a_translators_directory_is_one_language() {
    let dir = tempfile::tempdir().expect("BUG: a temporary directory");
    let lang = dir.path().join("lang");
    std::fs::create_dir_all(&lang).expect("BUG: a writable temporary directory");
    for name in ["zh.json", "cs.json", "README.md"] {
        std::fs::write(lang.join(name), "{}").expect("BUG: a writable temporary directory");
    }
    let translators = Translators::Dir(lang.clone());
    let languages: Vec<String> = translators
        .judged()
        .expect("BUG: a listable directory")
        .files
        .iter()
        .map(|file| translators.language_of(file))
        .collect();
    assert_eq!(languages, ["cs", "zh"], "a file other than JSON is skipped");
    assert_eq!(translators.file("zh-SG"), lang.join("zh-SG.json"));
}

#[test]
fn a_regional_pack_layers_over_each_step_of_its_fallback_chain() {
    assert_eq!(parents_of("es-MX"), ["es-419", "es"]);
}

#[test]
fn a_base_language_layers_over_nothing() {
    assert_eq!(parents_of("zh"), Vec::<String>::new());
}

#[test]
fn a_pack_naming_no_language_layers_over_nothing() {
    for name in ["und", "UND", "und-x-foo", "und-u-ca-buddhist", "und-fonipa"] {
        assert_eq!(parents_of(name), Vec::<String>::new(), "{name}");
    }
}

#[test]
fn no_pack_layers_over_english() {
    assert_eq!(
        parents_of("en-GB"),
        ["en-001"],
        "English is the source, not a pack"
    );
}

#[test]
fn a_packs_directory_that_cannot_be_listed_is_named() {
    let dir = tempfile::tempdir().expect("BUG: a temporary directory");
    let packs = dir.path().join("packs");
    std::fs::write(&packs, "").expect("BUG: a writable temporary directory");
    let refused = probe_surface(dir.path(), "src/**/*.rs")
        .translators
        .judged();
    assert!(
        refused.as_ref().is_err_and(|error| error.contains("packs")),
        "{refused:?}"
    );
}

#[test]
fn the_host_sources_are_the_crates_that_can_declare_copy() {
    let root = Path::new("/repo");
    let packages = [
        package(
            root,
            "bmc-field-schema",
            "bmc-field-schema",
            &["anyhow", "bmc-intl-message"],
            "lib",
            None,
        ),
        package(root, "bmc", "bmc", &["bmc-intl"], "lib", None),
        package(
            root,
            "bmc-overlay-probe",
            "system-overlays/bmc-overlay-probe",
            &["bmc-intl"],
            "lib",
            None,
        ),
        package(
            root,
            "bmc-render-macros",
            "bmc-render/macros",
            &["bmc-intl"],
            "proc-macro",
            None,
        ),
        package(
            root,
            "bmc-intl",
            "bmc-intl/core",
            &["bmc-intl-message"],
            "lib",
            None,
        ),
        package(
            root,
            env!("CARGO_PKG_NAME"),
            "bmc-intl/tools",
            &["bmc-intl-message"],
            "bin",
            None,
        ),
        package(root, "bmc-audio", "bmc-audio", &["anyhow"], "lib", None),
        package(
            root,
            "bmc-scheduler",
            "bmc-scheduler",
            &["bmc-intl"],
            "lib",
            Some("dev"),
        ),
    ];
    assert_eq!(
        sources_of(&host_crates(&packages)),
        [
            "/repo/bmc-field-schema/src/**/*.rs",
            "/repo/bmc/src/**/*.rs",
            "/repo/system-overlays/bmc-overlay-probe/src/**/*.rs",
        ]
    );
}

#[test]
fn the_host_surface_skips_the_tests_of_each_crate_it_reads_and_nothing_above() {
    let root = Path::new("/tests/repo");
    let packages = [
        package(root, "bmc", "bmc", &["bmc-intl"], "lib", None),
        package(root, "bmc-audio", "bmc-audio", &["anyhow"], "lib", None),
    ];
    assert_eq!(
        host_surface(root, &packages).ignore,
        [
            "/tests/repo/bmc/src/**/tests.rs",
            "/tests/repo/bmc/src/**/tests/**"
        ]
    );
}
