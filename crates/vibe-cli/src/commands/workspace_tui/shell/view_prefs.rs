#![deny(unsafe_code)]
mod performance;
use super::super::file_manager::FileManagerWidget;
use std::path::Path;
use toml::Value;
use vibe_agents::sets::SetStore;
use vibe_settings::resolver::ResolvedPrefs;
#[derive(Default)]
pub(in crate::commands::workspace_tui) struct ViewPrefs(toml::Table, Cache);
impl ViewPrefs {
    pub(in crate::commands::workspace_tui) fn read(prefs: &ResolvedPrefs) -> Self {
        Self(
            prefs
                .get_section("agents.appearance")
                .cloned()
                .unwrap_or_default(),
            Cache {
                title: prefs
                    .get("agents.attention.window_title")
                    .and_then(Value::as_bool)
                    == Some(true),
                performance: performance::Monitor::new(prefs),
                ..Default::default()
            },
        )
    }
    pub(in crate::commands::workspace_tui) fn apply(
        &self,
        files: &mut FileManagerWidget,
        embedded: &mut FileManagerWidget,
        root: &Path,
    ) {
        let hidden = self
            .0
            .get("show_dotfiles_by_workspace")
            .and_then(|v| v.as_bool().or_else(|| v.get(root.to_str()?)?.as_bool()))
            .unwrap_or(true);
        let (ignored, follow) = self.explorer();
        for widget in [files, embedded] {
            widget.appearance(hidden, ignored, follow);
        }
    }
    pub(in crate::commands::workspace_tui) fn explorer(&self) -> (bool, bool) {
        let ignored = self
            .0
            .get("show_git_ignored_files")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        let follow = self
            .0
            .get("follow_symlinked_dirs")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        (ignored, follow)
    }
    pub(in crate::commands::workspace_tui) fn group(&self, sets: &mut SetStore) {
        if let Some(value) = self.0.get("keep_pinned_in_groups").and_then(Value::as_bool) {
            sets.show_pinned_in_groups = value;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vibe_agents::{sets::*, *};
    use vibe_wt::config::{TemplateVars, WtConfigLayer, expand_worktree_path};
    fn expand(template: &str) -> String {
        let layer: WtConfigLayer =
            toml::from_str(&format!("worktree_path_template='{template}'")).unwrap();
        expand_worktree_path(
            &layer.worktree_path_template.unwrap(),
            &TemplateVars {
                repo: "demo",
                repo_path: "/demo",
                branch: "fix",
                slot: None,
            },
        )
    }
    #[test]
    // effect-witness: SET-GENERAL-WORKSPACE-DIR
    fn directory() {
        assert_eq!(expand("../one/{repo}"), "../one/demo");
        assert_eq!(expand("../two/{repo}"), "../two/demo");
    }
    #[test]
    // effect-witness: SET-GENERAL-NEST-WORKSPACES
    fn nesting() {
        assert_eq!(expand("../{repo}-{branch}"), "../demo-fix");
        assert_eq!(expand("../{repo}/{branch}"), "../demo/fix");
    }
    #[test]
    // effect-witness: SET-APPEARANCE-KEEP-PINNED-IN-GROUPS
    fn pinned() {
        let mut e = StatusEngine::default();
        e.register(
            PaneOwner {
                id: "a".into(),
                workspace: WorkspaceRef {
                    host: "local".into(),
                    worktree_id: "wt".into(),
                },
                provider: None,
                pid: None,
                session_id: None,
                launch_token: "a".into(),
                structured: false,
                local: true,
            },
            1,
        );
        let rows = e.snapshot().rows;
        let mut sets = SetStore::default();
        sets.add(PINNED, SetMember::agent(&rows[0])).unwrap();
        for value in [false, true] {
            ViewPrefs(
                toml::from_str(&format!("keep_pinned_in_groups={value}")).unwrap(),
                Cache::default(),
            )
            .group(&mut sets);
            let v = sets.resolve_visible_groups(&View::All, &rows, |_| true);
            assert_eq!(v.total, 1);
            assert_eq!(v.groups.is_empty(), !value);
        }
    }
}

use super::{Buffer, Rect, Screen, WorkspaceApp};
use crate::commands::tg_i18n::UiLang;
use std::time::{Duration, Instant};
use vibe_agents::{Tier1Agent, accounts::usage::Window};
#[derive(Default)]
struct Cache {
    title: bool,
    last_title: Option<String>,
    performance: performance::Monitor,
    last: Option<Instant>,
    pending: Option<std::sync::mpsc::Receiver<Vec<Usage>>>,
    windows: Vec<Usage>,
}
struct Usage {
    provider: &'static str,
    window: Window,
}
fn format_usage(mut text: &str, mut lookup: impl FnMut(&str) -> Option<String>) -> Option<String> {
    if text.is_empty() || text.len() > 256 || text.contains(char::is_control) {
        return None;
    }
    let mut out = String::new();
    let mut optional = None;
    let mut omit = false;
    while let Some(c) = text.chars().next() {
        text = &text[c.len_utf8()..];
        match c {
            '[' if optional.is_none() => optional = Some(out.len()),
            ']' => {
                let start = optional.take()?;
                if omit {
                    out.truncate(start);
                    omit = false;
                }
            }
            '{' => {
                let (key, rest) = text.split_once('}')?;
                text = rest;
                match lookup(key) {
                    Some(value) => out.push_str(&value),
                    None if optional.is_some() => omit = true,
                    None => return None,
                }
            }
            '}' | '[' => return None,
            _ => out.push(c),
        }
    }
    (optional.is_none() && !out.trim().is_empty()).then_some(out)
}
impl Cache {
    fn poll(&mut self, providers: Vec<&'static str>) {
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(rows) => self.windows = rows,
                Err(std::sync::mpsc::TryRecvError::Empty) => return,
                Err(_) => self.windows.clear(),
            }
            self.pending = None;
        }
        if providers.is_empty()
            || self
                .last
                .is_some_and(|t| t.elapsed() < Duration::from_secs(60))
        {
            return;
        }
        self.last = Some(Instant::now());
        let (tx, rx) = std::sync::mpsc::channel();
        self.pending = Some(rx);
        let _ = std::thread::Builder::new()
            .name("usage-windows".into())
            .spawn(move || {
                let mut rows = Vec::new();
                for provider in providers {
                    let Ok(reply) = crate::commands::agents::runtime::request(
                        "accounts.usage",
                        serde_json::json!({"provider":provider}),
                    ) else {
                        continue;
                    };
                    if let Some(windows) = reply["provider"]["windows"].as_object() {
                        for v in windows.values() {
                            if let Ok(window) = serde_json::from_value::<Window>(v.clone())
                                && window.remaining <= 100
                            {
                                rows.push(Usage { provider, window });
                            }
                        }
                    }
                }
                let _ = tx.send(rows);
            });
    }
}
impl ViewPrefs {
    pub(in crate::commands::workspace_tui) fn title(
        &mut self,
        summary: vibe_agents::attention::BadgeSummary,
        lang: UiLang,
    ) -> Option<String> {
        use vibe_agents::attention::{Language, format_window_title};
        if !self.1.title {
            return None;
        }
        let title = format_window_title(
            &summary,
            match lang {
                UiLang::En => Language::En,
                UiLang::Ru => Language::Ru,
            },
            true,
        )
        .unwrap_or_else(|| "vibevm".into());
        if self.1.last_title.as_ref() == Some(&title) {
            return None;
        }
        self.1.last_title = Some(title.clone());
        Some(title)
    }
    fn shows(&self, id: &str) -> bool {
        self.0
            .get("status_bar_items")
            .and_then(Value::as_array)
            .is_none_or(|items| items.iter().any(|item| item.as_str() == Some(id)))
    }
    fn visible(&self) -> bool {
        self.0
            .get("status_bar_visible")
            .and_then(Value::as_bool)
            .unwrap_or(true)
    }
    fn line(&self, waiting: usize, now: u64, lang: UiLang) -> String {
        if !self.visible() {
            return String::new();
        }
        let mut chips = vec![];
        if waiting > 0 && self.shows("attention") {
            chips.push(format!("{} {waiting}", lang.tr("Waiting", "Ожидают")));
        }
        let text = |k: &str| self.0.get(k).and_then(Value::as_str).unwrap_or_default();
        let mut rendered = std::collections::HashSet::new();
        for Usage {
            provider,
            window: w,
        } in &self.1.windows
        {
            if !self.shows(provider) || !w.current(now, 0) {
                continue;
            }
            let left = text("status_bar_usage_display") == "remaining";
            let percent = format!("{}%", if left { w.remaining } else { 100 - w.remaining });
            let label = if left {
                lang.tr("remaining", "осталось")
            } else {
                lang.tr("used", "использовано")
            };
            let template = self
                .0
                .get("status_bar_usage_formats")
                .and_then(|t| t.get(*provider))
                .or_else(|| {
                    self.0
                        .get("status_bar_usage_format")
                        .and_then(|v| v.get(*provider).or_else(|| v.get("default")))
                })
                .and_then(Value::as_str)
                .unwrap_or_else(|| text("status_bar_usage_format"))
                .trim();
            let chip = if let Some(chip) = format_usage(template, |token| match token {
                "provider" => Some((*provider).to_string()),
                "window" => Some(w.name.clone()),
                "usage" => Some(percent.clone()),
                _ => {
                    let (name, reset) = token
                        .strip_suffix(".reset")
                        .map_or((token, false), |n| (n, true));
                    let bucket = &self
                        .1
                        .windows
                        .iter()
                        .find(|r| {
                            r.provider == *provider
                                && r.window.name == name
                                && r.window.current(now, 0)
                        })?
                        .window;
                    if reset {
                        let mins = bucket.reset_ms?.saturating_sub(now).div_ceil(60000);
                        Some(format!("{}h {:02}m", mins / 60, mins % 60))
                    } else {
                        Some(format!(
                            "{}%",
                            if left {
                                bucket.remaining
                            } else {
                                100 - bucket.remaining
                            }
                        ))
                    }
                }
            }) {
                if !template.contains("{usage}")
                    && !template.contains("{window}")
                    && !rendered.insert(provider)
                {
                    continue;
                }
                chip
            } else if text("status_bar_usage_mode") == "verbose" {
                format!("{provider} {} {label} {percent}", w.name)
            } else {
                format!("{provider} {percent}")
            };
            chips.push(chip.chars().filter(|c| !c.is_control()).take(256).collect());
        }
        chips.join("  ")
    }
}
pub(super) fn status(app: &mut WorkspaceApp, mut area: Rect, buf: &mut Buffer) -> Rect {
    if app.active != Screen::Agents
        || app.mode == super::super::ShellMode::FullScreen
        || area.height < 4
        || !app.view_prefs.visible()
    {
        return area;
    }
    let providers = Tier1Agent::ALL
        .into_iter()
        .map(|p| p.slug())
        .filter(|p| {
            app.view_prefs.shows(p)
                && app
                    .roster
                    .snapshot
                    .rows
                    .iter()
                    .any(|r| r.owner.provider.is_some_and(|a| a.slug() == *p))
        })
        .collect();
    app.view_prefs.1.poll(providers);
    let mut line = app.view_prefs.line(
        app.roster.badges().waiting_count,
        app.roster.pult.now_ms,
        app.lang,
    );
    if let Some(notice) = app.view_prefs.1.performance.poll(&app.root, app.lang) {
        line = format!("{notice}  {line}");
    }
    if !line.is_empty() && !area.is_empty() {
        area.height -= 1;
        let y = area.bottom();
        buf.set_style(Rect::new(area.x, y, area.width, 1), app.theme.status_bar());
        buf.set_stringn(
            area.x,
            y,
            line,
            usize::from(area.width),
            app.theme.status_value(),
        );
    }
    area
}
#[cfg(test)]
mod status_tests {
    use super::*;
    fn render(text: &str) -> String {
        let mut prefs = ViewPrefs(toml::from_str(text).unwrap(), Cache::default());
        prefs.1.windows.push(Usage {
            provider: "pi",
            window: Window {
                name: "5h".into(),
                remaining: 72,
                measured_ms: 1,
                fresh_until_ms: 100,
                reset_ms: None,
            },
        });
        prefs.line(2, 10, UiLang::En)
    }
    #[test]
    // effect-witness: SET-APPEARANCE-STATUS-BAR-VISIBLE
    fn visible() {
        assert_eq!(render("status_bar_visible=true"), "Waiting 2  pi 28%");
        assert_eq!(render("status_bar_visible=false"), "");
    }
    #[test]
    // effect-witness: SET-APPEARANCE-STATUS-BAR-ITEMS
    fn items() {
        assert_eq!(render("status_bar_items=['attention']"), "Waiting 2");
        assert_eq!(render("status_bar_items=['pi']"), "pi 28%");
    }
    #[test]
    // effect-witness: SET-APPEARANCE-STATUS-BAR-USAGE-DISPLAY
    fn usage_display() {
        assert_eq!(
            render("status_bar_usage_display='used'"),
            "Waiting 2  pi 28%"
        );
        assert_eq!(
            render("status_bar_usage_display='remaining'"),
            "Waiting 2  pi 72%"
        );
    }
    #[test]
    // effect-witness: SET-APPEARANCE-STATUS-BAR-USAGE-MODE
    fn usage_mode() {
        assert_eq!(
            render("status_bar_usage_mode='compact'"),
            "Waiting 2  pi 28%"
        );
        assert_eq!(
            render("status_bar_usage_mode='verbose'"),
            "Waiting 2  pi 5h used 28%"
        );
    }
    #[test]
    // effect-witness: SET-APPEARANCE-STATUS-BAR-USAGE-FORMAT
    fn usage_format() {
        assert_eq!(
            render("status_bar_usage_formats.pi='{provider} {5h}[ in {5h.reset}][ / {7d}]'"),
            "Waiting 2  pi 28%"
        );
        assert_eq!(
            format_usage("{5h}[ {5h.reset}]", |k| Some(k.into())).unwrap(),
            "5h 5h.reset"
        );
        assert_eq!(render("status_bar_usage_format=''"), "Waiting 2  pi 28%");
        assert_eq!(
            render("status_bar_usage_format='{provider}={usage}'"),
            "Waiting 2  pi=28%"
        );
    }
}

pub(super) fn notice_key(app: &mut WorkspaceApp, event: &super::Event) -> bool {
    use super::{Event, KeyCode, KeyEventKind, KeyModifiers};
    use performance::Notice;
    use ratatui_crossterm::crossterm::event::KeyEvent;
    let Event::Key(key) = event else { return false };
    if key.kind != KeyEventKind::Press
        || key.modifiers != KeyModifiers::ALT
        || app.active != Screen::Agents
        || !app.view_prefs.visible()
        || app.mode == super::super::ShellMode::FullScreen
        || app.navigation_open()
        || app.roster.pult.bot.is_some()
    {
        return false;
    }
    let cancel = match key.code {
        KeyCode::Char('x') => true,
        KeyCode::Char('f') => false,
        _ => return false,
    };
    let Some(notice) = app.view_prefs.1.performance.take(cancel) else {
        return false;
    };
    if !cancel {
        match notice {
            Notice::Disk => {
                app.navigate(Screen::Worktrees, super::super::NavIntent::Plain);
            }
            Notice::History => {
                let _ = app.agent_input(
                    KeyEvent::new(KeyCode::Char('5'), KeyModifiers::SHIFT),
                    false,
                );
            }
            Notice::Tabs => {
                let _ = performance::close_hidden(&app.root);
            }
        }
    }
    true
}

#[cfg(test)]
mod prefs_effects_tests;
