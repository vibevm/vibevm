#![deny(unsafe_code)]
use super::grant::*;
use Error::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use sha2::{Digest, Sha256};
use std::{
    io::{Read, Seek, SeekFrom},
    path::Path,
};
pub struct Preview {
    pub base64: String,
    pub image: bool,
    pub binary: bool,
    pub mime: &'static str,
}
impl Grants {
    pub fn text(&self, id: Id, s: &Scope, p: &Path, preview: bool) -> Result<String, Error> {
        self.access(id, s, p, |g, f| {
            if g.info.binary {
                return Err(Binary);
            }
            if !preview && g.info.bytes > TEXT as u64 {
                return Err(TooLarge);
            }
            let mut text = String::from_utf8(g.verify(f)?).map_err(|_| Binary)?;
            let mut cut = text.len().min(TEXT);
            while !text.is_char_boundary(cut) {
                cut -= 1
            }
            text.truncate(cut);
            Ok(text)
        })
    }
    pub fn page(
        &self,
        id: Id,
        s: &Scope,
        p: &Path,
        offset: u64,
        len: usize,
    ) -> Result<Vec<u8>, Error> {
        self.access(id, s, p, |g, f| {
            if g.whole.is_none() || len > LIMIT {
                return Err(TooLarge);
            }
            let start = offset.min(g.info.bytes) as usize;
            let end = (start + len).min(g.info.bytes as usize);
            let mut data = Vec::new();
            if start == end {
                return Ok(data);
            }
            for i in start / BLOCK..=(end - 1) / BLOCK {
                let base = i * BLOCK;
                f.seek(SeekFrom::Start(base as _))?;
                let mut buf = vec![0; BLOCK.min(g.info.bytes as usize - base)];
                f.read_exact(&mut buf).map_err(|_| Stale)?;
                if Id::from(Sha256::digest(&buf)) != g.blocks[i] {
                    return Err(Stale);
                }
                data.extend_from_slice(&buf[start.saturating_sub(base)..buf.len().min(end - base)])
            }
            Ok(data)
        })
    }
    pub fn preview(&self, id: Id, s: &Scope, p: &Path, budget: usize) -> Result<Preview, Error> {
        self.access(id, s, p, |g, f| {
            let mime = mime(p).ok_or(Binary)?;
            if g.info.bytes > budget.min(LIMIT) as u64 {
                return Err(TooLarge);
            }
            let data = g.verify(f)?;
            Ok(Preview {
                base64: STANDARD.encode(data),
                image: mime.starts_with("image/"),
                binary: true,
                mime,
            })
        })
    }
}
