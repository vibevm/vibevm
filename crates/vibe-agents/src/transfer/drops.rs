#![deny(unsafe_code)]
use std::{
    collections::VecDeque,
    fs::{self, File, Metadata},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::{Condvar, Mutex},
    time::{Duration, Instant},
};
use tempfile::NamedTempFile;
const IMAGE_LIMIT: u64 = 50 * 1024 * 1024;
#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    TooManyPaths,
    PathsTooLarge,
    Busy,
    TimedOut,
    Cancelled,
    SourceChanged,
    Missing,
    TooLarge,
    Denied,
    Invalid,
    Untrusted,
    Failure,
    Unsupported,
}
impl From<io::Error> for Refusal {
    fn from(e: io::Error) -> Self {
        match e.kind() {
            io::ErrorKind::NotFound => Self::Missing,
            io::ErrorKind::PermissionDenied => Self::Denied,
            _ => Self::Failure,
        }
    }
}
type Result<T> = std::result::Result<T, Refusal>;
#[derive(Default)]
struct State {
    active: usize,
    next: u64,
    waiting: VecDeque<u64>,
}
#[derive(Default)]
struct Gate {
    state: Mutex<State>,
    changed: Condvar,
}
struct Permit<'a>(&'a Gate);
impl Drop for Permit<'_> {
    fn drop(&mut self) {
        let mut s = self.0.state.lock().unwrap();
        s.active -= 1;
        self.0.changed.notify_all();
    }
}
struct Deadline<'a> {
    start: Instant,
    alive: &'a dyn Fn() -> bool,
}
impl Deadline<'_> {
    fn check(&self) -> Result<()> {
        if !(self.alive)() {
            Err(Refusal::Cancelled)
        } else if self.start.elapsed() >= Duration::from_secs(120) {
            Err(Refusal::TimedOut)
        } else {
            Ok(())
        }
    }
}
impl Gate {
    fn acquire(&self, slots: usize, waiting: usize, d: &Deadline<'_>) -> Result<Permit<'_>> {
        d.check()?;
        let mut s = self.state.lock().unwrap();
        if s.active + s.waiting.len() >= slots + waiting {
            return Err(Refusal::Busy);
        }
        let id = s.next;
        s.next = s.next.wrapping_add(1);
        s.waiting.push_back(id);
        loop {
            if s.active < slots && s.waiting.front() == Some(&id) {
                s.waiting.pop_front();
                s.active += 1;
                self.changed.notify_all();
                return Ok(Permit(self));
            }
            let (guard, _) = self
                .changed
                .wait_timeout(s, Duration::from_millis(25))
                .unwrap();
            drop(guard);
            let status = d.check();
            s = self.state.lock().unwrap();
            if let Err(e) = status {
                s.waiting.retain(|v| *v != id);
                self.changed.notify_all();
                return Err(e);
            }
        }
    }
}
fn signature(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        Some("jpg")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("gif")
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Some("webp")
    } else if bytes.starts_with(b"BM") {
        Some("bmp")
    } else {
        None
    }
}
fn same(a: &Metadata, b: &Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if a.dev() != b.dev() || a.ino() != b.ino() {
            return false;
        }
    }
    a.len() == b.len()
        && a.modified().ok() == b.modified().ok()
        && a.created().ok() == b.created().ok()
}
fn copy_checked(src: &Path, dir: &Path, image: bool, d: &Deadline<'_>) -> Result<NamedTempFile> {
    d.check()?;
    let before = fs::symlink_metadata(src)?;
    if !before.is_file() {
        return Err(Refusal::Invalid);
    }
    if image && before.len() > IMAGE_LIMIT {
        return Err(Refusal::TooLarge);
    }
    let mut file = File::open(src)?;
    if !same(&before, &file.metadata()?) {
        return Err(Refusal::SourceChanged);
    }
    let ext = src
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let suffix =
        if ext.len() <= 16 && !ext.is_empty() && ext.bytes().all(|c| c.is_ascii_alphanumeric()) {
            format!(".{ext}")
        } else {
            String::new()
        };
    let mut dest = tempfile::Builder::new()
        .prefix("drop-")
        .suffix(&suffix)
        .tempfile_in(dir)?;
    let mut buf = [0; 65536];
    let mut bytes = 0;
    let mut header = Vec::new();
    loop {
        d.check()?;
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        bytes += n as u64;
        if image && bytes > IMAGE_LIMIT {
            return Err(Refusal::TooLarge);
        }
        if bytes > before.len() {
            return Err(Refusal::SourceChanged);
        }
        header.extend_from_slice(&buf[..n.min(12 - header.len())]);
        dest.write_all(&buf[..n])?;
    }
    if bytes != before.len()
        || !same(
            &before,
            &fs::symlink_metadata(src).map_err(|_| Refusal::SourceChanged)?,
        )
    {
        return Err(Refusal::SourceChanged);
    }
    if image {
        let actual = signature(&header).ok_or(Refusal::Invalid)?;
        if actual != ext && !(actual == "jpg" && ext == "jpeg") {
            return Err(Refusal::Invalid);
        }
    }
    d.check()?;
    Ok(dest)
}
/// Keep one instance per store; call blocking operations on the host I/O pool.
#[derive(Default)]
pub struct ImageStore {
    gate: Gate,
}
impl ImageStore {
    pub fn store(
        &self,
        src: &Path,
        dir: &Path,
        trusted: bool,
        alive: impl Fn() -> bool,
    ) -> Result<PathBuf> {
        if !trusted {
            return Err(Refusal::Untrusted);
        }
        let deadline = Deadline {
            start: Instant::now(),
            alive: &alive,
        };
        let _permit = self.gate.acquire(8, 64, &deadline)?;
        fs::create_dir_all(dir)?;
        let root = dir.canonicalize()?;
        let path = src.canonicalize()?;
        if path.starts_with(&root) {
            let meta = fs::symlink_metadata(src)?;
            if !meta.is_file() {
                return Err(Refusal::Invalid);
            }
            if meta.len() > IMAGE_LIMIT {
                return Err(Refusal::TooLarge);
            }
            let mut header = Vec::new();
            File::open(&path)?.take(12).read_to_end(&mut header)?;
            let actual = signature(&header).ok_or(Refusal::Invalid)?;
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase();
            if ext != actual && !(actual == "jpg" && ext == "jpeg") {
                return Err(Refusal::Invalid);
            }
            return Ok(path);
        }
        let dest = copy_checked(src, &root, true, &deadline)?;
        Ok(dest.keep().map_err(|e| Refusal::from(e.error))?.1)
    }
}
#[derive(Default)]
pub struct DragQueue {
    gate: Gate,
}
impl DragQueue {
    /// Returned handles own temporary files until upload/paste finishes.
    pub fn prepare(
        &self,
        paths: &[String],
        dir: &Path,
        trusted: bool,
        session: &mut super::paths::SessionPaths,
        approve: impl FnMut(&str) -> bool,
        ephemeral: impl Fn(&Path) -> bool,
        alive: impl Fn() -> bool,
    ) -> Result<Vec<(PathBuf, Option<NamedTempFile>)>> {
        session.validate(paths, trusted, approve)?;
        let d = Deadline {
            start: Instant::now(),
            alive: &alive,
        };
        let mut permit = None;
        let mut result = vec![];
        for s in paths {
            d.check()?;
            let src = Path::new(s);
            if !ephemeral(src) {
                result.push((src.into(), None));
                continue;
            }
            if permit.is_none() {
                permit = Some(self.gate.acquire(1, 7, &d)?);
                fs::create_dir_all(dir)?;
            }
            let tmp = copy_checked(src, dir, false, &d)?;
            result.push((tmp.path().into(), Some(tmp)))
        }
        Ok(result)
    }
}
/// Issued by the host at drag start. Dropping this grant ends the drag.
pub struct DragGrant {
    token: [u8; 32],
    host: String,
    runtime: String,
}
impl DragGrant {
    pub fn issue(host: String, runtime: String) -> Result<Self> {
        if host.len().saturating_add(runtime.len()) > 4096 {
            return Err(Refusal::Invalid);
        }
        let mut token = [0; 32];
        getrandom::fill(&mut token).map_err(|_| Refusal::Failure)?;
        Ok(Self {
            token,
            host,
            runtime,
        })
    }
    pub fn token(&self) -> [u8; 32] {
        self.token
    }
    pub fn consume(self, token: [u8; 32], host: &str, runtime: &str) -> Result<()> {
        if self.token != token || self.host != host || self.runtime != runtime {
            return Err(Refusal::Untrusted);
        }
        Ok(())
    }
}
/// A runtime stores the bytes on the destination host, returning its native path.
/// A plain remote shell cannot receive a local temporary path.
pub fn paste_image(
    bytes: &[u8],
    width: u32,
    height: u32,
    distro: Option<&str>,
    runtime: Option<&mut dyn FnMut(&[u8], &str) -> Result<String>>,
) -> Result<String> {
    let save = runtime.ok_or(Refusal::Unsupported)?;
    vibe_mux::clipboard::image::ImageSize::admit(
        width,
        height,
        bytes.len(),
        bytes.len().div_ceil(3).saturating_mul(4),
    )
    .ok_or(Refusal::TooLarge)?;
    let ext = signature(bytes).ok_or(Refusal::Invalid)?;
    let path = save(bytes, ext)?;
    let path = distro.map_or_else(|| path.clone(), |d| super::paths::wsl_path(&path, d));
    if path.is_empty() || path.chars().any(char::is_control) {
        return Err(Refusal::Invalid);
    }
    Ok(format!("\x1b[200~{path}\x1b[201~"))
}
#[test]
fn runtime_boundary() {
    let grant = DragGrant::issue("a".into(), "b".into()).unwrap();
    let token = grant.token();
    assert_eq!(grant.consume(token, "other", "b"), Err(Refusal::Untrusted));
    assert_eq!(
        paste_image(&[], 1, 1, None, None),
        Err(Refusal::Unsupported)
    );
    assert_eq!(
        paste_image(
            b"GIF89a",
            1,
            1,
            Some("ubuntu"),
            Some(&mut |_, _| Ok(r"C:\temp\a.gif".into()))
        )
        .unwrap(),
        "\x1b[200~/mnt/c/temp/a.gif\x1b[201~"
    );
}
#[test]
fn store() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("a.jpg");
    let root = dir.path().join("store");
    let store = ImageStore::default();
    fs::write(&src, b"oops").unwrap();
    assert_eq!(
        store.store(&src, &root, true, || true),
        Err(Refusal::Invalid)
    );
    fs::write(&src, b"\xff\xd8\xffdata").unwrap();
    let dst = store.store(&src, &root, true, || true).unwrap();
    fs::remove_file(src).unwrap();
    assert_eq!(store.store(&dst, &root, true, || true).unwrap(), dst);
    assert_eq!(fs::read_dir(root).unwrap().count(), 1)
}
#[test]
fn capacity() {
    let g = Gate::default();
    let mut d = Deadline {
        start: Instant::now(),
        alive: &|| true,
    };
    let p = g.acquire(1, 0, &d).unwrap();
    assert!(matches!(g.acquire(1, 0, &d), Err(Refusal::Busy)));
    drop(p);
    assert!(g.acquire(1, 0, &d).is_ok());
    d.start -= Duration::from_secs(120);
    assert!(matches!(d.check(), Err(Refusal::TimedOut)));
}
