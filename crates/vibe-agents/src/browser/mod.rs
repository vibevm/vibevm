#![deny(unsafe_code)]
//! Workspace-local tab state. The automation cursor is not a client stage.
mod address;
mod navigation;
pub use navigation::LoadState;
pub mod cdp;
pub mod gate;
pub mod session;
pub mod snapshot;
pub use address::*;
use std::collections::{BTreeMap, VecDeque};

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    TabNotFound,
    InvalidAddress,
    HistoryBoundary,
    Disabled,
    Denied,
    Waiting,
    Ask,
    Cancelled,
    Withheld,
    InvalidCommand,
    Retry,
    StaleRef,
}
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub struct Inhibitors {
    pub grabbing: bool,
    pub unsaved: bool,
    pub interception: bool,
    pub recording: bool,
}
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub struct Tab {
    root: u64,
    #[serde(default)]
    entries: Vec<String>,
    #[serde(default)]
    cursor: usize,
    #[serde(default)]
    pub load: LoadState,
    #[serde(default)]
    pub zoom: f64,
    pub muted: bool,
    pub inhibitors: Inhibitors,
    pub inspector: bool,
    pub inspector_on_stage: bool,
    pub find: Option<Find>,
    pub address: Option<AddressBar>,
    pub entered: bool,
    pub new: bool,
}
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub struct Find {
    pub query: String,
    pub focused: bool,
    pub matches: Vec<usize>,
    pub current: usize,
}
impl Find {
    pub fn search(&mut self, query: &str, text: &str) {
        self.query = query.into();
        self.current = 0;
        self.matches = if query.is_empty() {
            vec![]
        } else {
            text.match_indices(query).map(|(i, _)| i).collect()
        };
    }
    fn step(&mut self, prev: bool) {
        let n = self.matches.len();
        if n > 0 {
            self.current = (self.current + if prev { n - 1 } else { 1 }) % n
        }
    }
}
#[derive(Debug, PartialEq, Eq)]
pub enum Route {
    Page,
    Desk,
    Handled,
    Reload,
    Scroll(bool),
    CopyDom,
    Interrupt,
    Boundary(bool),
}
pub fn preferences_for(root: &std::path::Path) -> serde_json::Value {
    crate::catalog::settings::for_workspace(root)
}
pub fn preferences() -> serde_json::Value {
    std::env::current_dir()
        .map(|cwd| preferences_for(&cwd))
        .unwrap_or_else(|_| crate::catalog::settings::global())
}
/// A virtual HTTP origin and its original loopback upstream. Never resolve a
/// worktree-derived name to obtain the upstream or mutate navigation history.
#[derive(Debug, PartialEq, Eq)]
pub struct LoopbackRoute {
    pub url: String,
    pub upstream: std::net::SocketAddr,
}
fn slug(name: &str) -> String {
    let mut out = String::new();
    let mut separator = false;
    for c in name.chars().flat_map(char::to_lowercase) {
        let c = match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ą' | 'ă' | 'ā' => 'a',
            'ç' | 'č' | 'ć' => 'c',
            'ď' | 'đ' => 'd',
            'è' | 'é' | 'ê' | 'ë' | 'ě' | 'ę' | 'ē' => 'e',
            'ì' | 'í' | 'î' | 'ï' | 'ī' => 'i',
            'ł' | 'ľ' => 'l',
            'ñ' | 'ń' | 'ň' => 'n',
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ő' => 'o',
            'ř' | 'ŕ' => 'r',
            'š' | 'ś' | 'ş' => 's',
            'ť' | 'ţ' => 't',
            'ù' | 'ú' | 'û' | 'ü' | 'ů' | 'ű' | 'ū' => 'u',
            'ý' | 'ÿ' => 'y',
            'ž' | 'ź' | 'ż' => 'z',
            '\u{300}'..='\u{36f}' => continue,
            c if c.is_ascii_alphanumeric() => c,
            _ => {
                separator = !out.is_empty();
                continue;
            }
        };
        if out.len() + usize::from(separator) >= 48 {
            break;
        }
        if separator {
            out.push('-');
            separator = false;
        }
        out.push(c);
    }
    if out.is_empty() {
        "workspace".into()
    } else {
        out
    }
}

// Labels belong to the lifetime of this browser host. Keep route fingerprints,
// not potentially sensitive query strings, and reserve natural suffixes too.
fn route_label(tree: &str, url: &str) -> Option<String> {
    use std::{
        hash::BuildHasher,
        sync::{LazyLock, Mutex},
    };
    static HASH: LazyLock<std::hash::RandomState> = LazyLock::new(Default::default);
    static LABELS: Mutex<BTreeMap<String, u64>> = Mutex::new(BTreeMap::new());
    let path = std::path::Path::new(tree);
    let name =
        |p: &std::path::Path| slug(p.file_name().and_then(|s| s.to_str()).unwrap_or_default());
    let mut base = name(path);
    if base == "main"
        && let Some(parent) = path.parent()
    {
        let mut project = name(parent);
        project.truncate(43);
        base = format!("{}-main", project.trim_end_matches('-'));
    }
    let key = HASH.hash_one((tree, url));
    let mut labels = LABELS.lock().ok()?;
    for n in 1..=999 {
        let suffix = if n == 1 {
            String::new()
        } else {
            format!("-{n}")
        };
        let stem = &base[..base.len().min(48 - suffix.len())];
        let label = format!("{}{suffix}", stem.trim_end_matches('-'));
        if *labels.entry(label.clone()).or_insert(key) == key {
            return Some(label);
        }
    }
    None
}

#[test]
fn loopback_labels_reuse_and_disambiguate() {
    let url = "http://localhost:5000";
    assert_eq!(route_label("Café/main", url).unwrap(), "cafe-main");
    assert_eq!(slug("---"), "workspace");
    let stem = "x".repeat(45);
    let tree = format!("---{stem}---abcde");
    for (parent, suffix) in [("a", "-ab"), ("b", "-2"), ("c", "-3"), ("b", "-2")] {
        assert_eq!(
            route_label(&format!("{parent}/{tree}"), url).unwrap(),
            format!("{stem}{suffix}")
        );
    }
}
impl Tab {
    pub fn loopback_route(&self, tree: &str, prefs: &serde_json::Value) -> Option<LoopbackRoute> {
        if prefs["browser"]["localhost_worktree_labels"] != true {
            return None;
        }
        let rest = self.url().strip_prefix("http://")?;
        let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let authority = &rest[..end];
        let (host, port) = match authority.rsplit_once(':') {
            Some((host, port)) if !authority.ends_with(']') => (host, port.parse::<u16>().ok()?),
            _ => (authority, 80),
        };
        let ip: std::net::IpAddr = match host {
            "localhost" => std::net::Ipv4Addr::LOCALHOST.into(),
            "[::1]" => std::net::Ipv6Addr::LOCALHOST.into(),
            _ => host.parse().ok()?,
        };
        if !ip.is_loopback() || port == 0 {
            return None;
        }
        let slug = route_label(tree, self.url())?;
        let suffix = &rest[end..];
        let port_label = if port == 80 {
            String::new()
        } else {
            format!(":{port}")
        };
        Some(LoopbackRoute {
            url: format!("http://{slug}.vibe.localhost{port_label}{suffix}"),
            upstream: (ip, port).into(),
        })
    }
    pub fn label(&self, tree: &str, prefs: &serde_json::Value) -> String {
        self.loopback_route(tree, prefs)
            .map_or_else(|| self.url().to_owned(), |route| route.url)
    }
    pub fn url(&self) -> &str {
        self.entries
            .get(self.cursor)
            .map_or("about:blank", String::as_str)
    }
    pub fn suspended(&self, visible: bool) -> bool {
        let i = &self.inhibitors;
        !(visible || self.inspector || i.grabbing || i.unsaved || i.interception || i.recording)
    }
    pub fn navigate(&mut self, input: &str, typed: bool) -> Result<(), Error> {
        let prefs = if typed {
            preferences()
        } else {
            serde_json::Value::Null
        };
        self.navigate_with(input, typed, &prefs)
    }
    pub fn navigate_with(
        &mut self,
        input: &str,
        typed: bool,
        prefs: &serde_json::Value,
    ) -> Result<(), Error> {
        let url = normalize_with(
            input,
            typed,
            prefs["browser"]["default_search_engine"]
                .as_str()
                .unwrap_or_default(),
        )?;
        self.push_url(url);
        Ok(())
    }
    fn push_url(&mut self, url: String) {
        self.entries.truncate(self.cursor.saturating_add(1));
        self.entries.push(url);
        self.cursor = self.entries.len() - 1;
        self.begin_load();
    }
    pub fn submit_address(&mut self, prefs: &serde_json::Value) -> Result<(), Error> {
        let bar = self.address.as_ref().ok_or(Error::InvalidAddress)?;
        self.navigate_with(&bar.selected().to_owned(), true, prefs)
    }
    pub fn key(&mut self, key: &str, focused: bool, tools_focus: bool) -> Route {
        self.key_in(key, focused, tools_focus, None)
    }
    pub fn key_in(
        &mut self,
        key: &str,
        focused: bool,
        tools_focus: bool,
        tree: Option<&std::path::Path>,
    ) -> Route {
        if !focused {
            return Route::Desk;
        }
        if self.entered {
            if key != "Ctrl+]" {
                return Route::Page;
            }
            self.entered = false;
            return Route::Handled;
        }
        if key == "F8" {
            return Route::Interrupt;
        }
        if let Some(bar) = &mut self.address {
            match key {
                "Shift+Delete" => {
                    bar.remove();
                }
                "Esc" => self.address = None,
                "Up" | "Down" => bar.step(key == "Up"),
                "Enter" => {
                    let _ = self.submit_address(&preferences());
                }
                _ => return Route::Desk,
            }
            return Route::Handled;
        }
        let find_focus = self.find.as_ref().is_some_and(|f| f.focused);
        match key {
            "Ctrl+L" => self.address = Some(AddressBar::new(self.url(), &self.entries)),
            "F7" | "Ctrl+F" => self.find.get_or_insert_default().focused = true,
            "Esc" if find_focus => self.find = None,
            "Esc" => return Route::Page,
            "F3" | "Ctrl+G" | "Shift+F3" | "Ctrl+Shift+G" if self.find.is_some() => {
                self.find.as_mut().unwrap().step(key.contains("Shift"))
            }
            "Up" | "Enter" | "Shift+Enter" if find_focus => {
                self.find.as_mut().unwrap().step(key != "Enter")
            }
            "Shift+F12" => {
                self.inspector_on_stage = !self.inspector_on_stage;
                self.inspector = self.inspector_on_stage
            }
            "Ctrl+W" if tools_focus => self.inspector_on_stage = false,
            "Ctrl+Z" if self.inspector => self.inspector_on_stage = true,
            "Backspace" | "Shift+Backspace" => {
                let _ = self.traverse(tree, key == "Shift+Backspace");
            }
            "Ctrl+R" => return Route::Reload,
            "Home" | "End" => return Route::Boundary(key == "End"),
            "PgUp" | "PgDn" => return Route::Scroll(key == "PgDn"),
            "Ctrl+C" => return Route::CopyDom,
            _ => return Route::Desk,
        }
        Route::Handled
    }
}
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub struct Tabs {
    pages: BTreeMap<u64, Tab>,
    next: u64,
    current: Option<u64>,
    popups: BTreeMap<u64, VecDeque<u64>>,
}
fn default_zoom(prefs: &serde_json::Value) -> f64 {
    prefs["browser"]["default_zoom"]
        .as_f64()
        .filter(|n| (-7.0..=9.0).contains(n))
        .unwrap_or(0.0)
}
impl Tab {
    pub fn reset_zoom(&mut self, prefs: &serde_json::Value) {
        self.zoom = default_zoom(prefs);
    }
}
impl Tabs {
    pub fn home(&mut self, prefs: &serde_json::Value) -> Result<Option<u64>, Error> {
        let url = prefs["browser"]["home_page"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or("about:blank");
        self.insert(normalize(url, false)?, None, 0, prefs)
    }
    pub fn open(
        &mut self,
        url: &str,
        opener: Option<u64>,
        now_ms: u64,
    ) -> Result<Option<u64>, Error> {
        self.insert(normalize(url, false)?, opener, now_ms, &preferences())
    }
    fn insert(
        &mut self,
        url: String,
        opener: Option<u64>,
        now_ms: u64,
        prefs: &serde_json::Value,
    ) -> Result<Option<u64>, Error> {
        let id = self.next + 1;
        let root = if let Some(parent) = opener {
            let root = self.pages.get(&parent).ok_or(Error::TabNotFound)?.root;
            let q = self.popups.entry(root).or_default();
            q.retain(|t| now_ms.saturating_sub(*t) < 2000);
            if q.len() >= 4 {
                return Ok(None);
            }
            q.push_back(now_ms);
            root
        } else {
            id
        };
        self.next = id;
        self.pages.insert(
            id,
            Tab {
                zoom: default_zoom(prefs),
                entries: vec![url],
                load: LoadState::Loading,
                root,
                new: true,
                ..Default::default()
            },
        );
        self.current = Some(id);
        Ok(Some(id))
    }
    pub fn list(&self) -> impl Iterator<Item = (&u64, &Tab)> {
        self.pages.iter()
    }
    pub fn current(&self) -> Option<u64> {
        self.current
    }
    pub fn page(&mut self, id: u64) -> Result<&mut Tab, Error> {
        self.pages.get_mut(&id).ok_or(Error::TabNotFound)
    }
    pub fn switch(&mut self, id: u64) -> Result<(), Error> {
        self.page(id)?;
        self.current = Some(id);
        Ok(())
    }
    pub fn close(&mut self, id: u64) -> Result<(), Error> {
        let tab = self.pages.remove(&id).ok_or(Error::TabNotFound)?;
        if self.current == Some(id) {
            self.current = self.pages.keys().next_back().copied()
        }
        if !self.pages.values().any(|t| t.root == tab.root) {
            self.popups.remove(&tab.root);
        }
        Ok(())
    }
}
