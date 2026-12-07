//! Pure-Rust 64-bit Mach-O ad-hoc `LC_CODE_SIGNATURE` signer and verifier.

use sha2::{Digest, Sha256};

use crate::error::KitError;

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime");

/// 64-bit little-endian Mach-O header magic (`MH_MAGIC_64`).
pub const MH_MAGIC_64: u32 = 0xFEED_FACF;
/// Mach-O CPU type for x86_64 (`CPU_TYPE_X86_64`).
pub const CPU_TYPE_X86_64: u32 = 0x0100_0007;
/// Mach-O CPU type for Apple Silicon ARM64 (`CPU_TYPE_ARM64`).
pub const CPU_TYPE_ARM64: u32 = 0x0100_000C;

const LC_SEGMENT_64: u32 = 0x19;
const LC_CODE_SIGNATURE: u32 = 0x1D;
const MACH_HEADER_64_SIZE: usize = 32;
const LINKEDIT_DATA_CMD_SIZE: usize = 16;

const CS_MAGIC_EMBEDDED_SIGNATURE: u32 = 0xFADE_0CC0;
const CS_MAGIC_CODEDIRECTORY: u32 = 0xFADE_0C02;
const CSSLOT_CODEDIRECTORY: u32 = 0;
const CS_VERSION_EXECSEG: u32 = 0x0002_0400;
const CS_ADHOC: u32 = 0x0000_0002;
const CS_HASH_SIZE_SHA256: u8 = 32;
const CS_HASHTYPE_SHA256: u8 = 2;
const CS_PAGE_SIZE_SHIFT: u8 = 12;
const CS_PAGE_SIZE: usize = 1 << CS_PAGE_SIZE_SHIFT;
const CS_EXECSEG_MAIN_BINARY: u64 = 1;
const CS_SUPERBLOB_HEADER_SIZE: usize = 20;
const CS_CODEDIRECTORY_HEADER_SIZE: usize = 88;

struct ParsedMachO {
    vm_page_size: u64,
    ncmds: u32,
    sizeofcmds: u32,
    text_fileoff: u64,
    text_filesize: u64,
    linkedit_cmd_off: usize,
    linkedit_fileoff: u64,
    linkedit_filesize: u64,
    linkedit_vmsize: u64,
    codesig_cmd_off: Option<usize>,
    codesig_dataoff: u32,
    codesig_datasize: u32,
    earliest_section_off: usize,
}

/// Apply a pure-Rust ad-hoc `LC_CODE_SIGNATURE` to a 64-bit Mach-O executable
/// (`x86_64` or `arm64`), mutating `__LINKEDIT` and `LC_CODE_SIGNATURE` before
/// hashing every 4096-byte page with SHA-256.
///
/// ```
/// use vibe_exe_runner_kit::sign_macho_adhoc;
///
/// assert!(sign_macho_adhoc(b"not-macho", "org.vibevm.demo").is_err());
/// ```
pub fn sign_macho_adhoc(bytes: &[u8], identifier: &str) -> Result<Vec<u8>, KitError> {
    if identifier.is_empty() || identifier.contains('\0') {
        return Err(KitError::MachoInvalid {
            detail: "code signature identifier must be non-empty and contain no NUL bytes"
                .to_owned(),
        });
    }

    let info = parse_macho_64(bytes)?;
    let raw_end = match info.codesig_cmd_off {
        Some(_) if info.codesig_dataoff > 0 => {
            let off = info.codesig_dataoff as usize;
            if off > bytes.len() {
                return Err(KitError::MachoInvalid {
                    detail: "existing LC_CODE_SIGNATURE dataoff exceeds binary size".to_owned(),
                });
            }
            off
        }
        _ => bytes.len(),
    };
    let code_limit = align_up_usize(raw_end, 16)?;
    let code_limit_u32 = u32::try_from(code_limit).map_err(|_| KitError::MachoInvalid {
        detail: "Mach-O binary exceeds 4 GiB codeLimit".to_owned(),
    })?;

    let mut out = bytes.to_vec();
    if code_limit <= out.len() {
        out.truncate(code_limit);
    } else {
        out.resize(code_limit, 0);
    }

    let codesig_cmd_off = if let Some(existing_off) = info.codesig_cmd_off {
        existing_off
    } else {
        let new_cmd_off = MACH_HEADER_64_SIZE + info.sizeofcmds as usize;
        let new_cmds_end = new_cmd_off + LINKEDIT_DATA_CMD_SIZE;
        if new_cmds_end > info.earliest_section_off || new_cmds_end > out.len() {
            return Err(KitError::MachoInvalid {
                detail: "insufficient Mach-O header padding to append LC_CODE_SIGNATURE".to_owned(),
            });
        }
        out[new_cmd_off..new_cmd_off + 4].copy_from_slice(&LC_CODE_SIGNATURE.to_le_bytes());
        out[new_cmd_off + 4..new_cmd_off + 8]
            .copy_from_slice(&(LINKEDIT_DATA_CMD_SIZE as u32).to_le_bytes());
        out[new_cmd_off + 8..new_cmd_off + 16].fill(0);

        let new_ncmds = info
            .ncmds
            .checked_add(1)
            .ok_or_else(|| KitError::MachoInvalid {
                detail: "Mach-O ncmds overflow".to_owned(),
            })?;
        let new_sizeofcmds = info
            .sizeofcmds
            .checked_add(LINKEDIT_DATA_CMD_SIZE as u32)
            .ok_or_else(|| KitError::MachoInvalid {
                detail: "Mach-O sizeofcmds overflow".to_owned(),
            })?;
        out[16..20].copy_from_slice(&new_ncmds.to_le_bytes());
        out[20..24].copy_from_slice(&new_sizeofcmds.to_le_bytes());
        new_cmd_off
    };

    let n_code_slots = code_limit.div_ceil(CS_PAGE_SIZE);
    let ident_len = identifier.len() + 1;
    let hash_offset = CS_CODEDIRECTORY_HEADER_SIZE + ident_len;
    let cd_len = hash_offset + n_code_slots * usize::from(CS_HASH_SIZE_SHA256);
    let superblob_len = CS_SUPERBLOB_HEADER_SIZE + cd_len;
    let superblob_len_u32 = u32::try_from(superblob_len).map_err(|_| KitError::MachoInvalid {
        detail: "CS_SuperBlob length exceeds u32".to_owned(),
    })?;

    // Mutate LC_CODE_SIGNATURE and __LINKEDIT BEFORE computing page hashes!
    out[codesig_cmd_off + 8..codesig_cmd_off + 12].copy_from_slice(&code_limit_u32.to_le_bytes());
    out[codesig_cmd_off + 12..codesig_cmd_off + 16]
        .copy_from_slice(&superblob_len_u32.to_le_bytes());

    let total_file_len = (code_limit as u64)
        .checked_add(superblob_len as u64)
        .ok_or_else(|| KitError::MachoInvalid {
            detail: "Mach-O signed size overflow".to_owned(),
        })?;
    if total_file_len < info.linkedit_fileoff {
        return Err(KitError::MachoInvalid {
            detail: "__LINKEDIT fileoff lies past code signature".to_owned(),
        });
    }
    let new_linkedit_filesize = total_file_len - info.linkedit_fileoff;
    let new_linkedit_vmsize = align_up_u64(new_linkedit_filesize, info.vm_page_size);
    out[info.linkedit_cmd_off + 32..info.linkedit_cmd_off + 40]
        .copy_from_slice(&new_linkedit_vmsize.to_le_bytes());
    out[info.linkedit_cmd_off + 48..info.linkedit_cmd_off + 56]
        .copy_from_slice(&new_linkedit_filesize.to_le_bytes());

    // Assemble big-endian CS_SuperBlob + CS_CodeDirectory (version 0x0002_0400)
    let mut blob = Vec::with_capacity(superblob_len);
    blob.extend_from_slice(&CS_MAGIC_EMBEDDED_SIGNATURE.to_be_bytes());
    blob.extend_from_slice(&superblob_len_u32.to_be_bytes());
    blob.extend_from_slice(&1u32.to_be_bytes());
    blob.extend_from_slice(&CSSLOT_CODEDIRECTORY.to_be_bytes());
    blob.extend_from_slice(&(CS_SUPERBLOB_HEADER_SIZE as u32).to_be_bytes());

    blob.extend_from_slice(&CS_MAGIC_CODEDIRECTORY.to_be_bytes());
    blob.extend_from_slice(&(cd_len as u32).to_be_bytes());
    blob.extend_from_slice(&CS_VERSION_EXECSEG.to_be_bytes());
    blob.extend_from_slice(&CS_ADHOC.to_be_bytes());
    blob.extend_from_slice(&(hash_offset as u32).to_be_bytes());
    blob.extend_from_slice(&(CS_CODEDIRECTORY_HEADER_SIZE as u32).to_be_bytes());
    blob.extend_from_slice(&0u32.to_be_bytes()); // nSpecialSlots
    blob.extend_from_slice(&(n_code_slots as u32).to_be_bytes());
    blob.extend_from_slice(&code_limit_u32.to_be_bytes());
    blob.push(CS_HASH_SIZE_SHA256);
    blob.push(CS_HASHTYPE_SHA256);
    blob.push(0u8); // platform
    blob.push(CS_PAGE_SIZE_SHIFT);
    blob.extend_from_slice(&0u32.to_be_bytes()); // spare2
    blob.extend_from_slice(&0u32.to_be_bytes()); // scatterOffset
    blob.extend_from_slice(&0u32.to_be_bytes()); // teamOffset
    blob.extend_from_slice(&0u32.to_be_bytes()); // spare3
    blob.extend_from_slice(&0u64.to_be_bytes()); // codeLimit64
    blob.extend_from_slice(&info.text_fileoff.to_be_bytes()); // execSegBase
    blob.extend_from_slice(&info.text_filesize.to_be_bytes()); // execSegLimit
    blob.extend_from_slice(&CS_EXECSEG_MAIN_BINARY.to_be_bytes()); // execSegFlags

    blob.extend_from_slice(identifier.as_bytes());
    blob.push(0u8);

    for page_idx in 0..n_code_slots {
        let start = page_idx * CS_PAGE_SIZE;
        let end = (start + CS_PAGE_SIZE).min(code_limit);
        let digest = Sha256::digest(&out[start..end]);
        blob.extend_from_slice(&digest);
    }

    out.extend_from_slice(&blob);
    Ok(out)
}

/// Verify that a 64-bit Mach-O binary carries a structurally valid ad-hoc
/// `LC_CODE_SIGNATURE` whose SHA-256 page hashes match every 4096-byte page.
///
/// ```
/// use vibe_exe_runner_kit::verify_macho_adhoc_structure;
///
/// assert!(verify_macho_adhoc_structure(b"not-macho").is_err());
/// ```
pub fn verify_macho_adhoc_structure(bytes: &[u8]) -> Result<bool, KitError> {
    let info = parse_macho_64(bytes)?;
    if info.codesig_cmd_off.is_none() || info.codesig_datasize == 0 {
        return Ok(false);
    }
    let dataoff = info.codesig_dataoff as usize;
    let datasize = info.codesig_datasize as usize;
    let Some(sig_end) = dataoff.checked_add(datasize) else {
        return Ok(false);
    };
    if sig_end > bytes.len() {
        return Ok(false);
    }

    let linkedit_end = info.linkedit_fileoff.saturating_add(info.linkedit_filesize);
    if linkedit_end < sig_end as u64
        || info.linkedit_vmsize < info.linkedit_filesize
        || (info.linkedit_vmsize % info.vm_page_size) != 0
    {
        return Ok(false);
    }

    let sig = &bytes[dataoff..sig_end];
    if sig.len() < 12 {
        return Ok(false);
    }
    let sb_magic = read_u32_be(sig, 0);
    let sb_len = read_u32_be(sig, 4) as usize;
    let sb_count = read_u32_be(sig, 8) as usize;
    if sb_magic != CS_MAGIC_EMBEDDED_SIGNATURE
        || sb_len > sig.len()
        || sb_count == 0
        || 12usize.saturating_add(sb_count.saturating_mul(8)) > sb_len
    {
        return Ok(false);
    }

    let mut cd_offset: Option<usize> = None;
    for idx in 0..sb_count {
        let base = 12 + idx * 8;
        let slot_type = read_u32_be(sig, base);
        let offset = read_u32_be(sig, base + 4) as usize;
        if slot_type == CSSLOT_CODEDIRECTORY {
            cd_offset = Some(offset);
            break;
        }
    }
    let Some(cd_off) = cd_offset else {
        return Ok(false);
    };
    if cd_off.saturating_add(CS_CODEDIRECTORY_HEADER_SIZE) > sb_len {
        return Ok(false);
    }
    let cd = &sig[cd_off..sb_len];
    let cd_magic = read_u32_be(cd, 0);
    let cd_len = read_u32_be(cd, 4) as usize;
    let version = read_u32_be(cd, 8);
    let flags = read_u32_be(cd, 12);
    let hash_offset = read_u32_be(cd, 16) as usize;
    let ident_offset = read_u32_be(cd, 20) as usize;
    let n_code_slots = read_u32_be(cd, 28) as usize;
    let code_limit32 = read_u32_be(cd, 32) as usize;
    let hash_size = cd[36];
    let hash_type = cd[37];
    let page_size_shift = cd[39];
    let code_limit64 = read_u64_be(cd, 56);
    let exec_seg_flags = read_u64_be(cd, 80);

    let code_limit = if code_limit64 > 0 {
        code_limit64 as usize
    } else {
        code_limit32
    };

    if cd_magic != CS_MAGIC_CODEDIRECTORY
        || cd_len > cd.len()
        || version < CS_VERSION_EXECSEG
        || (flags & CS_ADHOC) == 0
        || hash_size != CS_HASH_SIZE_SHA256
        || hash_type != CS_HASHTYPE_SHA256
        || page_size_shift != CS_PAGE_SIZE_SHIFT
        || exec_seg_flags != CS_EXECSEG_MAIN_BINARY
        || code_limit != dataoff
        || ident_offset >= cd_len
        || n_code_slots != code_limit.div_ceil(CS_PAGE_SIZE)
    {
        return Ok(false);
    }

    let hashes_end = hash_offset.saturating_add(n_code_slots.saturating_mul(32));
    if hashes_end > cd_len {
        return Ok(false);
    }

    for page_idx in 0..n_code_slots {
        let start = page_idx * CS_PAGE_SIZE;
        let end = (start + CS_PAGE_SIZE).min(code_limit);
        let expected = &cd[hash_offset + page_idx * 32..hash_offset + (page_idx + 1) * 32];
        let actual = Sha256::digest(&bytes[start..end]);
        if actual.as_slice() != expected {
            return Ok(false);
        }
    }

    Ok(true)
}

fn parse_macho_64(bytes: &[u8]) -> Result<ParsedMachO, KitError> {
    if bytes.len() < MACH_HEADER_64_SIZE {
        return Err(KitError::MachoInvalid {
            detail: "Mach-O binary truncated (< 32 bytes)".to_owned(),
        });
    }
    let magic = read_u32_le(bytes, 0);
    if magic != MH_MAGIC_64 {
        return Err(KitError::MachoInvalid {
            detail: format!("unsupported Mach-O magic 0x{magic:08x} (expected MH_MAGIC_64)"),
        });
    }
    let cputype = read_u32_le(bytes, 4);
    let vm_page_size = match cputype {
        CPU_TYPE_X86_64 => 4096u64,
        CPU_TYPE_ARM64 => 16384u64,
        other => {
            return Err(KitError::MachoInvalid {
                detail: format!("unsupported Mach-O cputype 0x{other:08x}"),
            });
        }
    };
    let ncmds = read_u32_le(bytes, 16);
    let sizeofcmds = read_u32_le(bytes, 20);
    let cmds_end = MACH_HEADER_64_SIZE
        .checked_add(sizeofcmds as usize)
        .ok_or_else(|| KitError::MachoInvalid {
            detail: "Mach-O sizeofcmds overflow".to_owned(),
        })?;
    if cmds_end > bytes.len() {
        return Err(KitError::MachoInvalid {
            detail: "Mach-O load commands extend past end of file".to_owned(),
        });
    }

    let mut text_fileoff = 0u64;
    let mut text_filesize = 0u64;
    let mut linkedit: Option<(usize, u64, u64, u64)> = None;
    let mut codesig: Option<(usize, u32, u32)> = None;
    let mut earliest_section_off = bytes.len();

    let mut pos = MACH_HEADER_64_SIZE;
    for _ in 0..ncmds {
        if pos + 8 > cmds_end {
            return Err(KitError::MachoInvalid {
                detail: "truncated Mach-O load command header".to_owned(),
            });
        }
        let cmd = read_u32_le(bytes, pos);
        let cmdsize = read_u32_le(bytes, pos + 4) as usize;
        if cmdsize < 8 || pos + cmdsize > cmds_end {
            return Err(KitError::MachoInvalid {
                detail: format!("invalid Mach-O load command size {cmdsize}"),
            });
        }

        if cmd == LC_SEGMENT_64 && cmdsize >= 72 {
            let segname = &bytes[pos + 8..pos + 24];
            let vmsize = read_u64_le(bytes, pos + 32);
            let fileoff = read_u64_le(bytes, pos + 40);
            let filesize = read_u64_le(bytes, pos + 48);
            let nsects = read_u32_le(bytes, pos + 64) as usize;

            if segname_matches(segname, b"__TEXT") {
                text_fileoff = fileoff;
                text_filesize = filesize;
            } else if segname_matches(segname, b"__LINKEDIT") {
                linkedit = Some((pos, fileoff, filesize, vmsize));
            }
            if fileoff > 0 && (fileoff as usize) < earliest_section_off {
                earliest_section_off = fileoff as usize;
            }
            for s_idx in 0..nsects {
                let s_base = pos + 72 + s_idx * 80;
                if s_base + 80 <= pos + cmdsize {
                    let sect_off = read_u32_le(bytes, s_base + 48) as usize;
                    if sect_off > 0 && sect_off < earliest_section_off {
                        earliest_section_off = sect_off;
                    }
                }
            }
        } else if cmd == LC_CODE_SIGNATURE && cmdsize >= LINKEDIT_DATA_CMD_SIZE {
            let dataoff = read_u32_le(bytes, pos + 8);
            let datasize = read_u32_le(bytes, pos + 12);
            codesig = Some((pos, dataoff, datasize));
        }
        pos += cmdsize;
    }

    let (linkedit_cmd_off, linkedit_fileoff, linkedit_filesize, linkedit_vmsize) = linkedit
        .ok_or_else(|| KitError::MachoInvalid {
            detail: "Mach-O binary is missing __LINKEDIT segment".to_owned(),
        })?;

    Ok(ParsedMachO {
        vm_page_size,
        ncmds,
        sizeofcmds,
        text_fileoff,
        text_filesize,
        linkedit_cmd_off,
        linkedit_fileoff,
        linkedit_filesize,
        linkedit_vmsize,
        codesig_cmd_off: codesig.map(|c| c.0),
        codesig_dataoff: codesig.map_or(0, |c| c.1),
        codesig_datasize: codesig.map_or(0, |c| c.2),
        earliest_section_off,
    })
}

fn segname_matches(raw: &[u8], expected: &[u8]) -> bool {
    let trimmed = match raw.iter().position(|&b| b == 0) {
        Some(idx) => &raw[..idx],
        None => raw,
    };
    trimmed == expected
}

fn read_u32_le(bytes: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]])
}

fn read_u64_le(bytes: &[u8], off: usize) -> u64 {
    u64::from_le_bytes([
        bytes[off],
        bytes[off + 1],
        bytes[off + 2],
        bytes[off + 3],
        bytes[off + 4],
        bytes[off + 5],
        bytes[off + 6],
        bytes[off + 7],
    ])
}

fn read_u32_be(bytes: &[u8], off: usize) -> u32 {
    u32::from_be_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]])
}

fn read_u64_be(bytes: &[u8], off: usize) -> u64 {
    u64::from_be_bytes([
        bytes[off],
        bytes[off + 1],
        bytes[off + 2],
        bytes[off + 3],
        bytes[off + 4],
        bytes[off + 5],
        bytes[off + 6],
        bytes[off + 7],
    ])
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
            .ok_or_else(|| KitError::MachoInvalid {
                detail: "alignment overflow".to_owned(),
            })
    }
}

fn align_up_u64(value: u64, align: u64) -> u64 {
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
