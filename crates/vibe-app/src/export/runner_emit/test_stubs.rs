use std::io::Write;

use flate2::Compression;
use flate2::write::ZlibEncoder;
use vibe_exe_runner_kit::macho::{CPU_TYPE_ARM64, MH_MAGIC_64};
use vibe_exe_runner_kit::{MAGIC_UNPATCHED, SLOT_SIZE, SUBSYSTEM_WINDOWS_CUI};

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xEDB8_8320 & (crc & 1).wrapping_neg());
        }
    }
    !crc
}

fn push_png_chunk(out: &mut Vec<u8>, tag: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(tag);
    out.extend_from_slice(data);
    let mut buf = Vec::with_capacity(4 + data.len());
    buf.extend_from_slice(tag);
    buf.extend_from_slice(data);
    out.extend_from_slice(&crc32(&buf).to_be_bytes());
}

pub(super) fn sample_png_bytes() -> Vec<u8> {
    let mut out = Vec::from(&b"\x89PNG\r\n\x1a\n"[..]);
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&4u32.to_be_bytes());
    ihdr.extend_from_slice(&4u32.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    push_png_chunk(&mut out, b"IHDR", &ihdr);
    let mut raw = Vec::new();
    for _ in 0..4 {
        raw.push(0);
        for _ in 0..4 {
            raw.extend_from_slice(&[0x20, 0x80, 0xE0, 0xFF]);
        }
    }
    let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
    let _ = enc.write_all(&raw);
    let compressed = enc.finish().unwrap_or_default();
    push_png_chunk(&mut out, b"IDAT", &compressed);
    push_png_chunk(&mut out, b"IEND", &[]);
    out
}

fn put_u16(buf: &mut [u8], off: usize, val: u16) {
    buf[off..off + 2].copy_from_slice(&val.to_le_bytes());
}

fn put_u32(buf: &mut [u8], off: usize, val: u32) {
    buf[off..off + 4].copy_from_slice(&val.to_le_bytes());
}

fn put_u64(buf: &mut [u8], off: usize, val: u64) {
    buf[off..off + 8].copy_from_slice(&val.to_le_bytes());
}

pub(super) fn synthetic_pe64_stub() -> Vec<u8> {
    let (pe_off, opt_size, text_raw_off, text_raw_size) = (0x80, 240, 0x400, SLOT_SIZE + 0x400);
    let (coff_off, opt_off, sec_off) = (pe_off + 4, pe_off + 24, pe_off + 24 + opt_size);
    let mut pe = vec![0u8; text_raw_off + text_raw_size];
    pe[0..2].copy_from_slice(b"MZ");
    put_u32(&mut pe, 0x3C, pe_off as u32);
    pe[pe_off..pe_off + 4].copy_from_slice(b"PE\0\0");
    put_u16(&mut pe, coff_off, 0x8664);
    put_u16(&mut pe, coff_off + 2, 1);
    put_u16(&mut pe, coff_off + 16, opt_size as u16);
    put_u16(&mut pe, coff_off + 18, 0x0022);
    put_u16(&mut pe, opt_off, 0x020B);
    put_u32(&mut pe, opt_off + 32, 0x1000);
    put_u32(&mut pe, opt_off + 36, 0x200);
    put_u32(
        &mut pe,
        opt_off + 56,
        ((0x1000 + text_raw_size + 0xFFF) & !0xFFF) as u32,
    );
    put_u32(&mut pe, opt_off + 60, text_raw_off as u32);
    put_u16(&mut pe, opt_off + 68, SUBSYSTEM_WINDOWS_CUI);
    put_u32(&mut pe, opt_off + 108, 16);
    pe[sec_off..sec_off + 8].copy_from_slice(b".text\0\0\0");
    put_u32(&mut pe, sec_off + 8, text_raw_size as u32);
    put_u32(&mut pe, sec_off + 12, 0x1000);
    put_u32(&mut pe, sec_off + 16, text_raw_size as u32);
    put_u32(&mut pe, sec_off + 20, text_raw_off as u32);
    put_u32(&mut pe, sec_off + 36, 0x6000_0020);
    pe[text_raw_off + 0x100..text_raw_off + 0x100 + MAGIC_UNPATCHED.len()]
        .copy_from_slice(MAGIC_UNPATCHED);
    pe
}

pub(super) fn synthetic_macho64_stub() -> Vec<u8> {
    let (text_size, linkedit_body) = (SLOT_SIZE + 16384, 2048usize);
    let mut bin = vec![0u8; text_size + linkedit_body];
    put_u32(&mut bin, 0, MH_MAGIC_64);
    put_u32(&mut bin, 4, CPU_TYPE_ARM64);
    put_u32(&mut bin, 12, 2);
    put_u32(&mut bin, 16, 2);
    put_u32(&mut bin, 20, 144);
    for (pos, name, vmaddr, vmsize, fileoff, filesize) in [
        (
            32usize,
            &b"__TEXT"[..],
            0x1_0000_0000u64,
            text_size as u64,
            0u64,
            text_size as u64,
        ),
        (
            104,
            &b"__LINKEDIT"[..],
            0x1_0000_0000 + text_size as u64,
            16384,
            text_size as u64,
            linkedit_body as u64,
        ),
    ] {
        put_u32(&mut bin, pos, 0x19);
        put_u32(&mut bin, pos + 4, 72);
        bin[pos + 8..pos + 8 + name.len()].copy_from_slice(name);
        put_u64(&mut bin, pos + 24, vmaddr);
        put_u64(&mut bin, pos + 32, vmsize);
        put_u64(&mut bin, pos + 40, fileoff);
        put_u64(&mut bin, pos + 48, filesize);
    }
    bin[0x400..0x400 + MAGIC_UNPATCHED.len()].copy_from_slice(MAGIC_UNPATCHED);
    bin
}
