#![deny(unsafe_code)]
use base64::{Engine, engine::general_purpose::STANDARD};
use std::io::{self, Write};
/// One private directory per session. Never accept a client-supplied path.
#[derive(Default)]
pub struct Pastes {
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
                crate::nonce()?,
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
