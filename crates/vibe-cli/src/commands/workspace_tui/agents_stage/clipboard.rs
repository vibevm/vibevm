#![deny(unsafe_code)]
use super::super::clipboard::ClipboardMode;
use super::{Stage, copy::MAX};
use flate2::{Compression, Crc, write::ZlibEncoder};
use std::io::{self, Write};
fn chunk(out: &mut Vec<u8>, name: &[u8; 4], data: &[u8]) {
    let mut crc = Crc::new();
    crc.update(name);
    crc.update(data);
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(name);
    out.extend_from_slice(data);
    out.extend_from_slice(&crc.sum().to_be_bytes());
}
fn png(w: usize, h: usize, rgba: &[u8]) -> io::Result<Vec<u8>> {
    if w == 0
        || h == 0
        || rgba.len() > MAX
        || w.checked_mul(h).and_then(|n| n.checked_mul(4)) != Some(rgba.len())
    {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut header = vec![];
    header.extend_from_slice(&(w as u32).to_be_bytes());
    header.extend_from_slice(&(h as u32).to_be_bytes());
    header.extend_from_slice(&[8, 6, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &header);
    let mut z = ZlibEncoder::new(Vec::new(), Compression::fast());
    for line in rgba.chunks_exact(w * 4) {
        z.write_all(&[0])?;
        z.write_all(line)?
    }
    chunk(&mut out, b"IDAT", &z.finish()?);
    chunk(&mut out, b"IEND", &[]);
    Ok(out)
}
impl Stage {
    pub(super) fn clipboard_error(&self) -> String {
        if self.ru {
            "Буфер обмена недоступен"
        } else {
            "Clipboard unavailable"
        }
        .into()
    }
    pub fn read_clipboard(&mut self, primary: bool) {
        if !self.agent {
            self.paste_hint();
            return;
        }
        let Some(id) = self.layout.current().cloned() else {
            return;
        };
        let target = self.target(&id);
        if ClipboardMode::current() != ClipboardMode::Local {
            self.status = self.clipboard_error();
            return;
        }
        let Ok(mut c) = arboard::Clipboard::new() else {
            self.status = self.clipboard_error();
            return;
        };
        #[cfg(target_os = "linux")]
        if primary {
            use arboard::{GetExtLinux, LinuxClipboardKind};
            match c.get().clipboard(LinuxClipboardKind::Primary).text() {
                Ok(text) => self.paste(&text, false),
                Err(_) => self.paste(&self.last_selection.clone(), false),
            }
            return;
        }
        #[cfg(not(target_os = "linux"))]
        if primary {
            self.paste(&self.last_selection.clone(), false);
            return;
        }
        if let Ok(text) = c.get_text()
            && !text.is_empty()
        {
            self.paste(&text, false);
            return;
        }
        if let Ok(image) = c.get_image() {
            if self.sessions[&id].local {
                if let Err(_err) = png(image.width, image.height, &image.bytes)
                    .and_then(|bytes| self.image(&target, &bytes, self.sessions[&id].wsl))
                {
                    self.status = super::sentence("image_unavailable", self.ru)
                }
            } else {
                self.status = super::sentence("source-host-mismatch", self.ru)
            }
        } else {
            self.status = self.clipboard_error()
        }
    }
}
#[test]
fn bounded_png() {
    assert!(png(usize::MAX, 4, &[]).is_err());
    let bytes = png(1, 1, &[1, 2, 3, 255]).unwrap();
    assert_eq!(&bytes[12..16], b"IHDR");
    assert_eq!(&bytes[bytes.len() - 8..bytes.len() - 4], b"IEND")
}
