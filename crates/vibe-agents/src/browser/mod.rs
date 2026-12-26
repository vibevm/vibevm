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
pub fn preferences() -> serde_json::Value {
    std::env::current_dir()
        .map(|cwd| crate::catalog::settings::for_workspace(&cwd))
        .unwrap_or_else(|_| crate::catalog::settings::global())
}
/// A virtual HTTP origin and its original loopback upstream. Never resolve a
/// worktree-derived name to obtain the upstream or mutate navigation history.
#[derive(Debug, PartialEq, Eq)]
pub struct LoopbackRoute {
    pub url: String,
    pub upstream: std::net::SocketAddr,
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
        let name = std::path::Path::new(tree).file_name()?.to_str()?;
        let mut slug = name
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("-")
            .to_ascii_lowercase();
        slug.truncate(63);
        let slug = slug.trim_end_matches('-');
        if slug.is_empty() {
            return None;
        }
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
    pub fn key(&mut self, key: &str, focused: bool, tools_focus: bool) -> Route {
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
                    let input = bar.selected().to_owned();
                    let _ = self.navigate(&input, true);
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
                let _ = self.traverse(None, key == "Shift+Backspace");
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
impl Tabs {
    pub fn home(&mut self, prefs: &serde_json::Value) -> Result<Option<u64>, Error> {
        let url = prefs["browser"]["home_page"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or("about:blank");
        self.open(url, None, 0)
    }
    pub fn open(
        &mut self,
        url: &str,
        opener: Option<u64>,
        now_ms: u64,
    ) -> Result<Option<u64>, Error> {
        self.insert(normalize(url, false)?, opener, now_ms)
    }
    fn insert(
        &mut self,
        url: String,
        opener: Option<u64>,
        now_ms: u64,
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
