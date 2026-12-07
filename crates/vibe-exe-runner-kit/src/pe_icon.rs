//! Pure-Rust PE32/PE32+ `.rsrc` icon extractor and `.ico`/`.png` icon bundle builders.

use std::io::Cursor;

use image::imageops::{FilterType, resize};
use image::{DynamicImage, ImageFormat};

use crate::error::KitError;
use crate::pe::{parse_pe_layout_opt, rva_to_file_offset};

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime");

/// Win32 resource type ID for individual icon bitmaps/PNGs (`RT_ICON`).
pub const RT_ICON: u32 = 3;
/// Win32 resource type ID for icon directory groups (`RT_GROUP_ICON`).
pub const RT_GROUP_ICON: u32 = 14;
/// Standard en-US Win32 resource language ID.
pub const LANG_EN_US: u32 = 0x0409;

/// Standard multi-size icon dimensions synthesized from a source PNG.
pub const PNG_ICON_SIZES: [u32; 4] = [16, 32, 48, 256];

/// A single icon image frame inside an [`IconBundle`].
///
/// ```
/// use vibe_exe_runner_kit::IconFrame;
///
/// let frame = IconFrame {
///     width: 16,
///     height: 16,
///     color_count: 0,
///     reserved: 0,
///     planes: 1,
///     bit_count: 32,
///     data: vec![0u8; 4],
/// };
/// assert_eq!(frame.width, 16);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IconFrame {
    /// Width in pixels (`0` denotes 256).
    pub width: u8,
    /// Height in pixels (`0` denotes 256).
    pub height: u8,
    /// Palette color count (`0` for >= 8 bpp).
    pub color_count: u8,
    /// Reserved header byte (usually `0`).
    pub reserved: u8,
    /// Color planes (usually `1`).
    pub planes: u16,
    /// Bits per pixel (usually `32`).
    pub bit_count: u16,
    /// Raw `RT_ICON` image bytes (PNG or DIB).
    pub data: Vec<u8>,
}

/// Ordered collection of icon frames ready for PE `.rsrc` embedding or `.ico` serialization.
///
/// ```
/// use vibe_exe_runner_kit::icon_bundle_from_ico;
///
/// let mut ico = vec![0, 0, 1, 0, 1, 0];
/// ico.extend_from_slice(&[16, 16, 0, 0, 1, 0, 32, 0, 4, 0, 0, 0, 22, 0, 0, 0]);
/// ico.extend_from_slice(&[0x89, b'P', b'N', b'G']);
/// let bundle = icon_bundle_from_ico(&ico)?;
/// assert_eq!(bundle.frames.len(), 1);
/// assert_eq!(bundle.to_ico_bytes(), ico);
/// # Ok::<(), vibe_exe_runner_kit::KitError>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IconBundle {
    /// Individual icon frames stored in directory order.
    pub frames: Vec<IconFrame>,
}

impl IconBundle {
    /// Serialize this icon bundle into a standard `.ico` file byte buffer.
    ///
    /// ```
    /// use vibe_exe_runner_kit::{IconBundle, IconFrame, icon_bundle_from_ico};
    ///
    /// let bundle = IconBundle {
    ///     frames: vec![IconFrame {
    ///         width: 32,
    ///         height: 32,
    ///         color_count: 0,
    ///         reserved: 0,
    ///         planes: 1,
    ///         bit_count: 32,
    ///         data: vec![1, 2, 3, 4],
    ///     }],
    /// };
    /// let round_tripped = icon_bundle_from_ico(&bundle.to_ico_bytes())?;
    /// assert_eq!(round_tripped, bundle);
    /// # Ok::<(), vibe_exe_runner_kit::KitError>(())
    /// ```
    pub fn to_ico_bytes(&self) -> Vec<u8> {
        let count = u16::try_from(self.frames.len()).unwrap_or(u16::MAX);
        let dir_size = 6usize + usize::from(count) * 16;
        let data_size: usize = self
            .frames
            .iter()
            .take(usize::from(count))
            .map(|f| f.data.len())
            .sum();
        let mut out = Vec::with_capacity(dir_size + data_size);
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());

        let mut offset = u32::try_from(dir_size).unwrap_or(u32::MAX);
        for frame in self.frames.iter().take(usize::from(count)) {
            let len = u32::try_from(frame.data.len()).unwrap_or(u32::MAX);
            out.push(frame.width);
            out.push(frame.height);
            out.push(frame.color_count);
            out.push(frame.reserved);
            out.extend_from_slice(&frame.planes.to_le_bytes());
            out.extend_from_slice(&frame.bit_count.to_le_bytes());
            out.extend_from_slice(&len.to_le_bytes());
            out.extend_from_slice(&offset.to_le_bytes());
            offset = offset.saturating_add(len);
        }
        for frame in self.frames.iter().take(usize::from(count)) {
            out.extend_from_slice(&frame.data);
        }
        out
    }
}

/// Parse a Windows `.ico` file into an [`IconBundle`].
///
/// ```
/// use vibe_exe_runner_kit::icon_bundle_from_ico;
///
/// let mut ico = vec![0, 0, 1, 0, 1, 0];
/// ico.extend_from_slice(&[16, 16, 0, 0, 1, 0, 32, 0, 4, 0, 0, 0, 22, 0, 0, 0]);
/// ico.extend_from_slice(&[1, 2, 3, 4]);
/// let bundle = icon_bundle_from_ico(&ico)?;
/// assert_eq!(bundle.frames[0].data, vec![1, 2, 3, 4]);
/// # Ok::<(), vibe_exe_runner_kit::KitError>(())
/// ```
pub fn icon_bundle_from_ico(bytes: &[u8]) -> Result<IconBundle, KitError> {
    if bytes.len() < 6 {
        return Err(KitError::IconInvalid {
            detail: "ICO header truncated (< 6 bytes)".to_owned(),
        });
    }
    let reserved = u16::from_le_bytes([bytes[0], bytes[1]]);
    let icon_type = u16::from_le_bytes([bytes[2], bytes[3]]);
    let count = usize::from(u16::from_le_bytes([bytes[4], bytes[5]]));
    if reserved != 0 || icon_type != 1 || count == 0 {
        return Err(KitError::IconInvalid {
            detail: format!(
                "invalid ICO header (reserved={reserved}, type={icon_type}, count={count})"
            ),
        });
    }
    let dir_end = 6usize
        .checked_add(count.saturating_mul(16))
        .ok_or_else(|| KitError::IconInvalid {
            detail: "ICO directory overflow".to_owned(),
        })?;
    if dir_end > bytes.len() {
        return Err(KitError::IconInvalid {
            detail: "ICO directory entries truncated".to_owned(),
        });
    }

    let mut frames = Vec::with_capacity(count);
    for idx in 0..count {
        let base = 6 + idx * 16;
        let width = bytes[base];
        let height = bytes[base + 1];
        let color_count = bytes[base + 2];
        let entry_reserved = bytes[base + 3];
        let planes = u16::from_le_bytes([bytes[base + 4], bytes[base + 5]]);
        let bit_count = u16::from_le_bytes([bytes[base + 6], bytes[base + 7]]);
        let size = u32::from_le_bytes([
            bytes[base + 8],
            bytes[base + 9],
            bytes[base + 10],
            bytes[base + 11],
        ]) as usize;
        let offset = u32::from_le_bytes([
            bytes[base + 12],
            bytes[base + 13],
            bytes[base + 14],
            bytes[base + 15],
        ]) as usize;

        let end = offset
            .checked_add(size)
            .ok_or_else(|| KitError::IconInvalid {
                detail: format!("ICO entry {idx} offset overflow"),
            })?;
        if size == 0 || end > bytes.len() {
            return Err(KitError::IconInvalid {
                detail: format!("ICO entry {idx} out of bounds"),
            });
        }
        frames.push(IconFrame {
            width,
            height,
            color_count,
            reserved: entry_reserved,
            planes,
            bit_count,
            data: bytes[offset..end].to_vec(),
        });
    }

    Ok(IconBundle { frames })
}

/// Build a multi-size PNG-encoded [`IconBundle`] (`16`, `32`, `48`, `256`) from a PNG image.
///
/// ```
/// use std::io::Cursor;
/// use vibe_exe_runner_kit::icon_bundle_from_png;
///
/// let img = image::DynamicImage::new_rgba8(8, 8);
/// let mut png = Vec::new();
/// img.write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
///     .map_err(|e| vibe_exe_runner_kit::KitError::IconInvalid { detail: e.to_string() })?;
/// let bundle = icon_bundle_from_png(&png)?;
/// assert_eq!(bundle.frames.len(), 4);
/// assert_eq!(bundle.frames[3].width, 0); // 256px encoded as 0 in ICO/PE headers
/// # Ok::<(), vibe_exe_runner_kit::KitError>(())
/// ```
pub fn icon_bundle_from_png(bytes: &[u8]) -> Result<IconBundle, KitError> {
    let decoded = image::load_from_memory_with_format(bytes, ImageFormat::Png).map_err(|err| {
        KitError::IconInvalid {
            detail: format!("failed to decode PNG icon: {err}"),
        }
    })?;
    let rgba = decoded.to_rgba8();

    let mut frames = Vec::with_capacity(PNG_ICON_SIZES.len());
    for size in PNG_ICON_SIZES {
        let resized = resize(&rgba, size, size, FilterType::Lanczos3);
        let mut encoded = Vec::new();
        DynamicImage::ImageRgba8(resized)
            .write_to(&mut Cursor::new(&mut encoded), ImageFormat::Png)
            .map_err(|err| KitError::IconInvalid {
                detail: format!("failed to encode {size}x{size} PNG icon frame: {err}"),
            })?;
        let dim = if size >= 256 { 0u8 } else { size as u8 };
        frames.push(IconFrame {
            width: dim,
            height: dim,
            color_count: 0,
            reserved: 0,
            planes: 1,
            bit_count: 32,
            data: encoded,
        });
    }

    Ok(IconBundle { frames })
}

/// Extract the lowest-ID `RT_GROUP_ICON` and its referenced `RT_ICON` payloads
/// from a PE32 (`0x10B`) or PE32+ (`0x20B`) executable.
///
/// Returns `Ok(None)` cleanly if `pe_bytes` is not a PE image or has no `RT_GROUP_ICON`.
///
/// ```
/// use vibe_exe_runner_kit::extract_pe_icon;
///
/// assert_eq!(extract_pe_icon(b"\x7fELFnot-a-pe")?, None);
/// # Ok::<(), vibe_exe_runner_kit::KitError>(())
/// ```
pub fn extract_pe_icon(pe_bytes: &[u8]) -> Result<Option<IconBundle>, KitError> {
    let Some(layout) = parse_pe_layout_opt(pe_bytes) else {
        return Ok(None);
    };
    let Some((rsrc_rva, rsrc_size)) = layout.data_directory(pe_bytes, 2) else {
        return Ok(None);
    };
    if rsrc_rva == 0 || rsrc_size == 0 {
        return Ok(None);
    }
    let Some(rsrc_file_off) = rva_to_file_offset(&layout, pe_bytes, rsrc_rva) else {
        return Ok(None);
    };
    let rsrc_slice = &pe_bytes[rsrc_file_off..];

    let root_entries = match read_dir_entries(rsrc_slice, 0) {
        Some(entries) => entries,
        None => return Ok(None),
    };

    let group_dir_off = root_entries
        .iter()
        .find(|e| !e.is_named && e.name_or_id == RT_GROUP_ICON && e.is_subdir)
        .map(|e| e.offset);
    let icon_dir_off = root_entries
        .iter()
        .find(|e| !e.is_named && e.name_or_id == RT_ICON && e.is_subdir)
        .map(|e| e.offset);

    let (Some(group_dir_off), Some(icon_dir_off)) = (group_dir_off, icon_dir_off) else {
        return Ok(None);
    };

    let group_l2 = match read_dir_entries(rsrc_slice, group_dir_off) {
        Some(entries) if !entries.is_empty() => entries,
        _ => return Ok(None),
    };
    let chosen_group = group_l2
        .iter()
        .filter(|e| !e.is_named && e.is_subdir)
        .min_by_key(|e| e.name_or_id)
        .or_else(|| group_l2.iter().find(|e| e.is_subdir));
    let Some(chosen_group) = chosen_group else {
        return Ok(None);
    };

    let Some(group_bytes) =
        resolve_first_leaf_data(&layout, pe_bytes, rsrc_slice, chosen_group.offset)
    else {
        return Ok(None);
    };
    if group_bytes.len() < 6 {
        return Ok(None);
    }
    let reserved = u16::from_le_bytes([group_bytes[0], group_bytes[1]]);
    let res_type = u16::from_le_bytes([group_bytes[2], group_bytes[3]]);
    let count = usize::from(u16::from_le_bytes([group_bytes[4], group_bytes[5]]));
    if reserved != 0 || res_type != 1 || count == 0 || 6 + count * 14 > group_bytes.len() {
        return Ok(None);
    }

    let icon_l2 = match read_dir_entries(rsrc_slice, icon_dir_off) {
        Some(entries) => entries,
        None => return Ok(None),
    };

    let mut frames = Vec::with_capacity(count);
    for idx in 0..count {
        let base = 6 + idx * 14;
        let width = group_bytes[base];
        let height = group_bytes[base + 1];
        let color_count = group_bytes[base + 2];
        let entry_reserved = group_bytes[base + 3];
        let planes = u16::from_le_bytes([group_bytes[base + 4], group_bytes[base + 5]]);
        let bit_count = u16::from_le_bytes([group_bytes[base + 6], group_bytes[base + 7]]);
        let icon_id = u32::from(u16::from_le_bytes([
            group_bytes[base + 12],
            group_bytes[base + 13],
        ]));

        let Some(icon_entry) = icon_l2
            .iter()
            .find(|e| !e.is_named && e.name_or_id == icon_id && e.is_subdir)
        else {
            continue;
        };
        let Some(icon_data) =
            resolve_first_leaf_data(&layout, pe_bytes, rsrc_slice, icon_entry.offset)
        else {
            continue;
        };
        frames.push(IconFrame {
            width,
            height,
            color_count,
            reserved: entry_reserved,
            planes,
            bit_count,
            data: icon_data.to_vec(),
        });
    }

    if frames.is_empty() {
        Ok(None)
    } else {
        Ok(Some(IconBundle { frames }))
    }
}

struct DirEntry {
    is_named: bool,
    name_or_id: u32,
    is_subdir: bool,
    offset: usize,
}

fn read_dir_entries(rsrc: &[u8], dir_offset: usize) -> Option<Vec<DirEntry>> {
    let header_end = dir_offset.checked_add(16)?;
    if header_end > rsrc.len() {
        return None;
    }
    let num_named = usize::from(u16::from_le_bytes([
        rsrc[dir_offset + 12],
        rsrc[dir_offset + 13],
    ]));
    let num_id = usize::from(u16::from_le_bytes([
        rsrc[dir_offset + 14],
        rsrc[dir_offset + 15],
    ]));
    let total = num_named.checked_add(num_id)?;
    let table_end = header_end.checked_add(total.checked_mul(8)?)?;
    if table_end > rsrc.len() {
        return None;
    }

    let mut out = Vec::with_capacity(total);
    for idx in 0..total {
        let base = header_end + idx * 8;
        let raw_name =
            u32::from_le_bytes([rsrc[base], rsrc[base + 1], rsrc[base + 2], rsrc[base + 3]]);
        let raw_off = u32::from_le_bytes([
            rsrc[base + 4],
            rsrc[base + 5],
            rsrc[base + 6],
            rsrc[base + 7],
        ]);
        out.push(DirEntry {
            is_named: (raw_name & 0x8000_0000) != 0,
            name_or_id: raw_name & 0x7FFF_FFFF,
            is_subdir: (raw_off & 0x8000_0000) != 0,
            offset: (raw_off & 0x7FFF_FFFF) as usize,
        });
    }
    Some(out)
}

fn resolve_first_leaf_data<'a>(
    layout: &crate::pe::PeLayout,
    pe_bytes: &'a [u8],
    rsrc_slice: &[u8],
    lang_dir_off: usize,
) -> Option<&'a [u8]> {
    let entries = read_dir_entries(rsrc_slice, lang_dir_off)?;
    let chosen = entries
        .iter()
        .find(|e| !e.is_named && !e.is_subdir && e.name_or_id == LANG_EN_US)
        .or_else(|| entries.iter().find(|e| !e.is_subdir))?;
    let data_entry_off = chosen.offset;
    let entry_end = data_entry_off.checked_add(16)?;
    if entry_end > rsrc_slice.len() {
        return None;
    }
    let data_rva = u32::from_le_bytes([
        rsrc_slice[data_entry_off],
        rsrc_slice[data_entry_off + 1],
        rsrc_slice[data_entry_off + 2],
        rsrc_slice[data_entry_off + 3],
    ]);
    let data_size = u32::from_le_bytes([
        rsrc_slice[data_entry_off + 4],
        rsrc_slice[data_entry_off + 5],
        rsrc_slice[data_entry_off + 6],
        rsrc_slice[data_entry_off + 7],
    ]) as usize;

    let file_off = rva_to_file_offset(layout, pe_bytes, data_rva)?;
    let file_end = file_off.checked_add(data_size)?;
    if file_end > pe_bytes.len() {
        return None;
    }
    Some(&pe_bytes[file_off..file_end])
}
