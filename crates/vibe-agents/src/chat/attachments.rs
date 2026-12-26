#![deny(unsafe_code)]
use base64::{Engine, engine::general_purpose::STANDARD};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    time::SystemTime,
};
use tempfile::NamedTempFile;
pub const MAX: usize = 50 * 1024 * 1024;
fn invalid() -> io::Error {
    io::ErrorKind::InvalidData.into()
}
pub fn filename(raw: &str) -> String {
    let clean: String = raw
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .chars()
        .filter(|c| !c.is_control() && !"<>:\"|?*".contains(*c))
        .collect();
    let name = clean.trim_matches([' ', '.']);
    if name.is_empty() {
        return "attachment".into();
    }
    let (stem, ext) = name
        .rsplit_once('.')
        .filter(|(_, e)| e.len() <= 16)
        .map_or((name, String::new()), |(s, e)| (s, format!(".{e}")));
    let key = stem
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    let reserved = matches!(key.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (key.len() == 4
            && (key.starts_with("COM") || key.starts_with("LPT"))
            && key.as_bytes()[3].is_ascii_digit());
    let mut s = if reserved {
        "_".to_owned()
    } else {
        String::new()
    };
    for c in stem.chars() {
        if s.len() + c.len_utf8() > 200 {
            break;
        }
        s.push(c)
    }
    format!("{}{ext}", s.trim_end_matches([' ', '.']))
}
pub fn message_ok(files: &[(usize, bool)]) -> bool {
    let mut images = 0;
    let mut total = 0;
    files.iter().all(|&(size, image)| {
        if size > MAX {
            return false;
        }
        if image {
            images += 1;
            total += size;
        }
        images <= 20 && total <= 64 * 1024 * 1024
    })
}
fn dir(path: &Path) -> io::Result<()> {
    match fs::create_dir(path) {
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists && path.symlink_metadata()?.is_dir() => {
            Ok(())
        }
        r => r,
    }
}
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct Paste {
    pub caller: String,
    pub session: String,
    pub id: String,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Protocol {
    Chunk,
    Stream,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Start(u64),
    Progress(usize),
    End(PathBuf),
}
struct Upload {
    key: Paste,
    file: Option<NamedTempFile>,
    folder: PathBuf,
    name: String,
    size: usize,
    offset: usize,
    last: u64,
    mode: Protocol,
    digest: Sha256,
}
impl Drop for Upload {
    fn drop(&mut self) {
        drop(self.file.take());
        let _ = fs::remove_dir(&self.folder);
    }
}
impl Upload {
    fn expired(&self, now: u64) -> bool {
        now.saturating_sub(self.last)
            >= if self.mode == Protocol::Stream {
                60000
            } else {
                300000
            }
    }
}
/// One serialized owner per host. Appends are synchronous (one outstanding
/// frame per upload); a new generation fences late disconnects and writes.
pub struct Store {
    root: PathBuf,
    next: u64,
    active: HashMap<u64, Upload>,
    done: HashMap<Paste, PathBuf>,
    content: HashMap<String, PathBuf>,
}
impl Store {
    pub fn new(state: &Path) -> io::Result<Self> {
        let root = state.join("attachments");
        dir(&root)?;
        Ok(Self {
            root,
            next: 0,
            active: HashMap::new(),
            done: HashMap::new(),
            content: HashMap::new(),
        })
    }
    pub fn expire(&mut self, now: u64) {
        self.active.retain(|_, u| !u.expired(now))
    }
    pub fn start(
        &mut self,
        key: Paste,
        name: &str,
        size: usize,
        mode: Protocol,
        now: u64,
    ) -> io::Result<Event> {
        self.expire(now);
        if let Some(path) = self.done.get(&key) {
            return Ok(Event::End(path.clone()));
        }
        self.active.retain(|_, u| u.key != key);
        if size > MAX || self.active.len() >= 8 {
            return Err(invalid());
        }
        let tmp = tempfile::Builder::new()
            .prefix("pending-")
            .tempdir_in(&self.root)?;
        let file = tempfile::Builder::new()
            .prefix(".part-")
            .tempfile_in(tmp.path())?;
        let folder = tmp.keep();
        self.next += 1;
        self.active.insert(
            self.next,
            Upload {
                key,
                file: Some(file),
                folder,
                name: filename(name),
                size,
                offset: 0,
                last: now,
                mode,
                digest: Sha256::new(),
            },
        );
        Ok(Event::Start(self.next))
    }
    pub fn abort(&mut self, key: &Paste, id: u64) {
        if self.active.get(&id).is_some_and(|u| &u.key == key) {
            self.active.remove(&id);
        }
    }
    pub fn disconnect(&mut self, caller: &str) {
        self.active.retain(|_, u| u.key.caller != caller)
    }
    fn take(&mut self, key: &Paste, id: u64) -> io::Result<Upload> {
        if self.active.get(&id).is_none_or(|u| &u.key != key) {
            return Err(invalid());
        }
        self.active.remove(&id).ok_or_else(invalid)
    }
    pub fn base64(
        &mut self,
        key: &Paste,
        id: u64,
        offset: usize,
        data: &str,
        now: u64,
    ) -> io::Result<Event> {
        if data.len() <= 512 * 1024
            && self
                .active
                .get(&id)
                .is_some_and(|u| u.mode == Protocol::Chunk)
            && let Ok(bytes) = STANDARD.decode(data)
        {
            return self.append(key, id, offset, &bytes, now);
        }
        self.abort(key, id);
        Err(invalid())
    }
    pub fn append(
        &mut self,
        key: &Paste,
        id: u64,
        offset: usize,
        data: &[u8],
        now: u64,
    ) -> io::Result<Event> {
        let mut u = self.take(key, id)?;
        let left = u.size - u.offset;
        if u.expired(now)
            || u.offset != offset
            || data.is_empty()
            || data.len() > left
            || data.len() > 384 * 1024
            || (u.mode == Protocol::Stream && data.len() != left.min(256 * 1024))
        {
            return Err(invalid());
        }
        u.file.as_mut().ok_or_else(invalid)?.write_all(data)?;
        u.digest.update(data);
        u.last = now;
        u.offset += data.len();
        self.active.insert(id, u);
        Ok(Event::Progress(offset + data.len()))
    }
    pub fn commit(
        &mut self,
        key: &Paste,
        id: u64,
        now: u64,
        day: Option<u64>,
    ) -> io::Result<Event> {
        let mut u = self.take(key, id)?;
        if u.expired(now) || u.size != u.offset {
            return Err(invalid());
        }
        let digest = format!("{:x}", u.digest.clone().finalize());
        let address = day.map_or(digest.clone(), |d| format!("{d}-{digest}"));
        let path = if let Some(existing) = self.content.get(&address) {
            existing.clone()
        } else {
            let mut file = u.file.take().ok_or_else(invalid)?;
            file.as_file().sync_all()?;
            let folder = self.root.join(&address);
            fs::create_dir(&folder)?;
            let path = folder.join(&u.name);
            let mut retries = 3;
            loop {
                match file.persist_noclobber(&path) {
                    Ok(_) => break,
                    Err(e)
                        if cfg!(windows)
                            && retries > 0
                            && e.error.kind() == io::ErrorKind::PermissionDenied =>
                    {
                        file = e.file;
                        retries -= 1;
                        std::thread::sleep(std::time::Duration::from_millis(30));
                    }
                    Err(e) => {
                        let _ = fs::remove_dir(folder);
                        return Err(e.error);
                    }
                }
            }
            self.content.insert(address, path.clone());
            path
        };
        self.done.insert(key.clone(), path.clone());
        Ok(Event::End(path))
    }
    /// Custody must include journal and external claims; an error stops the pass.
    pub fn sweep(
        &mut self,
        now: SystemTime,
        mut claimed: impl FnMut(&Path) -> io::Result<bool>,
    ) -> io::Result<usize> {
        let mut removed = 0;
        for entry in fs::read_dir(&self.root)? {
            let entry = entry?;
            let folder = entry.path();
            if !entry.file_type()?.is_dir() || self.active.values().any(|u| u.folder == folder) {
                continue;
            }
            let name = entry.file_name();
            let name = name.to_string_lossy();
            let part = name.starts_with("pending-");
            let hash = name.rsplit('-').next().unwrap_or_default();
            if !part && !(hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit())) {
                continue;
            }
            let mut entries = fs::read_dir(&folder)?;
            let Some(file) = entries.next().transpose()? else {
                continue;
            };
            if entries.next().is_some()
                || !file.file_type()?.is_file()
                || (part && !file.file_name().to_string_lossy().starts_with(".part-"))
            {
                continue;
            }
            let path = file.path();
            let modified = file
                .metadata()?
                .modified()?
                .max(entry.metadata()?.modified()?);
            if now.duration_since(modified).unwrap_or_default().as_secs()
                <= if part { 3600 } else { 604800 }
                || claimed(&path)?
            {
                continue;
            }
            fs::remove_file(&path)?;
            self.done.retain(|_, p| p != &path);
            self.content.retain(|_, p| p != &path);
            fs::remove_dir(folder)?;
            removed += 1;
        }
        Ok(removed)
    }
}
pub const SCRATCH_ENV: &str = "VIBE_CHAT_SCRATCH_DIR";
pub fn scratch(state: &Path, session: &str) -> io::Result<PathBuf> {
    let root = state.join("chat-scratch");
    dir(&root)?;
    let path = root.join(&format!("{:x}", Sha256::digest(session))[..32]);
    dir(&path)?;
    Ok(path)
}
pub fn read_image(state: &Path, session: &str, name: &str) -> io::Result<Vec<u8>> {
    if filename(name) != name {
        return Err(invalid());
    }
    let path = scratch(state, session)?.join(name);
    let meta = path.symlink_metadata()?;
    if !meta.is_file() || meta.len() > MAX as u64 {
        return Err(invalid());
    }
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(MAX as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > MAX {
        return Err(invalid());
    }
    super::media::dimensions(&bytes).map_err(|_| invalid())?;
    Ok(bytes)
}
