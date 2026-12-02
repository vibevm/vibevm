//! Bounded cover decoding: validate dimensions before allocating pixels. Preserve valid PNG bytes.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-087#WIRE-PNG");
use super::{PNG_SIGNATURE, SpotWireError, validate_custom_png};
use image::{DynamicImage, ImageFormat, ImageReader, Limits, codecs::jpeg::JpegEncoder};
use std::{
    io::{Cursor, Read},
    path::Path,
};
const MAX_INPUT: usize = 8 * 1024 * 1024;
pub const MAX_THUMB: usize = 200 * 1024;
fn invalid() -> SpotWireError {
    SpotWireError::InvalidPayload(
        "invalid or unsupported cover image (PNG, JPEG, BMP or TIFF required)",
    )
}
pub fn read_cover_image(path: &Path) -> Result<Vec<u8>, SpotWireError> {
    let file = std::fs::File::open(path)?;
    if !file.metadata()?.is_file() {
        return Err(invalid());
    }
    let mut b = Vec::new();
    file.take((MAX_INPUT + 1) as u64).read_to_end(&mut b)?;
    if b.len() > MAX_INPUT {
        return Err(SpotWireError::CoverLimitExceeded);
    }
    Ok(b)
}
fn decode(b: &[u8]) -> Result<DynamicImage, SpotWireError> {
    if b.len() > MAX_INPUT {
        return Err(SpotWireError::CoverLimitExceeded);
    }
    let format = image::guess_format(b).map_err(|_| invalid())?;
    if !matches!(
        format,
        ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::Bmp | ImageFormat::Tiff
    ) {
        return Err(invalid());
    }
    let reader = || ImageReader::with_format(Cursor::new(b), format);
    let (w, h) = reader().into_dimensions().map_err(|_| invalid())?;
    let limit = if format == ImageFormat::Png {
        super::MAX_COVER_WIDTH
    } else {
        2048
    };
    if w == 0 || h == 0 || w > limit || h > limit {
        return Err(SpotWireError::CoverLimitExceeded);
    }
    let mut r = reader();
    let mut limits = Limits::default();
    limits.max_image_width = Some(limit);
    limits.max_image_height = Some(limit);
    limits.max_alloc = Some(128 * 1024 * 1024);
    r.limits(limits);
    r.decode().map_err(|_| invalid())
}
pub fn normalize_cover_to_png(b: &[u8]) -> Result<Vec<u8>, SpotWireError> {
    let image = decode(b)?;
    if b.starts_with(&PNG_SIGNATURE) {
        validate_custom_png(b)?;
        return Ok(b.to_vec());
    }
    let mut dst = Cursor::new(Vec::new());
    image
        .write_to(&mut dst, ImageFormat::Png)
        .map_err(|_| invalid())?;
    let png = dst.into_inner();
    validate_custom_png(&png)?;
    Ok(png)
}
pub fn make_telegram_thumbnail_jpeg(b: &[u8]) -> Result<Vec<u8>, SpotWireError> {
    let image = decode(b)?;
    let small = if image.width() > 320 || image.height() > 320 {
        image.thumbnail(320, 320)
    } else {
        image
    };
    let rgb = small.to_rgb8();
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, 80)
        .encode_image(&rgb)
        .map_err(|_| invalid())?;
    if out.len() > MAX_THUMB {
        return Err(SpotWireError::CoverLimitExceeded);
    }
    Ok(out)
}
