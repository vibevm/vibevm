#![deny(unsafe_code)]
use base64::{Engine, engine::general_purpose::STANDARD};
use std::collections::BTreeMap;
#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    UnreadableReply,
    SnapshotMismatch,
    NonText,
    InvalidDimensions,
    Oversized,
    Disposed,
}
use Error::*;
pub const BLOCK: usize = 15352;
pub struct Chunk {
    pub digest: String,
    pub size: usize,
    pub count: usize,
    pub data: String,
    pub eof: bool,
}
#[derive(Default)]
pub struct Preview {
    snapshot: Option<(String, usize)>,
    cache: BTreeMap<usize, String>,
    disposed: bool,
}
impl Preview {
    pub fn dispose(&mut self) {
        self.disposed = true;
        self.cache.clear()
    }
    pub fn window(&mut self, first: usize, last: usize) {
        self.cache
            .retain(|i, _| *i >= first.saturating_sub(4) && *i <= last.saturating_add(4))
    }
    pub fn read(
        &mut self,
        index: usize,
        fetch: impl FnOnce(usize, usize) -> Result<Chunk, Error>,
    ) -> Result<&str, Error> {
        if self.disposed {
            return Err(Disposed);
        }
        let start = index
            .checked_mul(BLOCK)
            .filter(|n| *n <= super::attachments::MAX)
            .ok_or(UnreadableReply)?;
        if !self.cache.contains_key(&index) {
            let offset = start.saturating_sub(3);
            let len = start + BLOCK + 1024 - offset;
            let c = fetch(offset, len)?;
            if c.size > super::attachments::MAX
                || c.digest.len() != 64
                || !c
                    .digest
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
                || c.data.len() > len.div_ceil(3) * 4
            {
                return Err(UnreadableReply);
            }
            let bytes = STANDARD.decode(c.data).map_err(|_| UnreadableReply)?;
            let snapshot = (c.digest, c.size);
            if self.snapshot.as_ref().is_some_and(|s| s != &snapshot)
                || start > c.size
                || bytes.len() != c.count
                || c.count != len.min(c.size - offset)
                || c.eof != (offset + c.count == c.size)
            {
                return Err(SnapshotMismatch);
            }
            let continuation = |i: usize| bytes.get(i).is_some_and(|b| b & 192 == 128);
            let mut lo = start - offset;
            let mut hi = (lo + BLOCK).min(bytes.len());
            while lo > 0 && continuation(lo) {
                lo -= 1
            }
            while hi > 0 && continuation(hi) {
                hi -= 1
            }
            for i in [&mut lo, &mut hi] {
                if *i > 0 && bytes.get(*i) == Some(&b'\n') && bytes[*i - 1] == b'\r' {
                    *i += 1
                }
            }
            if bytes.contains(&0) || hi < lo {
                return Err(NonText);
            }
            let text = std::str::from_utf8(&bytes[lo..hi]).map_err(|_| NonText)?;
            self.snapshot = Some(snapshot);
            self.window(index, index);
            self.cache
                .insert(index, text.replace("\r\n", "\n").replace('\r', "\n"));
        }
        Ok(&self.cache[&index])
    }
}
pub fn wrap(text: &str) -> Vec<String> {
    wrap_at(text, 256)
}
pub(super) fn wrap_at(text: &str, columns: usize) -> Vec<String> {
    let mut rows = vec![];
    let mut row = String::new();
    let mut width = 0;
    for c in text.replace("\r\n", "\n").replace('\r', "\n").chars() {
        let w = match c {
            '\n' | '\u{300}'..='\u{36f}' => 0,
            '\u{1100}'..='\u{115f}'
            | '\u{2e80}'..='\u{a4cf}'
            | '\u{ac00}'..='\u{d7a3}'
            | '\u{1f300}'..='\u{1faff}' => 2,
            _ => 1,
        };
        if width + w > columns {
            rows.push(std::mem::take(&mut row));
            width = 0
        }
        row.push(c);
        width += w;
        if c == '\n' {
            rows.push(std::mem::take(&mut row));
            width = 0
        }
    }
    if !row.is_empty() {
        rows.push(row)
    }
    rows
}
fn checked(w: u32, h: u32) -> Result<(u32, u32), Error> {
    if w == 0 || h == 0 {
        Err(InvalidDimensions)
    } else if w.max(h) > 32768 || w * h > 33554432 {
        Err(Oversized)
    } else {
        Ok((w, h))
    }
}
fn bytes<const N: usize>(b: &[u8], i: usize) -> Result<[u8; N], Error> {
    b.get(i..)
        .and_then(|b| b.get(..N))
        .and_then(|b| b.try_into().ok())
        .ok_or(InvalidDimensions)
}
pub fn dimensions(b: &[u8]) -> Result<(u32, u32), Error> {
    let be = |i| bytes(b, i).map(u32::from_be_bytes);
    let le = |i| bytes(b, i).map(u32::from_le_bytes);
    let short = |i| bytes(b, i).map(|a| u16::from_le_bytes(a) as u32);
    if b.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR") {
        return checked(be(16)?, be(20)?);
    }
    if b.starts_with(b"GIF87a") || b.starts_with(b"GIF89a") {
        return checked(short(6)?, short(8)?);
    }
    if b.starts_with(b"BM") {
        return checked(le(18)?, (le(22)? as i32).unsigned_abs());
    }
    if b.starts_with(b"\0\0\x01\0") {
        let mut biggest = (0, 0);
        for i in 0..short(4)? as usize {
            let base = 6 + 16 * i;
            let data = b
                .get(le(base + 12)? as usize..)
                .and_then(|v| v.get(..le(base + 8).ok()? as usize))
                .ok_or(InvalidDimensions)?;
            let size = if data.starts_with(b"\x89PNG") {
                dimensions(data)?
            } else if u32::from_le_bytes(bytes(data, 0)?) >= 40 {
                checked(
                    u32::from_le_bytes(bytes(data, 4)?),
                    i32::from_le_bytes(bytes(data, 8)?)
                        .unsigned_abs()
                        .div_ceil(2),
                )?
            } else {
                return Err(InvalidDimensions);
            };
            if size.0 * size.1 > biggest.0 * biggest.1 {
                biggest = size
            }
        }
        return checked(biggest.0, biggest.1);
    }
    if b.starts_with(b"RIFF") && b.get(8..12) == Some(b"WEBP") {
        return match b.get(12..16) {
            Some(b"VP8X") => checked((le(24)? & 0xffffff) + 1, (le(26)? >> 8) + 1),
            Some(b"VP8L") if b.get(20) == Some(&47) => {
                let v = le(21)?;
                checked((v & 16383) + 1, ((v >> 14) & 16383) + 1)
            }
            Some(b"VP8 ") if b.get(23..26) == Some(b"\x9d\x01\x2a") => {
                checked(short(26)? & 16383, short(28)? & 16383)
            }
            _ => Err(InvalidDimensions),
        };
    }
    if b.starts_with(b"\xff\xd8") {
        let mut i = 2;
        while i + 1 < b.len() && i <= 8 * 1024 * 1024 {
            if b[i] != 255 || b[i + 1] == 255 {
                i += 1;
                continue;
            }
            let marker = b[i + 1];
            i += 2;
            if matches!(marker, 0xd9 | 0xda) {
                break;
            }
            if matches!(marker, 0 | 1 | 0xd0..=0xd8) {
                continue;
            }
            let n = u16::from_be_bytes(bytes(b, i)?) as usize;
            if n < 2 || n > b.len() - i {
                break;
            }
            if n >= 8 && matches!(marker,0xc0..=0xc3|0xc5..=0xc7|0xc9..=0xcb|0xcd..=0xcf) {
                return checked(
                    u16::from_be_bytes(bytes(b, i + 5)?) as u32,
                    u16::from_be_bytes(bytes(b, i + 3)?) as u32,
                );
            }
            i += n
        }
    }
    Err(InvalidDimensions)
}
/// Conservative inert SVG subset: no references, styles, entities, scripts or foreign objects.
pub fn scriptless(data: &[u8]) -> Option<&str> {
    let text = std::str::from_utf8(data).ok()?.trim();
    if !text.starts_with("<svg") || text.contains(['\0', '&', '!', '?', ':', '(', ')', '\\']) {
        return None;
    }
    for part in text.split('<').skip(1) {
        let (tag, _) = part.split_once('>')?;
        let mut fields = tag.trim_matches('/').split_ascii_whitespace();
        if !matches!(
            fields.next()?,
            "svg" | "g" | "path" | "circle" | "rect" | "line" | "text" | "title"
        ) {
            return None;
        }
        for attr in fields {
            let (k, v) = attr.split_once('=')?;
            if !matches!(
                k,
                "width"
                    | "height"
                    | "x"
                    | "y"
                    | "r"
                    | "cx"
                    | "cy"
                    | "fill"
                    | "stroke"
                    | "d"
                    | "viewBox"
            ) || v.len() < 2
                || !v.starts_with('"')
                || !v.ends_with('"')
                || v[1..v.len() - 1].contains('"')
            {
                return None;
            }
        }
    }
    Some(text)
}
pub struct Card<'a> {
    pub name: &'a str,
    pub mime: &'a str,
    pub size: u64,
    pub intrinsic: &'a str,
}
impl Card<'_> {
    pub fn rows(&self, local: bool, ru: bool) -> Vec<String> {
        let mut rows = vec![
            format!(
                "{} · {} · {} B · {}",
                self.name, self.mime, self.size, self.intrinsic
            ),
            if ru {
                "Копировать путь"
            } else {
                "Copy path"
            }
            .into(),
        ];
        if self.mime == "image/svg+xml" {
            rows.push(
                if ru {
                    "Показать исходный текст"
                } else {
                    "Show source"
                }
                .into(),
            )
        }
        if local {
            rows.push(
                if ru {
                    "Открыть в программе по умолчанию"
                } else {
                    "Open with default app"
                }
                .into(),
            )
        }
        rows
    }
}
