#![deny(unsafe_code)]
//! Local pane state. The file lock serializes short CLI and viewer transactions.
use super::{
    Tabs,
    gate::{Agent, Gate},
};
use crate::desktop_auto::Policy;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Write},
    path::Path,
};

#[derive(Clone, Default, PartialEq)]
pub struct Settings {
    pub agents_enabled: bool,
    pub computer_enabled: bool,
    pub hidden_apps: BTreeMap<String, bool>,
}
impl Settings {
    pub fn apply_preferences(&mut self, prefs: &Value) {
        if let Some(on) = prefs["browser"]["agent_browser_use"].as_bool() {
            self.agents_enabled = on;
        }
        if let Some(on) = prefs["browser"]["computer_use"].as_bool() {
            self.computer_enabled = on;
        }
    }
    pub fn desktop(&self) -> Result<Policy, crate::desktop_auto::Error> {
        let mut policy = Policy::default();
        policy.interactive_enable(self.computer_enabled);
        for (app, hide) in &self.hidden_apps {
            policy.configure_hidden(app, *hide, true)?;
        }
        Ok(policy)
    }
}
#[derive(Default, Serialize, Deserialize)]
pub struct Session {
    pub tabs: Tabs,
    pub gate: Gate,
    pub pending: Option<(Agent, super::gate::Class, String)>,
    pub controlling: Option<Agent>,
    pub pages: BTreeMap<u64, Page>,
}
#[derive(Default, Serialize, Deserialize)]
pub struct Page {
    pub nodes: Vec<Value>,
    pub console: Capture,
    pub network: Capture,
}

/// The only insertion path cleans before retaining an event. Deserialization
/// goes through the same path even for a restored or imported session.
#[derive(Default, Serialize, Deserialize)]
#[serde(from = "Vec<Value>")]
pub struct Capture(Vec<Value>);
#[derive(Default)]
pub struct LogFilter<'a> {
    pub level: Option<&'a str>,
    pub status: Option<u16>,
    pub method: Option<&'a str>,
    pub url: Option<&'a str>,
}
impl LogFilter<'_> {
    fn matches(&self, row: &Value) -> bool {
        let text = |paths: &[&str]| paths.iter().find_map(|p| row.pointer(p)?.as_str());
        self.level.is_none_or(|level| {
            text(&[
                "/level",
                "/severity",
                "/type",
                "/params/type",
                "/params/entry/level",
            ])
            .is_some_and(|s| s.eq_ignore_ascii_case(level))
        }) && self.status.is_none_or(|status| {
            ["/status", "/response/status", "/params/response/status"]
                .iter()
                .find_map(|p| row.pointer(p))
                .is_some_and(|v| {
                    v.as_u64() == Some(u64::from(status))
                        || v.as_str().and_then(|s| s.parse().ok()) == Some(status)
                })
        }) && self.method.is_none_or(|method| {
            text(&["/request/method", "/params/request/method", "/method"])
                .is_some_and(|s| s.eq_ignore_ascii_case(method))
        }) && self.url.is_none_or(|url| {
            text(&[
                "/url",
                "/request/url",
                "/response/url",
                "/params/request/url",
                "/params/response/url",
            ])
            .is_some_and(|s| s.contains(url))
        })
    }
}
impl Capture {
    /// Match sanitized copies only: even a match count must not expose secrets.
    pub fn query(&self, filter: LogFilter<'_>, limit: Option<usize>) -> Vec<Value> {
        let mut rows: Vec<_> = self
            .0
            .iter()
            .rev()
            .cloned()
            .filter_map(|mut row| {
                super::gate::redact(&mut row);
                filter.matches(&row).then_some(row)
            })
            .take(limit.unwrap_or(1000).min(1000))
            .collect();
        rows.reverse();
        rows
    }

    pub fn push(&mut self, mut row: Value) {
        super::gate::redact(&mut row);
        self.0.push(row);
    }
}
impl std::ops::Deref for Capture {
    type Target = [Value];
    fn deref(&self) -> &[Value] {
        &self.0
    }
}
impl From<Vec<Value>> for Capture {
    fn from(rows: Vec<Value>) -> Self {
        let mut capture = Self::default();
        for row in rows {
            capture.push(row);
        }
        capture
    }
}
pub(crate) mod policy;
use policy::settings;
fn sessions(dir: &Path) -> io::Result<BTreeMap<String, Session>> {
    match fs::read(dir.join("browser.sessions")) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Default::default()),
        Err(e) => Err(e),
    }
}
pub fn read(dir: &Path, tree: &str) -> io::Result<Session> {
    let _lock = open_scrubbed(dir)?;
    let mut session = sessions(dir)?.remove(tree).unwrap_or_default();
    session
        .gate
        .enable(settings(dir, &policy::host_path()?)?.agents_enabled);
    for page in session.pages.values_mut() {
        for row in &mut page.nodes {
            super::gate::redact(row);
        }
    }
    Ok(session)
}
fn store(dir: &Path, name: &str, bytes: &[u8]) -> io::Result<()> {
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(bytes)?;
    tmp.as_file().sync_all()?;
    tmp.persist(dir.join(name))?;
    Ok(())
}
// Serialize the migration with writers. Do not treat worktree paths as
// header names: a path containing e.g. ‘key’ is still a valid map key.
fn scrub_existing_once(dir: &Path) -> io::Result<()> {
    const MARKER: &str = "browser.redacted.v1";
    if dir.join(MARKER).try_exists()? {
        return Ok(());
    }
    let mut total = 0;
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        let sessions = name == "browser.sessions";
        if !(sessions || name.starts_with("browser") && name.ends_with(".json")) {
            continue;
        }
        if !entry.file_type()?.is_file() {
            return Err(io::Error::other("invalid browser state file"));
        }
        let mut data: Value = serde_json::from_slice(&fs::read(entry.path())?)?;
        let count = if sessions {
            let trees = data
                .as_object_mut()
                .ok_or_else(|| io::Error::other("invalid browser sessions"))?;
            trees.values_mut().map(super::gate::redact_count).sum()
        } else {
            super::gate::redact_count(&mut data)
        };
        if count > 0 {
            store(dir, name, &serde_json::to_vec(&data)?)?;
            total += count;
        }
    }
    store(dir, MARKER, b"1")?;
    if total > 0 {
        eprintln!("browser redacted fields: {total}");
    }
    Ok(())
}
fn open_scrubbed(dir: &Path) -> io::Result<fs::File> {
    fs::create_dir_all(dir)?;
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let lock = options.open(dir.join("browser.lock"))?;
    lock.lock()?;
    scrub_existing_once(dir)?;
    Ok(lock)
}
pub fn transaction<T>(
    dir: &Path,
    tree: &str,
    apply: impl FnOnce(&mut Settings, &mut Session) -> T,
) -> io::Result<T> {
    transaction_at(dir, &policy::host_path()?, tree, apply)
}
pub fn transaction_at<T>(
    dir: &Path,
    path: &Path,
    tree: &str,
    apply: impl FnOnce(&mut Settings, &mut Session) -> T,
) -> io::Result<T> {
    let _lock = open_scrubbed(dir)?;
    let mut trees = sessions(dir)?;
    let mut policy = settings(dir, path)?;
    let original = policy.clone();
    let session = trees.entry(tree.into()).or_default();
    session.gate.enable(policy.agents_enabled);
    let result = apply(&mut policy, session);
    for session in trees.values_mut() {
        session.gate.enable(policy.agents_enabled);
        if !policy.agents_enabled {
            session.controlling = None;
            session.pending = None;
        }
        for page in session.pages.values_mut() {
            let tree = super::snapshot::mask(
                serde_json::json!({"nodes":page.nodes}),
                "",
                || Ok(()),
                |_, _| Err(super::Error::Retry),
            );
            page.nodes = tree
                .ok()
                .and_then(|v| v["nodes"].as_array().cloned())
                .unwrap_or_default();
            for row in page
                .console
                .0
                .iter_mut()
                .chain(&mut page.network.0)
                .chain(&mut page.nodes)
            {
                super::gate::redact(row);
            }
        }
    }
    store(dir, "browser.sessions", &serde_json::to_vec(&trees)?)?;
    if original != policy {
        policy::save(dir, path, &original, &policy)?;
    }
    Ok(result)
}

#[test]
fn first_read_scrubs_without_replacing_clean_files() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let tree = "worktree-with-session-key";
    let mut session = Session::default();
    session.pages.insert(1, Page::default());
    let mut data = serde_json::json!({(tree):session});
    data[tree]["pages"]["1"]["network"] = serde_json::json!([{"headers":{"Cookie":"private"}}]);
    let file = dir.join("browser.sessions");
    fs::write(&file, data.to_string()).unwrap();
    let clean = dir.join("browser-clean.json");
    fs::write(&clean, "[  ]").unwrap();
    assert_eq!(
        read(dir, tree).unwrap().pages[&1].network[0]["headers"]["Cookie"],
        "[redacted]"
    );
    assert!(!fs::read_to_string(&file).unwrap().contains("private"));
    assert_eq!(fs::read_to_string(clean).unwrap(), "[  ]");
    let old = fs::metadata(&file).unwrap().modified().unwrap();
    read(dir, tree).unwrap();
    assert_eq!(fs::metadata(file).unwrap().modified().unwrap(), old);
}

/// Resolve the executable before constructing a headless browser command. An invalid override never falls back to PATH.
pub fn chromium(path: &Path) -> io::Result<Option<std::process::Command>> {
    chromium_at(
        path,
        &std::env::current_dir()?,
        std::env::var_os("VIBE_BROWSER_CHROMIUM_BINARY_PATH"),
    )
}
fn chromium_at(
    path: &Path,
    cwd: &Path,
    override_path: Option<std::ffi::OsString>,
) -> io::Result<Option<std::process::Command>> {
    // Executables are host-owned. A shared checkout must not choose a program.
    let configured = |file: &Path| -> io::Result<Option<std::path::PathBuf>> {
        let root = policy::load(file)?;
        root.get("agents")
            .and_then(|a| a.get("browser")?.get("chromium_binary_path"))
            .map(|v| {
                v.as_str()
                    .map(std::path::PathBuf::from)
                    .ok_or_else(|| io::ErrorKind::InvalidInput.into())
            })
            .transpose()
    };
    let mut resolved = override_path.map(std::path::PathBuf::from);
    if resolved.is_none() {
        for root in cwd.ancestors() {
            let local = root.join(".vibe/settings.local.toml");
            if local.try_exists()? || root.join(".git").exists() || root.join("vibe.toml").exists()
            {
                if local.is_symlink() || root.join(".vibe").is_symlink() {
                    return Err(io::ErrorKind::InvalidInput.into());
                }
                resolved = configured(&local)?;
                break;
            }
        }
    }
    let binary = match resolved {
        Some(p) => p,
        None => match configured(path)? {
            Some(p) => p,
            None => return Ok(None),
        },
    };
    if !binary.is_absolute() || !binary.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if binary.metadata()?.permissions().mode() & 0o111 == 0 {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
    }
    #[cfg(windows)]
    if !binary
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("exe"))
    {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut cmd = std::process::Command::new(binary);
    cmd.arg("--headless");
    Ok(Some(cmd))
}

#[test]
fn private_chromium_path_and_environment_precedence() {
    let d = tempfile::tempdir().unwrap();
    let local = d.path().join(".vibe");
    fs::create_dir(&local).unwrap();
    let host = d.path().join("settings.toml");
    let exe = std::env::current_exe().unwrap();
    fs::write(&host, r#"agents.browser.chromium_binary_path="relative""#).unwrap();
    let file = local.join("settings.local.toml");
    fs::write(
        &file,
        format!("agents.browser.chromium_binary_path={:?}", exe),
    )
    .unwrap();
    assert_eq!(
        chromium_at(&host, d.path(), None)
            .unwrap()
            .unwrap()
            .get_program(),
        exe
    );
    assert!(chromium_at(&host, d.path(), Some("invalid".into())).is_err());
    fs::write(&file, "invalid").unwrap();
    assert_eq!(
        chromium_at(&host, d.path(), Some(exe.clone().into()))
            .unwrap()
            .unwrap()
            .get_program(),
        exe
    );
}

#[test]
fn history_survives_legacy_session_and_boundaries() {
    let mut s = Session::default();
    let root = Path::new(".");
    let id = s.tabs.open_in(root, "a.test").unwrap();
    let mut legacy = serde_json::to_value(s).unwrap();
    legacy["tabs"]["pages"]["1"]
        .as_object_mut()
        .unwrap()
        .remove("load");
    let mut s: Session = serde_json::from_value(legacy).unwrap();
    let t = s.tabs.page(id).unwrap();
    assert_eq!(t.load, super::LoadState::Idle);
    assert_eq!(t.back(root), Err(super::Error::HistoryBoundary));
    t.navigate_in(root, "b.test").unwrap();
    t.navigate_in(root, "c.test").unwrap();
    t.back(root).unwrap();
    assert_eq!(t.url(), "https://b.test");
    t.forward(root).unwrap();
    assert_eq!(t.url(), "https://c.test");
    t.back(root).unwrap();
    t.navigate_in(root, "d.test").unwrap();
    t.reload(root).unwrap();
    assert_eq!(t.load, super::LoadState::Reloading);
    t.stop();
    let before = serde_json::to_value(&*t).unwrap();
    assert_eq!(t.forward(root), Err(super::Error::HistoryBoundary));
    assert_eq!(before, serde_json::to_value(&*t).unwrap());
    assert_eq!(t.url(), "https://d.test");
}

#[cfg(unix)]
#[test]
fn history_rechecks_file_after_symlink_swap() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("work");
    fs::create_dir(&root).unwrap();
    let page = root.join("a b");
    fs::write(&page, "ok").unwrap();
    let mut tabs = Tabs::default();
    let id = tabs
        .open_in(&root, &format!("file://{}/a%20b", root.display()))
        .unwrap();
    let t = tabs.page(id).unwrap();
    fs::remove_file(&page).unwrap();
    std::os::unix::fs::symlink(dir.path(), &page).unwrap();
    assert_eq!(t.reload(&root), Err(super::Error::InvalidAddress));
    t.navigate_in(&root, "a.test").unwrap();
    assert_eq!(t.back(&root), Err(super::Error::InvalidAddress));
    assert_eq!(t.url(), "https://a.test");
}

#[test]
fn query_filters_only_scrubbed_rows() {
    let raw = serde_json::json!({"request":{"url":"https://site.test/?access_token=PRIVATE", "method":"POST", "headers":{"Cookie":"PRIVATE","X-Auth":"PRIVATE"}},"response":{"status":201}});
    let mut capture = Capture::default();
    capture.push(raw.clone());
    assert!(!capture[0].to_string().contains("PRIVATE"));
    // Exercise the query defense independently of the capture boundary.
    let imported = Capture(vec![raw]);
    assert!(
        imported
            .query(
                LogFilter {
                    url: Some("PRIVATE"),
                    ..Default::default()
                },
                None
            )
            .is_empty()
    );
    let rows = imported.query(
        LogFilter {
            method: Some("post"),
            url: Some("site"),
            status: Some(201),
            level: None,
        },
        None,
    );
    assert_eq!(rows, capture.0);
    assert!(capture.query(LogFilter::default(), Some(0)).is_empty());
    let mut console = Capture::default();
    console.push(serde_json::json!({"level":"warn","message":"?token=PRIVATE"}));
    console.push(serde_json::json!({"level":"info"}));
    let rows = console.query(
        LogFilter {
            level: Some("WARN"),
            ..Default::default()
        },
        Some(1),
    );
    assert_eq!(rows[0]["message"], "?token=[redacted]");
}
