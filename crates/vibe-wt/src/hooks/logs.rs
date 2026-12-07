//! One serialized rolling sink for both pipe drains; continue draining on writer errors.
use super::{ledger, protocol::invalid};
use crate::error::{WtError, WtResult};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    thread,
};
const SIZE: usize = 1024 * 1024;
pub(super) struct Sink {
    dir: PathBuf,
    seq: u64,
    used: usize,
    file: Option<fs::File>,
    pub lost: u64,
}
impl Sink {
    pub(super) fn new(dir: &Path) -> Self {
        Self {
            dir: dir.into(),
            seq: 0,
            used: 0,
            file: None,
            lost: 0,
        }
    }
    fn append(&mut self, mut b: &[u8]) -> WtResult<()> {
        while !b.is_empty() {
            if self.used == SIZE {
                self.file = None;
                self.seq += 1;
                self.used = 0;
            }
            if self.file.is_none() {
                if self.seq >= 4 {
                    fs::remove_file(self.dir.join(format!("log-{}", self.seq - 4)))
                        .map_err(|e| WtError::io(&self.dir, e))?;
                    self.lost += SIZE as u64;
                }
                let p = self.dir.join(format!("log-{}", self.seq));
                self.file = Some(fs::File::create_new(&p).map_err(|e| WtError::io(p, e))?);
            }
            let n = (SIZE - self.used).min(b.len());
            if let Some(f) = &mut self.file {
                f.write_all(&b[..n])
                    .map_err(|e| WtError::io(&self.dir, e))?;
            }
            self.used += n;
            b = &b[n..];
        }
        Ok(())
    }
}
pub(super) fn drain(
    mut r: impl Read + Send + 'static,
    sink: Arc<Mutex<Sink>>,
) -> thread::JoinHandle<WtResult<()>> {
    thread::spawn(move || {
        let mut buf = [0; 8192];
        let mut result = Ok(());
        loop {
            let n = match r.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(WtError::io("hook pipe", e)),
            };
            if result.is_ok() {
                result = sink
                    .lock()
                    .map_err(|_| invalid("log writer poisoned"))
                    .and_then(|mut s| s.append(&buf[..n]));
            }
        }
        result
    })
}
pub(super) fn display(dir: &Path, cursor: &mut u64, out: &mut impl Write) -> WtResult<()> {
    let mut seqs = Vec::new();
    for entry in fs::read_dir(dir).map_err(|e| WtError::io(dir, e))? {
        if let Some(n) = entry
            .map_err(|e| WtError::io(dir, e))?
            .file_name()
            .to_str()
            .and_then(|s| s.strip_prefix("log-"))
            .and_then(|s| s.parse::<u64>().ok())
        {
            seqs.push(n);
        }
    }
    seqs.sort_unstable();
    for n in seqs {
        let start = n
            .checked_mul(SIZE as u64)
            .ok_or_else(|| invalid("bad log segment"))?;
        let off = (*cursor).saturating_sub(start);
        if off >= SIZE as u64 {
            continue;
        }
        let p = dir.join(format!("log-{n}"));
        let mut f = match ledger::open(&p, false) {
            Ok(f) => f,
            Err(WtError::Io { source, .. }) if source.kind() == std::io::ErrorKind::NotFound => {
                continue;
            }
            Err(e) => return Err(e),
        };
        use std::io::Seek;
        f.seek(std::io::SeekFrom::Start(off))
            .map_err(|e| WtError::io(&p, e))?;
        let mut data = Vec::new();
        f.take(SIZE as u64 - off)
            .read_to_end(&mut data)
            .map_err(|e| WtError::io(&p, e))?;
        if *cursor < start {
            writeln!(out, "[{} earlier bytes rotated]", start - *cursor)
                .map_err(|e| WtError::io("logs", e))?;
        }
        let rendered: String = String::from_utf8_lossy(&data)
            .chars()
            .flat_map(|ch| {
                if ch != '\n'
                    && (ch.is_control()
                        || matches!(ch,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
                {
                    ch.escape_default().collect::<Vec<_>>()
                } else {
                    vec![ch]
                }
            })
            .collect();
        out.write_all(rendered.as_bytes())
            .map_err(|e| WtError::io("logs", e))?;
        *cursor = start + off + data.len() as u64;
    }
    Ok(())
}
