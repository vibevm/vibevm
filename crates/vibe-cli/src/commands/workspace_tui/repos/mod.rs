//! Repository browser state. Disk and network work is kept off the render path.

pub(super) mod actions;
pub(crate) mod data;
pub(super) use data::safe_text;
pub(super) mod executor;
mod form_fields;
mod forms;
mod forms_render;
mod input;
mod menu;
mod modal;
mod preparation;
mod preview;
mod preview_data;
mod render;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};

use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::KeyEvent;

use crate::commands::tg_i18n::UiLang;
use crate::commands::tree::tui::theme::Theme;
use data::{PackageRow, RepoEntry};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pane {
    Repos,
    Packages,
}

enum LoadResult {
    Repos(u64, anyhow::Result<Vec<RepoEntry>>),
    Packages(String, u64, anyhow::Result<Vec<PackageRow>>),
}

enum Packages {
    Loading,
    Ready(Vec<PackageRow>),
    Error,
}

pub(crate) struct ReposState {
    root: PathBuf,
    initial: Option<String>,
    global_selection: Option<String>,
    offline: bool,
    started: bool,
    repos: Vec<RepoEntry>,
    packages: HashMap<String, Packages>,
    repo_selection: usize,
    package_selection: usize,
    pane: Pane,
    filter: String,
    searching: bool,
    detail: bool,
    menu_selection: Option<usize>,
    form: Option<forms::Form>,
    preparation: Option<preparation::Preparation>,
    action: Option<actions::PendingAction>,
    preview: preview::PreviewState,
    has_project: bool,
    repo_error: bool,
    repo_generation: u64,
    repo_loading: bool,
    repo_reload_pending: bool,
    package_generations: HashMap<String, u64>,
    pending_refresh: HashSet<String>,
    tx: mpsc::Sender<LoadResult>,
    rx: Receiver<LoadResult>,
}

impl ReposState {
    pub(crate) fn new(root: PathBuf, selected: Option<String>, offline: bool) -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            root,
            initial: selected,
            global_selection: None,
            offline,
            started: false,
            repos: Vec::new(),
            packages: HashMap::new(),
            repo_selection: 0,
            package_selection: 0,
            pane: Pane::Repos,
            filter: String::new(),
            searching: false,
            detail: false,
            menu_selection: None,
            form: None,
            preparation: None,
            action: None,
            preview: preview::PreviewState::default(),
            has_project: false,
            repo_error: false,
            repo_generation: 0,
            repo_loading: false,
            repo_reload_pending: false,
            package_generations: HashMap::new(),
            pending_refresh: HashSet::new(),
            tx,
            rx,
        }
    }

    #[cfg(test)]
    fn synthetic(repos: Vec<RepoEntry>, packages: Vec<(String, Vec<PackageRow>)>) -> Self {
        let mut state = Self::new(PathBuf::new(), None, true);
        state.started = true;
        state.repos = repos;
        state.packages = packages
            .into_iter()
            .map(|(name, rows)| (name, Packages::Ready(rows)))
            .collect();
        state
    }

    /// Drop any in-flight results and credentials-bound cached rows without starting I/O on another screen.
    pub(super) fn invalidate_until_activated(&mut self) {
        let alias = self.selected_repo().map(|r| r.name.clone());
        let mut clean = Self::new(self.root.clone(), alias, self.offline);
        clean.has_project = self.has_project;
        *self = clean;
    }
    pub(super) fn select_telegram_repo(&mut self, name: &str) {
        if self.global_selection.as_deref() != Some(name) {
            self.packages.remove(name);
            if let Some(g) = self.package_generations.get_mut(name) {
                *g = g.wrapping_add(1);
            }
        }
        self.global_selection = Some(name.to_owned());
        self.searching = false;
        self.filter.clear();
        self.pane = Pane::Repos;
        self.package_selection = 0;
        self.detail = false;
        self.form = None;
        self.menu_selection = None;
        self.preview.clear();
        if let Some(index) = self.repos.iter().position(|r| {
            r.registry.as_ref().is_some_and(|reg| reg.name == name) && r.source_scope == "global"
        }) {
            self.repo_selection = index;
            self.load_selected(false);
        } else {
            self.initial = Some(name.to_owned());
            self.reload_repos();
        }
    }
    pub(crate) fn activate(&mut self) {
        if !self.started {
            self.reload_repos();
        }
    }

    fn reload_repos(&mut self) {
        self.started = true;
        if self.repo_loading {
            self.repo_reload_pending = true;
            return;
        }
        self.repo_loading = true;
        self.repo_error = false;
        self.repo_generation += 1;
        let generation = self.repo_generation;
        let root = self.root.clone();
        let tx = self.tx.clone();
        let global = self.global_selection.clone();
        std::thread::spawn(move || {
            let _ = tx.send(LoadResult::Repos(
                generation,
                data::load_repos(&root, global.as_deref()),
            ));
        });
    }

    fn load_selected(&mut self, refresh: bool) {
        let Some(repo) = self.selected_repo() else {
            return;
        };
        let name = repo.name.clone();
        if matches!(self.packages.get(&name), Some(Packages::Loading)) {
            if refresh {
                self.pending_refresh.insert(name);
            }
            return;
        }
        if !refresh && self.packages.contains_key(&name) {
            return;
        }
        let repo = repo.clone();
        let offline = self.offline;
        let tx = self.tx.clone();
        let generation = self.package_generations.entry(name.clone()).or_default();
        *generation += 1;
        let generation = *generation;
        self.packages.insert(name.clone(), Packages::Loading);
        std::thread::spawn(move || {
            let _ = tx.send(LoadResult::Packages(
                name,
                generation,
                data::load_packages(&repo, offline, refresh),
            ));
        });
    }

    pub(super) fn poll(&mut self) -> bool {
        let mut arrived = self.preview.poll();
        arrived |= preparation::poll(self);
        while let Ok(result) = self.rx.try_recv() {
            arrived = true;
            match result {
                LoadResult::Repos(generation, result) if generation == self.repo_generation => {
                    self.repo_loading = false;
                    if self.repo_reload_pending {
                        self.repo_reload_pending = false;
                        self.reload_repos();
                        continue;
                    }
                    match result {
                        Ok(repos) => {
                            let selected = self
                                .initial
                                .take()
                                .or_else(|| self.selected_repo().map(|r| r.name.clone()));
                            self.repos = repos;
                            self.restore_selection(selected.as_deref());
                            self.repo_error = false;
                            self.load_selected(false);
                        }
                        Err(_) => self.repo_error = true,
                    }
                }
                LoadResult::Packages(name, generation, result)
                    if self.package_generations.get(&name) == Some(&generation) =>
                {
                    let refresh = self.pending_refresh.remove(&name);
                    self.packages.insert(
                        name.clone(),
                        match result {
                            Ok(rows) => Packages::Ready(rows),
                            Err(_) => Packages::Error,
                        },
                    );
                    if refresh {
                        if self.selected_repo().is_some_and(|repo| repo.name == name) {
                            self.load_selected(true);
                        } else {
                            self.packages.remove(&name);
                        }
                    }
                }
                _ => {}
            }
        }
        arrived
    }

    fn restore_selection(&mut self, alias: Option<&str>) {
        let visible = self.visible_repos();
        self.repo_selection = alias
            .and_then(|name| {
                visible.iter().position(|&i| {
                    self.repos[i]
                        .registry
                        .as_ref()
                        .is_some_and(|r| r.name == name)
                        || self.repos[i].name == name
                })
            })
            .unwrap_or(0);
    }

    fn visible_repos(&self) -> Vec<usize> {
        let filter = if self.pane == Pane::Repos {
            self.filter.to_lowercase()
        } else {
            String::new()
        };
        self.repos
            .iter()
            .enumerate()
            .filter(|(_, r)| {
                filter.is_empty()
                    || format!(
                        "{} {} {}",
                        safe(&r.name),
                        r.kind.badge(),
                        safe(&r.channel_or_source)
                    )
                    .to_lowercase()
                    .contains(&filter)
            })
            .map(|(i, _)| i)
            .collect()
    }
    fn selected_repo(&self) -> Option<&RepoEntry> {
        self.visible_repos()
            .get(self.repo_selection)
            .and_then(|i| self.repos.get(*i))
    }
    fn visible_packages(&self) -> Vec<&PackageRow> {
        let Some(repo) = self.selected_repo() else {
            return Vec::new();
        };
        let Some(Packages::Ready(rows)) = self.packages.get(&repo.name) else {
            return Vec::new();
        };
        let filter = if self.pane == Pane::Packages {
            self.filter.to_lowercase()
        } else {
            String::new()
        };
        rows.iter()
            .filter(|p| {
                filter.is_empty()
                    || format!(
                        "{} {} {} {}",
                        safe(&p.group),
                        safe(&p.name),
                        safe(&p.version),
                        safe(&p.description)
                    )
                    .to_lowercase()
                    .contains(&filter)
            })
            .collect()
    }
    pub(super) fn take_action(&mut self) -> Option<actions::PendingAction> {
        self.action.take()
    }

    pub(crate) fn set_has_project(&mut self, has_project: bool) {
        self.has_project = has_project;
    }

    pub(crate) fn resume_after_action(&mut self, preferred_alias: Option<String>) {
        self.preview.clear();
        self.initial = preferred_alias.or_else(|| self.selected_repo().map(|r| r.name.clone()));
        self.repo_generation = self.repo_generation.wrapping_add(1);
        self.repo_loading = false;
        self.repo_reload_pending = false;
        for generation in self.package_generations.values_mut() {
            *generation = generation.wrapping_add(1);
        }
        self.pending_refresh.clear();
        self.packages.clear();
        self.form = None;
        self.menu_selection = None;
        self.detail = false;
        self.reload_repos();
    }

    fn action_target(&self) -> actions::ActionTarget {
        use data::RepoKind;
        let repo = self.selected_repo();
        let coordinate = if self.pane == Pane::Packages {
            self.visible_packages()
                .get(self.package_selection)
                .map(|p| format!("{}/{}@{}", p.group, p.name, p.version))
        } else {
            None
        };
        actions::ActionTarget {
            repo: repo
                .and_then(|r| r.registry.as_ref())
                .map(|r| r.name.clone())
                .unwrap_or_default(),
            registry_identity: repo
                .and_then(|r| r.registry.as_ref())
                .and_then(actions::registry_identity),
            coordinate,
            channel: repo
                .map(|r| r.channel_or_source.clone())
                .unwrap_or_default(),
            peer_id: repo.and_then(|r| r.peer_id.clone()),
            is_spot: repo.is_some_and(|r| {
                matches!(
                    r.kind,
                    RepoKind::SpotRaw | RepoKind::SpotPlain | RepoKind::SpotEncrypted
                )
            }),
            is_git: repo.is_some_and(|r| r.kind == RepoKind::Git),
            enabled: repo.is_some_and(|r| r.enabled),
            has_project: self.has_project,
            scope: repo.map(|r| r.source_scope.clone()).unwrap_or_default(),
        }
    }

    pub(crate) fn captures_keys(&self) -> bool {
        self.searching
            || self.detail
            || self.menu_selection.is_some()
            || self.form.is_some()
            || self.preparation.is_some()
    }
    pub(crate) fn handle(&mut self, key: KeyEvent, lang: UiLang) -> bool {
        self.poll();
        input::handle(self, key, lang)
    }
    pub(crate) fn draw(&mut self, area: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang) {
        render::draw(self, area, buf, theme, lang);
        preparation::draw(self, area, buf, theme, lang);
    }
}

// Treat untrusted metadata conservatively: URLs and credential-bearing text are
// never painted, even if a loader unexpectedly returns an unsafe label.
fn safe(value: &str) -> String {
    let lower = value.to_ascii_lowercase();
    if lower.contains("://")
        || lower.contains("t.me/+")
        || lower.contains("joinchat/")
        || lower.contains("token=")
        || lower.contains("key=")
        || lower.contains("hash=")
        || lower.contains("@+")
    {
        return "[redacted]".to_owned();
    }
    value.chars().filter(|c| !c.is_control()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    fn fixture() -> ReposState {
        use data::RepoKind;
        let repo = |name: &str| RepoEntry {
            name: name.into(),
            kind: RepoKind::Local,
            enabled: true,
            channel_or_source: "https://t.me/+private".into(),
            account: None,
            depth: None,
            repo_id: None,
            peer_id: None,
            source_scope: "global".into(),
            registry: None,
            root: PathBuf::new(),
        };
        let package = PackageRow {
            group: "group".into(),
            name: "needle".into(),
            version: "1.0".into(),
            kind: "module".into(),
            description: "token=secret".into(),
            content_sha256: None,
            repo: "second".into(),
        };
        ReposState::synthetic(
            vec![repo("first"), repo("second")],
            vec![("second".into(), vec![package])],
        )
    }

    fn snapshot(state: &mut ReposState, lang: UiLang, width: u16, height: u16) -> String {
        use ratatui_core::layout::Position;
        let area = Rect::new(0, 0, width, height);
        let mut buf = Buffer::empty(area);
        state.draw(area, &mut buf, &Theme::default(), lang);
        (0..height)
            .map(|y| {
                (0..width)
                    .map(|x| buf[Position::new(x, y)].symbol())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn synthetic_filter_modal_and_redaction() {
        for lang in [UiLang::En, UiLang::Ru] {
            let mut state = fixture();
            let key = |code| KeyEvent::new(code, KeyModifiers::NONE);
            state.handle(key(KeyCode::Char('/')), lang);
            for c in "second".chars() {
                state.handle(key(KeyCode::Char(c)), lang);
            }
            state.handle(key(KeyCode::Enter), lang);
            assert_eq!(
                state.selected_repo().map(|r| r.name.as_str()),
                Some("second")
            );
            state.handle(key(KeyCode::Tab), lang);
            assert_eq!(
                state.selected_repo().map(|r| r.name.as_str()),
                Some("second")
            );
            state.handle(key(KeyCode::Char('/')), lang);
            for c in "needle".chars() {
                state.handle(key(KeyCode::Char(c)), lang);
            }
            state.handle(key(KeyCode::Enter), lang);
            assert_eq!(state.visible_packages().len(), 1);
            state.handle(key(KeyCode::Enter), lang);
            assert!(state.captures_keys());
            let text = snapshot(&mut state, lang, 100, 40);
            assert!(text.contains(lang.tr("Package details", "Сведения о пакете")));
            assert!(!text.contains("private"));
            assert!(!text.contains("secret"));
            state.handle(key(KeyCode::Esc), lang);
            assert!(!state.captures_keys());
            for (w, h) in [(0, 0), (1, 1), (10, 3), (40, 8)] {
                let _ = snapshot(&mut state, lang, w, h);
            }
        }
    }

    #[test]
    fn action_menu_and_form_capture_keys_in_both_languages() {
        for lang in [UiLang::En, UiLang::Ru] {
            let mut state = fixture();
            let key = |code| KeyEvent::new(code, KeyModifiers::NONE);
            state.handle(key(KeyCode::F(2)), lang);
            assert!(state.captures_keys());
            for (w, h) in [(100, 30), (72, 24), (1, 1)] {
                let _ = snapshot(&mut state, lang, w, h);
            }
            state.handle(key(KeyCode::Char('c')), lang);
            assert!(state.form.is_some());
            for c in "qc12/a".chars() {
                assert!(!state.handle(key(KeyCode::Char(c)), lang));
                assert!(state.form.is_some());
            }
            for (w, h) in [(100, 30), (72, 24)] {
                let _ = snapshot(&mut state, lang, w, h);
            }
            assert!(state.take_action().is_none());
            state.handle(key(KeyCode::Esc), lang);
            assert!(!state.captures_keys());
        }
    }

    #[test]
    fn secrets_are_not_rendered_as_labels() {
        for value in [
            "https://t.me/+private",
            "token=secret",
            "key=secret",
            "joinchat/secret",
        ] {
            assert_eq!(safe(value), "[redacted]");
        }
        assert_eq!(safe("public channel"), "public channel");
    }

    #[test]
    fn search_captures_switch_keys_and_escape_closes_it_in_both_languages() {
        for lang in [UiLang::En, UiLang::Ru] {
            let mut state = ReposState::synthetic(Vec::new(), Vec::new());
            let key = |code| KeyEvent::new(code, KeyModifiers::NONE);
            assert!(!state.handle(key(KeyCode::Char('/')), lang));
            assert!(state.captures_keys());
            assert!(!state.handle(key(KeyCode::Char('1')), lang));
            assert_eq!(state.filter, "1");
            assert!(!state.handle(key(KeyCode::Esc), lang));
            assert!(!state.captures_keys());
            assert!(state.handle(key(KeyCode::Char('q')), lang));
        }
    }
}

#[cfg(test)]
#[path = "preview_flow_tests.rs"]
mod preview_flow_tests;
