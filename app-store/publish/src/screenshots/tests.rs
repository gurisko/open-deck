use super::*;

fn png(width: u32, height: u32) -> Vec<u8> {
    let image = image::RgbaImage::from_fn(width, height, |x, y| {
        let low_byte = |value: u32| u8::try_from(value & 0xff).expect("BUG: masked to a byte");
        image::Rgba([low_byte(x), low_byte(y), 128, 255])
    });
    let mut bytes = Vec::new();
    image
        .write_to(
            &mut std::io::Cursor::new(&mut bytes),
            image::ImageFormat::Png,
        )
        .expect("BUG: encode a test image");
    bytes
}

fn dimensions(path: &Path) -> (u32, u32) {
    image::image_dimensions(path).expect("BUG: a published image decodes")
}

#[test]
fn publishes_the_full_shot_byte_for_byte_under_its_hash() {
    use sha2::Digest as _;

    let out = tempfile::tempdir().expect("BUG: create a temporary directory");
    let shot = png(1280, 480);
    let files = publish(&shot, out.path()).expect("BUG: a screen-sized PNG publishes");
    assert_eq!(
        files.full,
        format!("{}.png", hex::encode(sha2::Sha256::digest(&shot)))
    );
    assert_eq!(
        std::fs::read(out.path().join(&files.full)).expect("BUG: the full shot was written"),
        shot
    );
}

#[test]
fn writes_a_quarter_size_card() {
    let out = tempfile::tempdir().expect("BUG: create a temporary directory");
    let files = publish(&png(1280, 480), out.path()).expect("BUG: a screen-sized PNG publishes");
    assert_eq!(dimensions(&out.path().join(&files.card)), CARD_SIZE);
}

#[test]
fn the_card_is_named_by_its_own_content() {
    let out = tempfile::tempdir().expect("BUG: create a temporary directory");
    let files = publish(&png(1280, 480), out.path()).expect("BUG: a screen-sized PNG publishes");
    let card = std::fs::read(out.path().join(&files.card)).expect("BUG: the card was written");
    let again = write_content_named(&card, "png", out.path()).expect("BUG: write the card again");
    assert_eq!(files.card, again);
}

#[test]
fn refuses_a_shot_of_another_size() {
    let out = tempfile::tempdir().expect("BUG: create a temporary directory");
    let err = publish(&png(1280, 560), out.path()).expect_err("BUG: a 1280×560 shot is refused");
    assert!(
        matches!(
            err.downcast_ref::<ScreenshotError>(),
            Some(ScreenshotError::Size {
                width: 1280,
                height: 560
            })
        ),
        "expected a size refusal, got {err:?}"
    );
}

#[test]
fn refuses_bytes_that_are_not_a_png() {
    let out = tempfile::tempdir().expect("BUG: create a temporary directory");
    let err = publish(b"GIF89a", out.path()).expect_err("BUG: a non-PNG is refused");
    assert!(matches!(
        err.downcast_ref::<ScreenshotError>(),
        Some(ScreenshotError::NotPng(_))
    ));
}
