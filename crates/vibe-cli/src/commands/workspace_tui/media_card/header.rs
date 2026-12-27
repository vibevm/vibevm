#![deny(unsafe_code)]
// All offsets refer to the bounded prefix, never to a decoded media stream.
fn bytes<const N: usize>(data: &[u8], start: usize) -> Option<[u8; N]> {
    data.get(start..)?.get(..N)?.try_into().ok()
}
fn le(data: &[u8], start: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes(data, start)?))
}
fn be(data: &[u8], start: usize) -> Option<u32> {
    Some(u32::from_be_bytes(bytes(data, start)?))
}
fn short(data: &[u8], start: usize) -> Option<u32> {
    Some(u16::from_le_bytes(bytes(data, start)?) as u32)
}
fn jpeg(mut data: &[u8]) -> Option<(u32, u32)> {
    data = data.strip_prefix(b"\xff\xd8")?;
    loop {
        data = data.strip_prefix(b"\xff")?;
        let (&marker, rest) = data.split_first()?;
        match marker {
            0xff => {
                continue;
            }
            0xda | 0xd9 => return None,
            0xc0..=0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf => {
                if u16::from_be_bytes(bytes(rest, 0)?) < 7 {
                    return None;
                }
                return Some((
                    u16::from_be_bytes(bytes(rest, 5)?) as u32,
                    u16::from_be_bytes(bytes(rest, 3)?) as u32,
                ));
            }
            _ => {
                let size = u16::from_be_bytes(bytes(rest, 0)?) as usize;
                if size < 2 {
                    return None;
                }
                data = rest.get(size..)?;
            }
        }
    }
}
fn image(ext: &str, d: &[u8]) -> Option<(u32, u32)> {
    match ext {
        "png" if d.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR") => Some((be(d, 16)?, be(d, 20)?)),
        "jpg" | "jpeg" => jpeg(d),
        "gif" if d.starts_with(b"GIF87a") || d.starts_with(b"GIF89a") => {
            Some((short(d, 6)?, short(d, 8)?))
        }
        "bmp" if d.starts_with(b"BM") && le(d, 14)? >= 40 => {
            Some((le(d, 18)?, (le(d, 22)? as i32).unsigned_abs()))
        }
        "webp" if d.starts_with(b"RIFF") && d.get(8..12)? == b"WEBP" => match d.get(12..16)? {
            b"VP8X" => Some((
                1 + short(d, 24)? + ((*d.get(26)? as u32) << 16),
                1 + short(d, 27)? + ((*d.get(29)? as u32) << 16),
            )),
            b"VP8 " if d.get(23..26)? == b"\x9d\x01\x2a" => {
                Some((short(d, 26)? & 0x3fff, short(d, 28)? & 0x3fff))
            }
            b"VP8L" if *d.get(20)? == 0x2f => {
                let v = le(d, 21)?;
                Some((1 + (v & 0x3fff), 1 + ((v >> 14) & 0x3fff)))
            }
            _ => None,
        },
        _ => None,
    }
}
fn wav(d: &[u8], total: u64) -> Option<u64> {
    if !d.starts_with(b"RIFF") || d.get(8..12)? != b"WAVE" {
        return None;
    }
    let mut at = 12usize;
    let mut rate = None;
    loop {
        let chunk = d.get(at..)?;
        let len = le(chunk, 4)? as u64;
        match chunk.get(..4)? {
            b"fmt " if len >= 16 => rate = Some(le(chunk, 16)? as u64),
            b"data" if at as u64 + 8 + len <= total => return len.checked_div(rate?),
            _ => (),
        }
        at = at.checked_add(usize::try_from(8 + len + (len % 2)).ok()?)?;
    }
}
// Skip sibling boxes rather than matching accidental signatures in sample data.
fn mp4_box<'a>(mut d: &'a [u8], kind: &[u8]) -> Option<&'a [u8]> {
    loop {
        let (size, start) = match be(d, 0)? {
            0 => (d.len(), 8),
            1 => (usize::try_from(u64::from_be_bytes(bytes(d, 8)?)).ok()?, 16),
            n => (n as usize, 8),
        };
        if size < start {
            return None;
        }
        if d.get(4..8)? == kind {
            return d.get(start..size.min(d.len()));
        }
        d = d.get(size..)?;
    }
}
fn movie(d: &[u8]) -> Option<u64> {
    let h = mp4_box(mp4_box(d, b"moov")?, b"mvhd")?;
    match h.first()? {
        0 => {
            let ticks = be(h, 16)?;
            (ticks != u32::MAX)
                .then_some(ticks as u64)?
                .checked_div(be(h, 12)? as u64)
        }
        1 => {
            let ticks = u64::from_be_bytes(bytes(h, 24)?);
            (ticks != u64::MAX)
                .then_some(ticks)?
                .checked_div(be(h, 20)? as u64)
        }
        _ => None,
    }
}
pub(super) fn detail(ext: &str, d: &[u8], total: u64) -> Option<String> {
    let secs = match ext {
        "pdf" => {
            let version = d.strip_prefix(b"%PDF-")?.get(..3)?;
            return match version {
                [a @ b'0'..=b'9', b'.', b @ b'0'..=b'9'] => {
                    Some(format!("PDF {}.{}", *a as char, *b as char))
                }
                _ => None,
            };
        }
        "wav" => wav(d, total)?,
        "m4a" | "mp4" | "m4v" | "mov" => movie(d)?,
        _ => {
            let (w, h) = image(ext, d)?;
            return (w > 0 && h > 0).then(|| format!("{w} × {h}"));
        }
    };
    Some(format!(
        "{}:{:02}:{:02}",
        secs / 3600,
        secs / 60 % 60,
        secs % 60
    ))
}
