//! Screenshots as release assets: the full 1280×480 shot and the
//! 320×120 card beside it, each named by its content's hash.

use std::path::Path;

use anyhow::Context as _;

pub const FULL_SIZE: (u32, u32) = (1280, 480);
pub const CARD_SIZE: (u32, u32) = (320, 120);

/// The asset file names one screenshot was published under.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenshotFiles {
    pub full: String,
    pub card: String,
}

#[derive(Debug, thiserror::Error)]
pub enum ScreenshotError {
    #[error("not a PNG image: {0}")]
    NotPng(String),
    #[error("is {width}×{height}, a screenshot must be {}×{}", FULL_SIZE.0, FULL_SIZE.1)]
    Size { width: u32, height: u32 },
}

/// Check that `png` is a 1280×480 PNG and write it and its card into `out_dir`.
///
/// # Errors
///
/// When the image is not a PNG of the screen's size, or a file cannot be written.
pub fn publish(png: &[u8], out_dir: &Path) -> anyhow::Result<ScreenshotFiles> {
    let image = decode(png)?;
    let card = image.resize_exact(
        CARD_SIZE.0,
        CARD_SIZE.1,
        image::imageops::FilterType::Lanczos3,
    );
    let mut card_png = Vec::new();
    card.write_to(
        &mut std::io::Cursor::new(&mut card_png),
        image::ImageFormat::Png,
    )
    .context("encoding the card image")?;
    Ok(ScreenshotFiles {
        full: write_content_named(png, "png", out_dir)?,
        card: write_content_named(&card_png, "png", out_dir)?,
    })
}

/// Decode `png`, refusing anything but a PNG of the screen's size.
///
/// # Errors
///
/// When the bytes are not a 1280×480 PNG.
pub fn decode(png: &[u8]) -> Result<image::DynamicImage, ScreenshotError> {
    let image = image::load_from_memory_with_format(png, image::ImageFormat::Png)
        .map_err(|err| ScreenshotError::NotPng(err.to_string()))?;
    if (image.width(), image.height()) != FULL_SIZE {
        return Err(ScreenshotError::Size {
            width: image.width(),
            height: image.height(),
        });
    }
    Ok(image)
}

/// Write `bytes` into `out_dir` as `<sha256>.<extension>` and return that name.
///
/// # Errors
///
/// When the file cannot be written.
pub fn write_content_named(
    bytes: &[u8],
    extension: &str,
    out_dir: &Path,
) -> anyhow::Result<String> {
    use sha2::Digest as _;

    let name = format!("{}.{extension}", hex::encode(sha2::Sha256::digest(bytes)));
    let path = out_dir.join(&name);
    std::fs::write(&path, bytes).with_context(|| format!("writing {}", path.display()))?;
    Ok(name)
}

#[cfg(test)]
mod tests;
