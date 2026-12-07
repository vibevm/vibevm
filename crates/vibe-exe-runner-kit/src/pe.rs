//! Pure-Rust PE32/PE32+ subsystem patcher, `.rsrc` icon section builder, and checksum engine.

use crate::error::KitError;
use crate::pe_icon::{IconBundle, LANG_EN_US, RT_GROUP_ICON, RT_ICON};

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime");

/// Windows GUI subsystem constant (`IMAGE_SUBSYSTEM_WINDOWS_GUI`).
pub const SUBSYSTEM_WINDOWS_GUI: u16 = 2;
/// Windows console subsystem constant (`IMAGE_SUBSYSTEM_WINDOWS_CUI`).
pub const SUBSYSTEM_WINDOWS_CUI: u16 = 3;

const PE32_MAGIC: u16 = 0x010B;
const PE32_PLUS_MAGIC: u16 = 0x020B;
const RSRC_SECTION_NAME: [u8; 8] = *b".rsrc\0\0\0";
const RSRC_CHARACTERISTICS: u32 = 0x4000_0040;

#[derive(Debug, Clone)]
pub(crate) struct PeSection {
    pub name: [u8; 8],
    pub virtual_size: u32,
    pub virtual_address: u32,
    pub size_of_raw_data: u32,
    pub pointer_to_raw_data: u32,
}

#[derive(Debug, Clone)]
pub(crate) struct PeLayout {
    pub coff_off: usize,
    pub opt_off: usize,
    pub sec_table_off: usize,
    pub num_sections: usize,
    pub section_alignment: u32,
    pub file_alignment: u32,
    pub size_of_headers: u32,
    pub checksum_off: usize,
    pub subsystem_off: usize,
    pub data_dir_off: usize,
    pub num_rva_and_sizes: usize,
    pub sections: Vec<PeSection>,
}

impl PeLayout {
    pub(crate) fn data_directory(&self, bytes: &[u8], index: usize) -> Option<(u32, u32)> {
        if index >= self.num_rva_and_sizes {
            return None;
        }
        let off = self.data_dir_off.checked_add(index.checked_mul(8)?)?;
        let end = off.checked_add(8)?;
        if end > bytes.len() {
            return None;
        }
        let rva = read_u32_le(bytes, off)?;
        let size = read_u32_le(bytes, off + 4)?;
        Some((rva, size))
    }
}

pub(crate) fn parse_pe_layout_opt(bytes: &[u8]) -> Option<PeLayout> {
    parse_pe_layout(bytes).ok()
}

pub(crate) fn parse_pe_layout(bytes: &[u8]) -> Result<PeLayout, KitError> {
    if bytes.len() < 64 || &bytes[0..2] != b"MZ" {
        return Err(KitError::PeInvalid {
            detail: "missing DOS MZ header".to_owned(),
        });
    }
    let pe_off = read_u32_le(bytes, 0x3C).ok_or_else(|| KitError::PeInvalid {
        detail: "truncated e_lfanew".to_owned(),
    })? as usize;
    if pe_off.checked_add(24).is_none_or(|end| end > bytes.len())
        || &bytes[pe_off..pe_off + 4] != b"PE\0\0"
    {
        return Err(KitError::PeInvalid {
            detail: "missing PE\\0\\0 signature".to_owned(),
        });
    }

    let coff_off = pe_off + 4;
    let num_sections =
        usize::from(
            read_u16_le(bytes, coff_off + 2).ok_or_else(|| KitError::PeInvalid {
                detail: "truncated COFF NumberOfSections".to_owned(),
            })?,
        );
    let size_of_opt =
        usize::from(
            read_u16_le(bytes, coff_off + 16).ok_or_else(|| KitError::PeInvalid {
                detail: "truncated COFF SizeOfOptionalHeader".to_owned(),
            })?,
        );
    let opt_off = coff_off + 20;
    if opt_off
        .checked_add(size_of_opt)
        .is_none_or(|end| end > bytes.len())
    {
        return Err(KitError::PeInvalid {
            detail: "truncated OptionalHeader".to_owned(),
        });
    }

    let magic = read_u16_le(bytes, opt_off).ok_or_else(|| KitError::PeInvalid {
        detail: "missing OptionalHeader Magic".to_owned(),
    })?;
    let (rva_count_rel, data_dir_rel) = match magic {
        PE32_MAGIC => (92usize, 96usize),
        PE32_PLUS_MAGIC => (108usize, 112usize),
        other => {
            return Err(KitError::PeInvalid {
                detail: format!("unsupported PE OptionalHeader magic 0x{other:04x}"),
            });
        }
    };
    if size_of_opt < data_dir_rel {
        return Err(KitError::PeInvalid {
            detail: "OptionalHeader too small for DataDirectory".to_owned(),
        });
    }

    let section_alignment =
        read_u32_le(bytes, opt_off + 32).ok_or_else(|| KitError::PeInvalid {
            detail: "missing SectionAlignment".to_owned(),
        })?;
    let file_alignment = read_u32_le(bytes, opt_off + 36).ok_or_else(|| KitError::PeInvalid {
        detail: "missing FileAlignment".to_owned(),
    })?;
    let size_of_headers = read_u32_le(bytes, opt_off + 60).ok_or_else(|| KitError::PeInvalid {
        detail: "missing SizeOfHeaders".to_owned(),
    })?;
    if section_alignment == 0 || file_alignment == 0 {
        return Err(KitError::PeInvalid {
            detail: "PE SectionAlignment and FileAlignment must be non-zero".to_owned(),
        });
    }

    let num_rva_and_sizes =
        read_u32_le(bytes, opt_off + rva_count_rel).ok_or_else(|| KitError::PeInvalid {
            detail: "missing NumberOfRvaAndSizes".to_owned(),
        })? as usize;
    let max_dirs = (size_of_opt - data_dir_rel) / 8;
    let num_rva_and_sizes = num_rva_and_sizes.min(max_dirs);

    let sec_table_off = opt_off + size_of_opt;
    let sec_table_end = sec_table_off
        .checked_add(num_sections.saturating_mul(40))
        .ok_or_else(|| KitError::PeInvalid {
            detail: "PE section table overflow".to_owned(),
        })?;
    if sec_table_end > bytes.len() {
        return Err(KitError::PeInvalid {
            detail: "truncated PE section table".to_owned(),
        });
    }

    let mut sections = Vec::with_capacity(num_sections);
    for idx in 0..num_sections {
        let base = sec_table_off + idx * 40;
        let mut name = [0u8; 8];
        name.copy_from_slice(&bytes[base..base + 8]);
        let virtual_size = read_u32_le(bytes, base + 8).unwrap_or(0);
        let virtual_address = read_u32_le(bytes, base + 12).unwrap_or(0);
        let size_of_raw_data = read_u32_le(bytes, base + 16).unwrap_or(0);
        let pointer_to_raw_data = read_u32_le(bytes, base + 20).unwrap_or(0);
        sections.push(PeSection {
            name,
            virtual_size,
            virtual_address,
            size_of_raw_data,
            pointer_to_raw_data,
        });
    }

    Ok(PeLayout {
        coff_off,
        opt_off,
        sec_table_off,
        num_sections,
        section_alignment,
        file_alignment,
        size_of_headers,
        checksum_off: opt_off + 64,
        subsystem_off: opt_off + 68,
        data_dir_off: opt_off + data_dir_rel,
        num_rva_and_sizes,
        sections,
    })
}

pub(crate) fn rva_to_file_offset(layout: &PeLayout, bytes: &[u8], rva: u32) -> Option<usize> {
    for sec in &layout.sections {
        let span = sec.virtual_size.max(sec.size_of_raw_data);
        let end = sec.virtual_address.checked_add(span)?;
        if rva >= sec.virtual_address && rva < end {
            let delta = rva - sec.virtual_address;
            if delta >= sec.size_of_raw_data {
                return None;
            }
            let off = (sec.pointer_to_raw_data as usize).checked_add(delta as usize)?;
            if off < bytes.len() {
                return Some(off);
            }
        }
    }
    None
}

/// Read `OptionalHeader.Subsystem` from a PE32/PE32+ image (`2` GUI, `3` CUI).
///
/// ```
/// use vibe_exe_runner_kit::read_pe_subsystem;
///
/// assert_eq!(read_pe_subsystem(b"\x7fELF")?, None);
/// # Ok::<(), vibe_exe_runner_kit::KitError>(())
/// ```
pub fn read_pe_subsystem(pe_bytes: &[u8]) -> Result<Option<u16>, KitError> {
    let Some(layout) = parse_pe_layout_opt(pe_bytes) else {
        return Ok(None);
    };
    Ok(read_u16_le(pe_bytes, layout.subsystem_off))
}

/// Compute the standard Windows `CheckSumMappedFile` 32-bit PE image checksum.
///
/// ```
/// use vibe_exe_runner_kit::compute_pe_checksum;
///
/// let buf = vec![0u8; 128];
/// assert_eq!(compute_pe_checksum(&buf, 64), 128);
/// ```
pub fn compute_pe_checksum(pe_bytes: &[u8], checksum_offset: usize) -> u32 {
    let mut sum: u64 = 0;
    let len = pe_bytes.len();
    let mut idx = 0usize;
    while idx < len {
        let b0 = if idx >= checksum_offset && idx < checksum_offset + 4 {
            0
        } else {
            pe_bytes[idx]
        };
        let b1 = if idx + 1 < len {
            if idx + 1 >= checksum_offset && idx + 1 < checksum_offset + 4 {
                0
            } else {
                pe_bytes[idx + 1]
            }
        } else {
            0
        };
        sum += u64::from(u16::from_le_bytes([b0, b1]));
        idx += 2;
    }
    while (sum >> 16) != 0 {
        sum = (sum & 0xFFFF) + (sum >> 16);
    }
    let folded = u32::try_from(sum).unwrap_or(0);
    folded.wrapping_add(len as u32)
}

/// Patch a PE32/PE32+ executable's subsystem (`2` GUI / `3` CUI), invalidate any
/// stale Authenticode directory (`DataDirectory[4]`), optionally embed or replace
/// the trailing `.rsrc` icon section, and recompute the PE `CheckSum`.
///
/// ```
/// use vibe_exe_runner_kit::patch_pe;
///
/// assert!(patch_pe(b"not-a-pe", true, None).is_err());
/// ```
pub fn patch_pe(
    pe_bytes: &[u8],
    gui: bool,
    icon: Option<&IconBundle>,
) -> Result<Vec<u8>, KitError> {
    let layout = parse_pe_layout(pe_bytes)?;
    let mut out = pe_bytes.to_vec();

    let subsystem = if gui {
        SUBSYSTEM_WINDOWS_GUI
    } else {
        SUBSYSTEM_WINDOWS_CUI
    };
    out[layout.subsystem_off..layout.subsystem_off + 2].copy_from_slice(&subsystem.to_le_bytes());

    if let Some((cert_off, cert_size)) = layout.data_directory(&out, 4) {
        let dir4 = layout.data_dir_off + 4 * 8;
        out[dir4..dir4 + 8].fill(0);
        let cert_end = (cert_off as usize).saturating_add(cert_size as usize);
        let max_sec_end = layout
            .sections
            .iter()
            .map(|s| (s.pointer_to_raw_data as usize).saturating_add(s.size_of_raw_data as usize))
            .max()
            .unwrap_or(layout.size_of_headers as usize);
        if cert_off > 0 && cert_end == out.len() && (cert_off as usize) >= max_sec_end {
            out.truncate(cert_off as usize);
        }
    }

    if let Some(bundle) = icon
        && !bundle.frames.is_empty()
    {
        embed_rsrc_section(&layout, &mut out, bundle)?;
    }

    let checksum = compute_pe_checksum(&out, layout.checksum_off);
    out[layout.checksum_off..layout.checksum_off + 4].copy_from_slice(&checksum.to_le_bytes());
    Ok(out)
}

fn embed_rsrc_section(
    layout: &PeLayout,
    out: &mut Vec<u8>,
    bundle: &IconBundle,
) -> Result<(), KitError> {
    if layout.num_rva_and_sizes <= 2 {
        return Err(KitError::PeInvalid {
            detail: "PE OptionalHeader has no DataDirectory[2] (Resource Table)".to_owned(),
        });
    }

    let replace_last = layout
        .sections
        .last()
        .is_some_and(|sec| sec.name == RSRC_SECTION_NAME);

    let (sec_index, rsrc_rva, rsrc_raw_off, new_num_sections) = if replace_last {
        let idx = layout.sections.len() - 1;
        let last = &layout.sections[idx];
        let raw_off = if last.pointer_to_raw_data > 0 {
            last.pointer_to_raw_data as usize
        } else {
            align_up_usize(out.len(), layout.file_alignment as usize)?
        };
        if raw_off <= out.len() {
            out.truncate(raw_off);
        } else {
            out.resize(raw_off, 0);
        }
        (idx, last.virtual_address, raw_off, layout.num_sections)
    } else {
        let new_table_end = layout
            .sec_table_off
            .checked_add((layout.num_sections + 1).saturating_mul(40))
            .ok_or_else(|| KitError::PeInvalid {
                detail: "section header table overflow".to_owned(),
            })?;
        let first_sec_raw = layout
            .sections
            .iter()
            .filter(|s| s.pointer_to_raw_data > 0)
            .map(|s| s.pointer_to_raw_data as usize)
            .min()
            .unwrap_or(layout.size_of_headers as usize);
        if new_table_end > layout.size_of_headers as usize || new_table_end > first_sec_raw {
            return Err(KitError::PeInvalid {
                detail: "insufficient PE header padding to append .rsrc section header".to_owned(),
            });
        }
        let next_rva = layout
            .sections
            .iter()
            .map(|s| {
                let end = s
                    .virtual_address
                    .saturating_add(s.virtual_size.max(s.size_of_raw_data));
                align_up_u32(end, layout.section_alignment)
            })
            .max()
            .unwrap_or(layout.section_alignment);
        let raw_off = align_up_usize(out.len(), layout.file_alignment as usize)?;
        out.resize(raw_off, 0);
        (
            layout.num_sections,
            next_rva,
            raw_off,
            layout.num_sections + 1,
        )
    };

    let rsrc_bytes = build_rsrc_section(bundle, rsrc_rva)?;
    let virtual_size = u32::try_from(rsrc_bytes.len()).map_err(|_| KitError::PeInvalid {
        detail: ".rsrc section exceeds 4 GiB".to_owned(),
    })?;
    let raw_size = align_up_u32(virtual_size, layout.file_alignment);
    let raw_off_u32 = u32::try_from(rsrc_raw_off).map_err(|_| KitError::PeInvalid {
        detail: ".rsrc file offset exceeds 4 GiB".to_owned(),
    })?;

    out.extend_from_slice(&rsrc_bytes);
    let pad = (raw_size as usize).saturating_sub(rsrc_bytes.len());
    out.resize(out.len() + pad, 0);

    let sec_hdr_off = layout.sec_table_off + sec_index * 40;
    out[sec_hdr_off..sec_hdr_off + 40].fill(0);
    out[sec_hdr_off..sec_hdr_off + 8].copy_from_slice(&RSRC_SECTION_NAME);
    out[sec_hdr_off + 8..sec_hdr_off + 12].copy_from_slice(&virtual_size.to_le_bytes());
    out[sec_hdr_off + 12..sec_hdr_off + 16].copy_from_slice(&rsrc_rva.to_le_bytes());
    out[sec_hdr_off + 16..sec_hdr_off + 20].copy_from_slice(&raw_size.to_le_bytes());
    out[sec_hdr_off + 20..sec_hdr_off + 24].copy_from_slice(&raw_off_u32.to_le_bytes());
    out[sec_hdr_off + 36..sec_hdr_off + 40].copy_from_slice(&RSRC_CHARACTERISTICS.to_le_bytes());

    let num_sec_u16 = u16::try_from(new_num_sections).map_err(|_| KitError::PeInvalid {
        detail: "too many PE sections".to_owned(),
    })?;
    out[layout.coff_off + 2..layout.coff_off + 4].copy_from_slice(&num_sec_u16.to_le_bytes());

    let dir2 = layout.data_dir_off + 2 * 8;
    out[dir2..dir2 + 4].copy_from_slice(&rsrc_rva.to_le_bytes());
    out[dir2 + 4..dir2 + 8].copy_from_slice(&virtual_size.to_le_bytes());

    let mut size_of_image = align_up_u32(
        rsrc_rva.saturating_add(virtual_size.max(raw_size)),
        layout.section_alignment,
    );
    for (idx, sec) in layout.sections.iter().enumerate() {
        if replace_last && idx == sec_index {
            continue;
        }
        let sec_end = align_up_u32(
            sec.virtual_address
                .saturating_add(sec.virtual_size.max(sec.size_of_raw_data)),
            layout.section_alignment,
        );
        if sec_end > size_of_image {
            size_of_image = sec_end;
        }
    }
    out[layout.opt_off + 56..layout.opt_off + 60].copy_from_slice(&size_of_image.to_le_bytes());

    Ok(())
}

fn build_rsrc_section(bundle: &IconBundle, rsrc_rva: u32) -> Result<Vec<u8>, KitError> {
    let n = bundle.frames.len();
    let n_u16 = u16::try_from(n).map_err(|_| KitError::IconInvalid {
        detail: "too many icon frames for PE RT_GROUP_ICON".to_owned(),
    })?;

    let mut group_blob = Vec::with_capacity(6 + n * 14);
    group_blob.extend_from_slice(&0u16.to_le_bytes());
    group_blob.extend_from_slice(&1u16.to_le_bytes());
    group_blob.extend_from_slice(&n_u16.to_le_bytes());
    for (idx, frame) in bundle.frames.iter().enumerate() {
        let icon_id = u16::try_from(idx + 1).map_err(|_| KitError::IconInvalid {
            detail: "icon resource ID overflow".to_owned(),
        })?;
        let data_len = u32::try_from(frame.data.len()).map_err(|_| KitError::IconInvalid {
            detail: "icon frame exceeds 4 GiB".to_owned(),
        })?;
        group_blob.push(frame.width);
        group_blob.push(frame.height);
        group_blob.push(frame.color_count);
        group_blob.push(frame.reserved);
        group_blob.extend_from_slice(&frame.planes.to_le_bytes());
        group_blob.extend_from_slice(&frame.bit_count.to_le_bytes());
        group_blob.extend_from_slice(&data_len.to_le_bytes());
        group_blob.extend_from_slice(&icon_id.to_le_bytes());
    }

    // Deterministic sorted 3-level tree:
    // L1 root (32B): RT_ICON(3) -> l2_icon, RT_GROUP_ICON(14) -> l2_group
    let l2_icon_off = 32usize;
    let l2_group_off = l2_icon_off + 16 + n * 8;
    let l3_base = l2_group_off + 24;
    let data_entries_base = l3_base + (n + 1) * 24;
    let blobs_base = data_entries_base + (n + 1) * 16;

    let mut blob_offsets = Vec::with_capacity(n + 1);
    let mut cursor = blobs_base;
    for frame in &bundle.frames {
        blob_offsets.push(cursor);
        cursor = align_up_usize(cursor + frame.data.len(), 4)?;
    }
    let group_blob_off = cursor;
    cursor = align_up_usize(cursor + group_blob.len(), 4)?;

    let mut rsrc = Vec::with_capacity(cursor);
    // L1 root directory
    push_res_dir_header(&mut rsrc, 2);
    push_res_dir_entry(&mut rsrc, RT_ICON, 0x8000_0000 | (l2_icon_off as u32));
    push_res_dir_entry(
        &mut rsrc,
        RT_GROUP_ICON,
        0x8000_0000 | (l2_group_off as u32),
    );

    // L2 RT_ICON directory (IDs 1..=n, ascending)
    push_res_dir_header(&mut rsrc, n_u16);
    for idx in 0..n {
        let l3_off = l3_base + idx * 24;
        push_res_dir_entry(&mut rsrc, (idx + 1) as u32, 0x8000_0000 | (l3_off as u32));
    }

    // L2 RT_GROUP_ICON directory (ID 1)
    push_res_dir_header(&mut rsrc, 1);
    let l3_group_off = l3_base + n * 24;
    push_res_dir_entry(&mut rsrc, 1, 0x8000_0000 | (l3_group_off as u32));

    // L3 language directories (n icon leaves + 1 group leaf, all 0x0409)
    for idx in 0..=n {
        let data_entry_off = data_entries_base + idx * 16;
        push_res_dir_header(&mut rsrc, 1);
        push_res_dir_entry(&mut rsrc, LANG_EN_US, data_entry_off as u32);
    }

    // Data entries (OffsetToData is FULL RVA = rsrc_rva + blob_offset)
    for (idx, frame) in bundle.frames.iter().enumerate() {
        let rva = rsrc_rva.saturating_add(blob_offsets[idx] as u32);
        push_res_data_entry(&mut rsrc, rva, frame.data.len() as u32);
    }
    push_res_data_entry(
        &mut rsrc,
        rsrc_rva.saturating_add(group_blob_off as u32),
        group_blob.len() as u32,
    );

    // Raw payloads padded to 4-byte alignment
    for frame in &bundle.frames {
        rsrc.extend_from_slice(&frame.data);
        let padded = align_up_usize(rsrc.len(), 4)?;
        rsrc.resize(padded, 0);
    }
    rsrc.extend_from_slice(&group_blob);
    let padded = align_up_usize(rsrc.len(), 4)?;
    rsrc.resize(padded, 0);

    Ok(rsrc)
}

fn push_res_dir_header(buf: &mut Vec<u8>, id_entries: u16) {
    buf.extend_from_slice(&[0u8; 12]);
    buf.extend_from_slice(&0u16.to_le_bytes());
    buf.extend_from_slice(&id_entries.to_le_bytes());
}

fn push_res_dir_entry(buf: &mut Vec<u8>, name_or_id: u32, offset: u32) {
    buf.extend_from_slice(&name_or_id.to_le_bytes());
    buf.extend_from_slice(&offset.to_le_bytes());
}

fn push_res_data_entry(buf: &mut Vec<u8>, rva: u32, size: u32) {
    buf.extend_from_slice(&rva.to_le_bytes());
    buf.extend_from_slice(&size.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());
}

fn read_u16_le(bytes: &[u8], off: usize) -> Option<u16> {
    let slice = bytes.get(off..off + 2)?;
    Some(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32_le(bytes: &[u8], off: usize) -> Option<u32> {
    let slice = bytes.get(off..off + 4)?;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn align_up_u32(value: u32, align: u32) -> u32 {
    if align <= 1 {
        return value;
    }
    let rem = value % align;
    if rem == 0 {
        value
    } else {
        value.saturating_add(align - rem)
    }
}

fn align_up_usize(value: usize, align: usize) -> Result<usize, KitError> {
    if align <= 1 {
        return Ok(value);
    }
    let rem = value % align;
    if rem == 0 {
        Ok(value)
    } else {
        value
            .checked_add(align - rem)
            .ok_or_else(|| KitError::PeInvalid {
                detail: "alignment arithmetic overflow".to_owned(),
            })
    }
}
