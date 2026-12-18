//! A cover as `thumbnails.set` takes it: a JPEG or a PNG of 2 MB at most.

use std::io::Cursor;
use std::path::Path;

use image::ImageEncoder;
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;

/// The most `thumbnails.set` takes.
pub const LIMIT: usize = 2 * 1024 * 1024;

/// The cover's bytes and their type, made smaller when YouTube would refuse
/// them as they are.
pub fn fit(path: &Path) -> Result<(Vec<u8>, &'static str), String> {
    let bytes = std::fs::read(path).map_err(|cause| cause.to_string())?;
    let extension = path
        .extension()
        .map(|one| one.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let kind = match extension.as_str() {
        "jpg" | "jpeg" => Some("image/jpeg"),
        "png" => Some("image/png"),
        _ => None,
    };
    if let Some(kind) = kind
        && bytes.len() <= LIMIT
    {
        return Ok((bytes, kind));
    }
    shrink(&bytes)
}

/// Draw it again as a JPEG within 1920 by 1080 - 1080 by 1920 for a tall
/// cover, a short's - at the best quality that fits.
fn shrink(bytes: &[u8]) -> Result<(Vec<u8>, &'static str), String> {
    let picture = image::load_from_memory(bytes).map_err(|cause| cause.to_string())?;
    let (width, height) = if picture.height() > picture.width() {
        (1080, 1920)
    } else {
        (1920, 1080)
    };
    let picture = if picture.width() > width || picture.height() > height {
        picture.resize(width, height, FilterType::Lanczos3)
    } else {
        picture
    };
    let pixels = picture.to_rgb8();
    for quality in [90, 80, 70, 60] {
        let mut out = Cursor::new(Vec::new());
        JpegEncoder::new_with_quality(&mut out, quality)
            .write_image(
                pixels.as_raw(),
                pixels.width(),
                pixels.height(),
                image::ExtendedColorType::Rgb8,
            )
            .map_err(|cause| cause.to_string())?;
        let out = out.into_inner();
        if out.len() <= LIMIT {
            return Ok((out, "image/jpeg"));
        }
    }
    Err("the cover cannot be made smaller than 2 MB".to_owned())
}

#[cfg(test)]
mod tests {
    use image::{ImageBuffer, Rgb};

    use super::*;

    #[test]
    fn a_small_jpeg_goes_as_it_is() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cover.JPG");
        std::fs::write(&path, b"not even decoded").unwrap();
        let (bytes, kind) = fit(&path).unwrap();
        assert_eq!(bytes, b"not even decoded");
        assert_eq!(kind, "image/jpeg");
    }

    #[test]
    fn a_webp_is_drawn_again_as_a_jpeg_and_a_tall_one_stays_tall() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cover.webp");
        let picture: ImageBuffer<Rgb<u8>, Vec<u8>> =
            ImageBuffer::from_fn(540, 960, |x, y| Rgb([(x % 255) as u8, (y % 255) as u8, 90]));
        picture.save(&path).unwrap();
        let (bytes, kind) = fit(&path).unwrap();
        assert_eq!(kind, "image/jpeg");
        let back = image::load_from_memory(&bytes).unwrap();
        assert_eq!((back.width(), back.height()), (540, 960));
    }
}
