#![deny(unsafe_code)]
use std::{
    collections::{HashMap, HashSet},
    io,
    sync::Mutex,
    time::{Duration, Instant},
};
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
