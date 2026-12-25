#![deny(unsafe_code)]
use std::{
    collections::{HashMap, HashSet},
    io,
    sync::Mutex,
    time::{Duration, Instant},
};
#[cfg(target_os = "linux")]
pub(super) fn process_name(pid: i32) -> io::Result<String> {
    let raw = std::fs::read(format!("/proc/{pid}/comm"))?;
    clean_name(&String::from_utf8_lossy(&raw))
}

#[cfg(any(target_os = "linux", target_os = "macos", windows))]
fn clean_name(name: &str) -> io::Result<String> {
    let name: String = name.chars().filter(|c| !c.is_control()).collect();
    if name.trim().is_empty() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(name)
}

#[cfg(target_os = "macos")]
#[specmark::spec(
    deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
    reason = "unsafe-gate: borrow fixed output storage for libproc process name lookup"
)]
#[allow(unsafe_code)]
pub(super) fn process_name(pid: i32) -> io::Result<String> {
    #[link(name = "proc")]
    #[allow(unsafe_code)]
    unsafe extern "C" {
        fn proc_name(pid: i32, buf: *mut std::ffi::c_void, size: u32) -> i32;
    }
    let mut buf = [0u8; 1024];
    // SAFETY: libproc writes at most the supplied capacity during this call.
    let n = unsafe { proc_name(pid, buf.as_mut_ptr().cast(), buf.len() as u32) };
    if n <= 0 {
        return Err(io::Error::last_os_error());
    }
    clean_name(&String::from_utf8_lossy(&buf[..n as usize]))
}

#[cfg(windows)]
#[specmark::spec(
    deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
    reason = "unsafe-gate: enumerate process entries using an owned ToolHelp snapshot"
)]
#[allow(unsafe_code)]
pub(super) fn process_name(pid: u32) -> io::Result<String> {
    use std::os::windows::io::{FromRawHandle, OwnedHandle};
    use windows_sys::Win32::{
        Foundation::{ERROR_NO_MORE_FILES, INVALID_HANDLE_VALUE},
        System::Diagnostics::ToolHelp::*,
    };
    let mut root = None;
    // SAFETY: the snapshot remains owned throughout enumeration and the entry
    // is initialized with its ABI size. No entry pointers escape the loop.
    unsafe {
        let raw = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if raw == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        let _snapshot = OwnedHandle::from_raw_handle(raw);
        let mut entry = PROCESSENTRY32W::default();
        entry.dwSize = size_of_val(&entry) as u32;
        let mut ok = Process32FirstW(raw, &mut entry);
        while ok != 0 {
            // ConPTY has no foreground group. Prefer a direct child to the shell.
            if entry.th32ParentProcessID == pid || entry.th32ProcessID == pid {
                let exe = entry
                    .szExeFile
                    .split(|&u| u == 0)
                    .next()
                    .unwrap_or_default();
                let name = clean_name(&String::from_utf16_lossy(exe))?;
                if entry.th32ParentProcessID == pid {
                    return Ok(name);
                }
                root = Some(name);
            }
            ok = Process32NextW(raw, &mut entry);
        }
        let error = io::Error::last_os_error();
        if error.raw_os_error() != Some(ERROR_NO_MORE_FILES as i32) {
            return Err(error);
        }
    }
    root.ok_or_else(|| io::ErrorKind::NotFound.into())
}

#[derive(Debug, Clone)]
pub struct Process {
    pub pid: u32,
    pub parent: u32,
    pub group: u32,
    pub session: u32,
    pub tty: i64,
    pub foreground: i64,
    pub started: u64,
    pub zombie: bool,
    pub name: String,
}
#[cfg(target_os = "linux")]
fn parse(raw: &str) -> Option<Process> {
    let (pid, rest) = raw.split_once(" (")?;
    let (name, fields) = rest.rsplit_once(") ")?;
    let f: Vec<_> = fields.split_ascii_whitespace().collect();
    if f.len() < 20 {
        return None;
    }
    Some(Process {
        pid: pid.parse().ok()?,
        parent: f[1].parse().ok()?,
        group: f[2].parse().ok()?,
        session: f[3].parse().ok()?,
        tty: f[4].parse().ok()?,
        foreground: f[5].parse().ok()?,
        started: f[19].parse().ok()?,
        zombie: f[0] == "Z",
        name: name.chars().filter(|c| !c.is_control()).collect(),
    })
}
#[derive(Clone)]
pub struct Table {
    pub captured: Instant,
    pub rows: Vec<Process>,
}
impl Table {
    #[cfg(target_os = "linux")]
    pub fn capture() -> io::Result<Self> {
        let captured = Instant::now();
        let mut rows = Vec::new();
        for entry in std::fs::read_dir("/proc")? {
            let e = entry?;
            if e.file_name().to_string_lossy().parse::<u32>().is_err() {
                continue;
            }
            match std::fs::read_to_string(e.path().join("stat")) {
                Ok(raw) => rows.push(parse(&raw).ok_or(io::ErrorKind::InvalidData)?),
                Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                Err(e) => return Err(e),
            }
        }
        if rows.is_empty() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(Self { captured, rows })
    }
    pub fn descendants(&self, pid: u32) -> HashSet<u32> {
        let mut children = HashMap::<u32, Vec<u32>>::new();
        for p in &self.rows {
            children.entry(p.parent).or_default().push(p.pid)
        }
        let mut todo = vec![pid];
        let mut seen = HashSet::new();
        while let Some(n) = todo.pop() {
            if seen.insert(n)
                && let Some(kids) = children.remove(&n)
            {
                todo.extend(kids)
            }
        }
        seen.remove(&pid);
        seen
    }
    pub fn work(&self, pid: u32) -> io::Result<Option<String>> {
        let root = self
            .rows
            .iter()
            .find(|p| p.pid == pid && p.session == pid && p.tty != 0 && !p.zombie)
            .ok_or(io::ErrorKind::NotFound)?;
        if root.foreground <= 0 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let other = self
            .rows
            .iter()
            .filter(|p| p.session == pid && p.pid != pid && !p.zombie)
            .min_by_key(|p| i64::from(p.group) != root.foreground);
        if let Some(p) = other {
            return Ok(Some(p.name.clone()));
        }
        if root.foreground != i64::from(pid) {
            return Err(io::ErrorKind::NotFound.into());
        }
        Ok(None)
    }
}
#[derive(Default)]
pub struct Cache(Mutex<Option<Table>>);
impl Cache {
    pub fn snapshot(
        &self,
        after: Instant,
        ttl: Duration,
        capture: impl FnOnce() -> io::Result<Table>,
    ) -> io::Result<Table> {
        let mut slot = self.0.lock().map_err(|_| io::ErrorKind::Other)?;
        if let Some(t) = slot.as_ref()
            && t.captured >= after
            && t.captured.elapsed() <= ttl
        {
            return Ok(t.clone());
        }
        let t = capture()?;
        if t.captured < after || t.rows.is_empty() {
            return Err(io::Error::other("stale_process_snapshot"));
        }
        *slot = Some(t.clone());
        Ok(t)
    }
}
#[cfg(all(test, target_os = "linux"))]
#[test]
fn identity() {
    let mut t = Table::capture().unwrap();
    let pid = std::process::id();
    assert!(t.rows.iter().any(|p| p.pid == pid && p.started > 0));
    let mut p = t.rows.remove(0);
    p.pid = 1;
    p.parent = 2;
    let mut q = p.clone();
    q.pid = 2;
    q.parent = 1;
    t.rows = vec![p, q];
    assert_eq!(t.descendants(1), HashSet::from([2]));
    assert!(
        Cache::default()
            .snapshot(Instant::now(), Duration::ZERO, || Ok(t))
            .is_err()
    )
}
