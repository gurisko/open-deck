use std::path::{Path, PathBuf};

use super::*;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";
const SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"/>"#;

/// A built package root with `contents` at `relative`.
fn package_with(relative: &str, contents: &[u8]) -> tempfile::TempDir {
    let root = tempfile::tempdir().expect("BUG: create a temporary directory");
    let path = root.path().join(relative);
    std::fs::create_dir_all(path.parent().expect("BUG: a file has a parent"))
        .expect("BUG: create the fixture's directories");
    std::fs::write(&path, contents).expect("BUG: write the fixture icon");
    root
}

const ICON: &str = "lib/bmc-widgets/nameday/assets/icon.svg";

#[test]
fn an_svg_icon_inside_the_package_is_read() {
    let root = package_with(ICON, SVG);
    let icon = read(root.path(), Path::new(ICON)).expect("BUG: a valid icon");
    assert_eq!(
        icon,
        Icon {
            bytes: SVG.to_vec(),
            extension: "svg"
        }
    );
}

#[test]
fn a_png_icon_with_png_magic_is_read() {
    let relative = "lib/bmc-widgets/nameday/assets/icon.PNG";
    let root = package_with(relative, PNG);
    assert_eq!(
        read(root.path(), Path::new(relative)).map(|icon| icon.extension),
        Ok("png")
    );
}

#[test]
fn an_svg_after_an_xml_prolog_and_a_comment_is_read() {
    let root = package_with(
        ICON,
        b"\xef\xbb\xbf<?xml version=\"1.0\"?>\n<!-- drawn by hand -->\n<!DOCTYPE svg>\n<svg/>",
    );
    assert!(read(root.path(), Path::new(ICON)).is_ok());
}

#[test]
fn an_absolute_icon_path_is_refused() {
    let root = package_with(ICON, SVG);
    let absolute = root.path().join(ICON);
    assert_eq!(
        read(root.path(), &absolute),
        Err(IconError::NotRelative(absolute.clone()))
    );
}

#[test]
fn an_icon_path_that_climbs_out_is_refused() {
    let root = package_with(ICON, SVG);
    let climbing =
        PathBuf::from("lib/bmc-widgets/nameday/../../../lib/bmc-widgets/nameday/assets/icon.svg");
    assert_eq!(
        read(root.path(), &climbing),
        Err(IconError::NotRelative(climbing.clone()))
    );
}

#[test]
fn a_symlinked_icon_is_refused() {
    let root = package_with("secret/key.svg", SVG);
    let link = root.path().join(ICON);
    std::fs::create_dir_all(link.parent().expect("BUG: a file has a parent"))
        .expect("BUG: create the fixture's directories");
    std::os::unix::fs::symlink(root.path().join("secret/key.svg"), &link)
        .expect("BUG: create the fixture symlink");
    assert_eq!(
        read(root.path(), Path::new(ICON)),
        Err(IconError::Symlink(link))
    );
}

#[test]
fn an_icon_under_a_symlinked_folder_is_refused() {
    let root = package_with("elsewhere/icon.svg", SVG);
    let assets = root.path().join("lib/bmc-widgets/nameday/assets");
    std::fs::create_dir_all(assets.parent().expect("BUG: a folder has a parent"))
        .expect("BUG: create the fixture's directories");
    std::os::unix::fs::symlink(root.path().join("elsewhere"), &assets)
        .expect("BUG: create the fixture symlink");
    assert_eq!(
        read(root.path(), Path::new(ICON)),
        Err(IconError::Symlink(assets))
    );
}

#[test]
fn an_icon_that_is_a_folder_is_refused() {
    let root = tempfile::tempdir().expect("BUG: create a temporary directory");
    std::fs::create_dir_all(root.path().join(ICON)).expect("BUG: create the fixture folder");
    assert_eq!(
        read(root.path(), Path::new(ICON)),
        Err(IconError::NotFile(root.path().join(ICON)))
    );
}

#[test]
fn an_oversize_icon_is_refused() {
    let mut big = SVG.to_vec();
    big.resize(
        usize::try_from(MAX_ICON_BYTES).expect("BUG: the cap fits a usize") + 1,
        b' ',
    );
    let root = package_with(ICON, &big);
    assert!(matches!(
        read(root.path(), Path::new(ICON)),
        Err(IconError::TooLarge { .. })
    ));
}

#[test]
fn an_icon_whose_bytes_disagree_with_its_extension_is_refused() {
    let relative = "lib/bmc-widgets/nameday/assets/icon.png";
    let root = package_with(relative, SVG);
    assert_eq!(
        read(root.path(), Path::new(relative)),
        Err(IconError::Content {
            path: PathBuf::from(relative),
            extension: "png"
        })
    );
}

#[test]
fn an_html_page_named_svg_is_refused() {
    let root = package_with(ICON, b"<html><script>alert(1)</script></html>");
    assert!(matches!(
        read(root.path(), Path::new(ICON)),
        Err(IconError::Content { .. })
    ));
}

#[test]
fn an_icon_with_another_extension_is_refused() {
    let relative = "lib/bmc-widgets/nameday/assets/icon.html";
    let root = package_with(relative, SVG);
    assert_eq!(
        read(root.path(), Path::new(relative)),
        Err(IconError::Extension(PathBuf::from(relative)))
    );
}

#[test]
fn jpeg_and_webp_magic_are_recognised() {
    for (name, bytes, extension) in [
        ("icon.jpeg", &b"\xff\xd8\xff\xe0\0\x10JFIF"[..], "jpg"),
        ("icon.webp", &b"RIFF\x10\0\0\0WEBPVP8 "[..], "webp"),
    ] {
        let relative = format!("lib/bmc-widgets/nameday/assets/{name}");
        let root = package_with(&relative, bytes);
        assert_eq!(
            read(root.path(), Path::new(&relative)).map(|icon| icon.extension),
            Ok(extension),
            "{name}"
        );
    }
}
