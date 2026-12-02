//! Bounded decoding for local and cached image previews.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-087#WIRE-PNG");
use super::{MAX_PART_PNG_BYTES, SpotWireError};
use image::{ImageFormat, ImageReader, imageops::FilterType};
use std::io::{Cursor, Read};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewRgba {
    pub width: u32,
    pub height: u32,
    pub orig_width: u32,
    pub orig_height: u32,
    pub format: &'static str,
    pub pixels: Vec<u8>,
}

/// Read only regular files, bounded before and during the read.
pub(crate) fn read_preview_file(path: &Path) -> Result<Vec<u8>, SpotWireError> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NONBLOCK);
    }
    let file = options
        .open(path)
        .map_err(|_| SpotWireError::InvalidPng("cannot open preview"))?;
    let metadata = file
        .metadata()
        .map_err(|_| SpotWireError::InvalidPng("cannot stat preview"))?;
    if !metadata.is_file() || metadata.len() > MAX_PART_PNG_BYTES as u64 {
        return Err(SpotWireError::CoverLimitExceeded);
    }
    let mut bytes = Vec::new();
    file.take(MAX_PART_PNG_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| SpotWireError::InvalidPng("cannot read preview"))?;
    if bytes.len() > MAX_PART_PNG_BYTES {
        return Err(SpotWireError::CoverLimitExceeded);
    }
    Ok(bytes)
}

pub fn decode_preview_file(
    path: &Path,
    max_width: u32,
    max_height: u32,
) -> Result<PreviewRgba, SpotWireError> {
    decode_preview_rgba(&read_preview_file(path)?, max_width, max_height)
}

pub fn decode_preview_rgba(
    bytes: &[u8],
    max_width: u32,
    max_height: u32,
) -> Result<PreviewRgba, SpotWireError> {
    if bytes.is_empty() || bytes.len() > MAX_PART_PNG_BYTES || max_width == 0 || max_height == 0 {
        return Err(SpotWireError::CoverLimitExceeded);
    }
    let format = image::guess_format(bytes)
        .map_err(|_| SpotWireError::InvalidPng("unknown image format"))?;
    let label = match format {
        ImageFormat::Png => "PNG",
        ImageFormat::Jpeg => "JPEG",
        ImageFormat::Bmp => "BMP",
        ImageFormat::Tiff => "TIFF",
        _ => return Err(SpotWireError::InvalidPng("unsupported image format")),
    };
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(256 * 1024 * 1024);
    reader.limits(limits);
    let image = reader
        .decode()
        .map_err(|_| SpotWireError::InvalidPng("invalid or oversized preview"))?;
    let (orig_width, orig_height) = (image.width(), image.height());
    let image = if orig_width > max_width || orig_height > max_height {
        image.resize(max_width, max_height, FilterType::Triangle)
    } else {
        image
    };
    let rgba = image.to_rgba8();
    Ok(PreviewRgba {
        width: rgba.width(),
        height: rgba.height(),
        orig_width,
        orig_height,
        format: label,
        pixels: rgba.into_raw(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn decode_formats_and_limits() {
        let img = image::DynamicImage::new_rgb8(20, 10);
        for (format, label) in [(ImageFormat::Png, "PNG"), (ImageFormat::Jpeg, "JPEG")] {
            let mut out = Cursor::new(Vec::new());
            img.write_to(&mut out, format).unwrap();
            let preview = decode_preview_rgba(out.get_ref(), 10, 10).unwrap();
            assert_eq!(
                (
                    preview.width,
                    preview.height,
                    preview.orig_width,
                    preview.orig_height,
                    preview.format
                ),
                (10, 5, 20, 10, label)
            );
            assert_eq!(preview.pixels.len(), 200);
        }
        assert!(decode_preview_rgba(&[], 10, 10).is_err());
        assert!(decode_preview_rgba(&vec![0; MAX_PART_PNG_BYTES + 1], 10, 10).is_err());
        assert!(decode_preview_rgba(b"broken", 10, 10).is_err());
    }
}
