//! Default black-square PNG cover generator and external custom PNG validator
//! (`PROP-087#WIRE-PNG`).
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-087#WIRE-PNG");

use std::io::Cursor;

use super::envelope::{PNG_SIGNATURE, VBSP_CHUNK_TYPE};
use super::font::{GLYPH_ADVANCE, GLYPH_H, GLYPH_W, glyph};
use super::{MAX_COVER_HEIGHT, MAX_COVER_WIDTH, MAX_PART_PNG_BYTES, SpotWireError};

pub const DEFAULT_COVER_SIZE: u32 = 512;
const MARGIN_PX: usize = 32;

/// Cover presentation for one Spot PNG publication.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoverSpec {
    /// Black square with centered `META`.
    Meta,
    /// Black square with centered `name` on line 1 and `version` on line 2 (no 3rd line wrap).
    Package { name: String, version: String },
    /// External custom PNG bytes (validated, never stored inside package archive).
    CustomPng(Vec<u8>),
}

pub(crate) fn build_cover_png(spec: &CoverSpec) -> Result<Vec<u8>, SpotWireError> {
    match spec {
        CoverSpec::Meta => render_default_cover(&["META"]),
        CoverSpec::Package { name, version } => {
            render_default_cover(&[name.as_str(), version.as_str()])
        }
        CoverSpec::CustomPng(bytes) => {
            validate_custom_png(bytes)?;
            Ok(bytes.clone())
        }
    }
}

/// Validate an external custom PNG cover before embedding a `vbSp` payload.
pub fn validate_custom_png(bytes: &[u8]) -> Result<(u32, u32), SpotWireError> {
    if bytes.len() > MAX_PART_PNG_BYTES {
        return Err(SpotWireError::CoverLimitExceeded);
    }
    if bytes.len() < 8 || bytes[..8] != PNG_SIGNATURE {
        return Err(SpotWireError::InvalidPng(
            "custom cover lacks PNG signature",
        ));
    }
    // Reject if custom PNG already embeds a Spot chunk.
    let mut pos = 8usize;
    while pos + 12 <= bytes.len() {
        let len = usize::try_from(u32::from_be_bytes([
            bytes[pos],
            bytes[pos + 1],
            bytes[pos + 2],
            bytes[pos + 3],
        ]))
        .map_err(|_| SpotWireError::InvalidPng("custom cover chunk overflow"))?;
        let chunk_type: [u8; 4] = [
            bytes[pos + 4],
            bytes[pos + 5],
            bytes[pos + 6],
            bytes[pos + 7],
        ];
        if chunk_type == VBSP_CHUNK_TYPE {
            return Err(SpotWireError::DuplicatePayloadChunk);
        }
        let next = pos
            .checked_add(12)
            .and_then(|v| v.checked_add(len))
            .ok_or(SpotWireError::InvalidPng("custom cover offset overflow"))?;
        if next > bytes.len() {
            return Err(SpotWireError::InvalidPng("custom cover truncated"));
        }
        if chunk_type == *b"IEND" {
            if len != 0 || next != bytes.len() {
                return Err(SpotWireError::InvalidPng("custom cover has trailing bytes"));
            }
            break;
        }
        pos = next;
    }

    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_limits(png::Limits {
        bytes: 64 * 1024 * 1024,
    });
    let mut reader = decoder
        .read_info()
        .map_err(|_| SpotWireError::InvalidPng("custom cover failed PNG decode"))?;
    let info = reader.info();
    let width = info.width;
    let height = info.height;
    if width == 0 || height == 0 || width > MAX_COVER_WIDTH || height > MAX_COVER_HEIGHT {
        return Err(SpotWireError::CoverLimitExceeded);
    }
    let buf_size = reader
        .output_buffer_size()
        .ok_or(SpotWireError::CoverLimitExceeded)?;
    if buf_size > 64 * 1024 * 1024 {
        return Err(SpotWireError::CoverLimitExceeded);
    }
    let mut img_buf = vec![0u8; buf_size];
    reader
        .next_frame(&mut img_buf)
        .map_err(|_| SpotWireError::InvalidPng("custom cover frame decode failed"))?;
    Ok((width, height))
}

/// Render a `512x512` black-square RGB PNG with 1 or 2 centered non-wrapping text lines.
pub fn render_default_cover(lines: &[&str]) -> Result<Vec<u8>, SpotWireError> {
    let size = DEFAULT_COVER_SIZE as usize;
    let inner_w = size - 2 * MARGIN_PX;
    let mut pixels = vec![0u8; size * size * 3];

    let sanitized: Vec<String> = lines
        .iter()
        .take(2)
        .map(|line| fit_single_line(line.trim(), inner_w))
        .collect();

    if sanitized.len() == 1 {
        let text = &sanitized[0];
        let scale = choose_scale(text.chars().count(), inner_w, 12);
        let top = (size.saturating_sub(GLYPH_H * scale)) / 2;
        draw_centered_line(&mut pixels, size, text, scale, top);
    } else if sanitized.len() == 2 {
        let scale1 = choose_scale(sanitized[0].chars().count(), inner_w, 8);
        let scale2 = choose_scale(sanitized[1].chars().count(), inner_w, 6);
        let h1 = GLYPH_H * scale1;
        let h2 = GLYPH_H * scale2;
        let gap = 28usize;
        let block_h = h1 + gap + h2;
        let top1 = (size.saturating_sub(block_h)) / 2;
        let top2 = top1 + h1 + gap;
        draw_centered_line(&mut pixels, size, &sanitized[0], scale1, top1);
        draw_centered_line(&mut pixels, size, &sanitized[1], scale2, top2);
    }

    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, DEFAULT_COVER_SIZE, DEFAULT_COVER_SIZE);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder
            .write_header()
            .map_err(|_| SpotWireError::InvalidPng("failed to encode PNG header"))?;
        writer
            .write_image_data(&pixels)
            .map_err(|_| SpotWireError::InvalidPng("failed to encode PNG image data"))?;
    }
    Ok(out)
}

fn line_width_px(char_count: usize, scale: usize) -> usize {
    if char_count == 0 {
        0
    } else {
        (char_count * GLYPH_ADVANCE - 1) * scale
    }
}

fn choose_scale(char_count: usize, max_w: usize, max_scale: usize) -> usize {
    if char_count == 0 {
        return 1;
    }
    let units = char_count * GLYPH_ADVANCE - 1;
    (max_w / units).clamp(1, max_scale)
}

fn fit_single_line(raw: &str, max_w: usize) -> String {
    let single: String = raw
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let max_chars = (max_w + 1) / GLYPH_ADVANCE;
    let chars: Vec<char> = single.chars().collect();
    if chars.len() <= max_chars || max_chars <= 3 {
        return single;
    }
    let keep = max_chars - 3;
    let mut clipped: String = chars.into_iter().take(keep).collect();
    clipped.push_str("...");
    clipped
}

fn draw_centered_line(pixels: &mut [u8], size: usize, text: &str, scale: usize, top: usize) {
    let count = text.chars().count();
    let w = line_width_px(count, scale);
    let left = (size.saturating_sub(w)) / 2;
    for (ci, ch) in text.chars().enumerate() {
        let bitmap = glyph(ch);
        let gx = left + ci * GLYPH_ADVANCE * scale;
        for (ry, row_bits) in bitmap.iter().enumerate() {
            for rx in 0..GLYPH_W {
                if (row_bits >> (GLYPH_W - 1 - rx)) & 1 == 0 {
                    continue;
                }
                for dy in 0..scale {
                    for dx in 0..scale {
                        let px = gx + rx * scale + dx;
                        let py = top + ry * scale + dy;
                        if px < size && py < size {
                            let idx = (py * size + px) * 3;
                            pixels[idx] = 255;
                            pixels[idx + 1] = 255;
                            pixels[idx + 2] = 255;
                        }
                    }
                }
            }
        }
    }
}
