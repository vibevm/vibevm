#![deny(unsafe_code)]
use base64::{Engine, engine::general_purpose::STANDARD};
use std::{
    collections::VecDeque,
    io::{self, Write},
    path::Path,
    process::{Child, Command},
};
pub const MAX: usize = 8 * 1024 * 1024;
const POOL: usize = 32_000_000;
#[derive(Default)]
pub struct Decoder {
    bytes: Vec<u8>,
    discard: bool,
    used: usize,
    records: VecDeque<Image>,
}
pub struct Image {
    file: tempfile::NamedTempFile,
    width: u32,
    height: u32,
    charge: usize,
}
impl Image {
    pub(crate) fn dimensions(&self) -> (u32, u32) {
        (self.width, self.height)
    }
    pub fn label(&self, en: bool) -> String {
        let (w, h) = (self.width, self.height);
        if en {
            format!("[image {w}×{h} · open]")
        } else {
            format!("[изображение {w}×{h} · открыть]")
        }
    }
    pub fn path(&self) -> io::Result<&Path> {
        let p = self.file.path();
        let m = p.symlink_metadata()?;
        if !m.is_file() || m.len() != self.file.as_file().metadata()?.len() {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let actual = self.file.as_file().metadata()?;
            if m.ino() != actual.ino() || m.dev() != actual.dev() {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
        }
        Ok(p)
    }
    pub fn open(&self) -> io::Result<Child> {
        let program = if cfg!(target_os = "macos") {
            "/usr/bin/open"
        } else if cfg!(windows) {
            "explorer.exe"
        } else {
            "xdg-open"
        };
        Command::new(program).arg(self.path()?).spawn()
    }
}
impl Decoder {
    pub(crate) fn latest(&self) -> Option<&Image> {
        self.records.back()
    }
    /// Feed the encoded body only. Once oversized, drain until the protocol terminator.
    pub fn push(&mut self, chunk: &[u8]) {
        if self.discard {
            return;
        }
        if chunk.len() > MAX - self.bytes.len() {
            self.bytes.clear();
            self.discard = true
        } else {
            self.bytes.extend_from_slice(chunk)
        }
    }
    pub fn finish_png(&mut self) -> io::Result<Option<&Image>> {
        if std::mem::take(&mut self.discard) {
            return Ok(None);
        }
        let encoded = std::mem::take(&mut self.bytes);
        let Ok(data) = STANDARD.decode(encoded) else {
            return Ok(None);
        };
        if !data.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR") || data.len() < 33 {
            return Ok(None);
        }
        let width = u32::from_be_bytes(data[16..20].try_into().unwrap());
        let height = u32::from_be_bytes(data[20..24].try_into().unwrap());
        let pixels = u64::from(width) * u64::from(height);
        if !(1..=8_000_000).contains(&pixels) {
            return Ok(None);
        }
        let charge = data.len().max(pixels as usize * 4);
        while self.used + charge > POOL || self.records.len() >= 256 {
            if let Some(old) = self.records.pop_front() {
                self.used -= old.charge
            } else {
                return Ok(None);
            }
        }
        let mut file = tempfile::Builder::new().suffix(".png").tempfile()?;
        file.write_all(&data)?;
        file.flush()?;
        self.used += charge;
        self.records.push_back(Image {
            file,
            width,
            height,
            charge,
        });
        Ok(self.records.back())
    }
}
#[test]
fn bounds() {
    let mut d = Decoder::default();
    for _ in 0..1025 {
        d.push(&[0; 8192])
    }
    assert!(d.finish_png().unwrap().is_none());
    let data=STANDARD.decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+jRZkAAAAASUVORK5CYII=").unwrap();
    let mut bad = data.clone();
    bad[16..24].fill(255);
    d.push(STANDARD.encode(bad).as_bytes());
    assert!(d.finish_png().unwrap().is_none());
    d.push(STANDARD.encode(data).as_bytes());
    let i = d.finish_png().unwrap().unwrap();
    assert_eq!(i.label(true), "[image 1×1 · open]");
    assert!(i.path().unwrap().exists())
}

/// One private directory per session. Never accept a client-supplied path.
#[derive(Default)]
pub(super) struct Pastes {
    dir: Option<tempfile::TempDir>,
    pending: Option<(String, tempfile::NamedTempFile)>,
    used: usize,
}
impl Pastes {
    pub fn upload(&mut self, p: &serde_json::Value) -> io::Result<serde_json::Value> {
        let invalid = io::ErrorKind::InvalidData;
        let bytes = STANDARD
            .decode(p["data"].as_str().ok_or(invalid)?)
            .map_err(|_| invalid)?;
        if bytes.is_empty() || self.used + bytes.len() > 128 * 1024 * 1024 {
            return Err(invalid.into());
        }
        if p["upload"].is_null() {
            if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
                return Err(invalid.into());
            }
            if self.dir.is_none() {
                self.dir = Some(tempfile::tempdir()?)
            }
            self.pending = Some((
                super::bridge::nonce()?,
                tempfile::Builder::new()
                    .suffix(".png")
                    .tempfile_in(self.dir.as_ref().unwrap())?,
            ));
        }
        let (key, f) = self.pending.as_mut().ok_or(invalid)?;
        if !p["upload"].is_null() && p["upload"] != *key
            || f.as_file().metadata()?.len() + bytes.len() as u64 > 16 * 1024 * 1024
        {
            return Err(invalid.into());
        }
        f.write_all(&bytes)?;
        self.used += bytes.len();
        if p["last"] != true {
            return Ok(serde_json::json!({"upload":key}));
        }
        let (_, path) = self.pending.take().unwrap().1.keep()?;
        Ok(serde_json::json!({"path":path}))
    }
}
