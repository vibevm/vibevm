#![deny(unsafe_code)]
use super::{Theme, UiLang};
mod ordering;
#[cfg(test)]
mod prefs_effects_tests;
use super::worktrees::signals;
use crate::commands::tree::tui::{
    theme::Role,
    ui::{editor_chrome::draw_agents_fkeys, system::panel::Panel},
};
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    text::{Line, Span},
};
use ratatui_crossterm::crossterm::event::{Event, KeyCode, KeyEventKind};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};
use vibe_wt::{
    WtEnv,
    config::ApprovalsStore,
    recipe::{
        catalog::{Catalog, Kind, Project},
        import::effective,
    },
};
// The shared shell reserves the leading header for repository coordinates.
// A catalog without coordinates still needs a location; never cover an origin or shortcut.
pub(super) fn breadcrumb(area: Rect, b: &mut Buffer, t: &Theme, section: &str) {
    let y = b.area.y;
    if area.y <= y || area.is_empty() {
        return;
    }
    let sep = if t.tier() == crate::commands::tree::tui::theme::Tier::T0 {
        " > "
    } else {
        " ▸ "
    };
    let text = format!("vibevm{sep}{section}");
    let width = Line::raw(&text).width() as u16;
    if width <= area.width && (area.x..area.x + width).all(|x| b[(x, y)].symbol() == " ") {
        b.set_string(area.x, y, text, t.key_desc());
    }
}
#[derive(Default)]
pub(super) struct Projects {
    rows: Option<Vec<Project>>,
    cursor: usize,
    details: Option<String>,
    moving: Option<Project>,
    groups: Vec<Project>,
    linked: HashMap<PathBuf, Vec<PathBuf>>,
    roster_paths: Vec<PathBuf>,
}
impl Projects {
    fn load(&mut self, l: UiLang) {
        if self.rows.is_none() {
            self.linked.clear();
            match Catalog::load(&WtEnv::from_process()) {
                Ok(c) => {
                    let mut rows: Vec<_> = c.rows.into_iter().filter(|p| !p.hidden).collect();
                    if let Ok(root) = std::env::current_dir()
                        && let Ok(loaded) = crate::commands::prefs::load(&root)
                        && let Ok(s) =
                            vibe_settings::agents::AgentSettings::resolve_checked(&loaded.raw)
                    {
                        self.cursor = ordering::arrange(&mut rows, &s.values, |p| {
                            if p.host == "local" {
                                p.root.symlink_metadata().ok()?.modified().ok()
                            } else {
                                None
                            }
                        });
                    }
                    self.rows = Some(rows);
                }
                Err(_) => {
                    self.rows = Some(vec![]);
                    self.details = Some(l.tr("Catalog unavailable", "Каталог недоступен").into())
                }
            }
        }
    }
    fn list(&self) -> &[Project] {
        if self.moving.is_some() {
            &self.groups
        } else {
            self.rows.as_deref().unwrap_or_default()
        }
    }
    fn summary(p: &Project, l: UiLang) -> String {
        let path = p.root.display();
        if p.kind != Kind::Git || p.host != "local" {
            return format!("{} · {path}", p.host);
        }
        let env = WtEnv::from_process();
        if let Err(e) = vibe_wt::recipe::RecipePair::load(&p.root) {
            let label = if e.to_string().contains("RECIPE_KEY_COLLISION") {
                l.tr("Recipe key collision", "Конфликт ключей рецепта")
            } else {
                l.tr("Invalid recipe", "Ошибка рецепта")
            };
            return format!("{label} · {path}");
        }
        let summary = (|| -> Option<String> {
            let recipe = effective(&p.root, &env).ok()??;
            let repo = vibe_wt::git::RepoContext::discover(&p.root).ok()?;
            let key = repo.git_common_dir.to_str()?;
            Self::recipe_trust(&env, key, &recipe, l)
        })();
        match summary {
            Some(text) => text,
            None => format!(
                "{} · {path}",
                l.tr("No readable recipe", "Нет доступного рецепта")
            ),
        }
    }
    fn recipe_trust(
        env: &WtEnv,
        key: &str,
        recipe: &vibe_wt::recipe::Workspace,
        l: UiLang,
    ) -> Option<String> {
        let store = ApprovalsStore::for_env(env).ok()?;
        let (mut trusted, mut pending) = (Vec::new(), Vec::new());
        // Match recipe dispatch: the same text can be approved in only one phase.
        let mut classify = |kind: &str, script: &String| {
            if store.allows(key, kind, script) {
                trusted.push(script.clone());
            } else {
                pending.push(script.clone());
            }
        };
        let life = &recipe.lifecycle;
        for (kind, scripts) in [
            ("setup", &life.setup),
            ("initialize", &life.init),
            ("refresh", &life.refresh),
            ("archive", &life.archive),
        ] {
            for script in scripts {
                classify(kind, script);
            }
        }
        for c in &recipe.companions {
            classify(
                if c.id == "issue" {
                    "issue_command"
                } else {
                    "commands"
                },
                &c.script,
            );
        }
        Some(Self::trust(&trusted, &pending, l))
    }
    fn trust(trusted: &[String], pending: &[String], l: UiLang) -> String {
        let n = trusted.len();
        let mut text = format!("{} {n}/{}", l.tr("Trusted", "Доверено"), n + pending.len());
        for (scripts, permission) in [
            (
                trusted,
                l.tr("run without confirmation", "запуск без подтверждения"),
            ),
            (pending, l.tr("require review", "нужна проверка")),
        ] {
            if !scripts.is_empty() {
                text.push_str(&format!(" · {} — {permission}", scripts.join(", ")));
            }
        }
        text
    }
    pub(super) fn handle(&mut self, event: &Event, l: UiLang) -> bool {
        let Event::Key(k) = event else { return false };
        if k.kind == KeyEventKind::Release || !k.modifiers.is_empty() {
            return false;
        }
        self.load(l);
        let last = self.list().len().saturating_sub(1);
        match k.code {
            KeyCode::Up => self.cursor = self.cursor.saturating_sub(1),
            KeyCode::Down => self.cursor = (self.cursor + 1).min(last),
            KeyCode::PageUp => self.cursor = self.cursor.saturating_sub(10),
            KeyCode::PageDown => self.cursor = (self.cursor + 10).min(last),
            KeyCode::Home => self.cursor = 0,
            KeyCode::End => self.cursor = last,
            KeyCode::F(5) => {
                self.rows = None;
                self.cursor = 0;
                self.moving = None
            }
            KeyCode::Esc if self.moving.is_some() || self.details.is_some() => {
                self.moving = None;
                self.cursor = 0
            }
            KeyCode::F(6) if self.moving.is_none() => {
                if let Some(p) = self
                    .list()
                    .get(self.cursor)
                    .cloned()
                    .filter(|p| p.kind == Kind::Git)
                {
                    self.groups = self
                        .list()
                        .iter()
                        .filter(|g| g.kind == Kind::Group && g.host == p.host)
                        .cloned()
                        .collect();
                    self.groups.sort_by_key(|g| g.id.clone());
                    self.groups.dedup_by_key(|g| g.id.clone());
                    self.moving = Some(p);
                    self.cursor = 0
                }
            }
            KeyCode::Enter | KeyCode::F(3) => {
                if let Some(p) = self.list().get(self.cursor).cloned() {
                    if let Some(src) = self.moving.take() {
                        let result = Catalog::update(&WtEnv::from_process(), |c| {
                            if c.rows.iter().any(|g| {
                                g.id == p.id && g.host == src.host && g.kind == Kind::Group
                            }) && let Some(r) = c.rows.iter_mut().find(|r| {
                                r.id == src.id
                                    && r.host == src.host
                                    && r.root == src.root
                                    && r.kind == Kind::Git
                            }) {
                                r.parent = Some(p.id.clone());
                                return Ok(());
                            }
                            Err(vibe_wt::error::WtError::InvalidInput {
                                field: "group".into(),
                                reason: "registration changed".into(),
                            })
                        });
                        self.rows = None;
                        self.cursor = 0;
                        self.details = result
                            .err()
                            .map(|_| l.tr("Move failed", "Ошибка перемещения").into());
                    } else {
                        self.details = Some(Self::summary(&p, l))
                    }
                }
                return true;
            }
            _ => return false,
        }
        self.details = None;
        true
    }
    pub(super) fn draw(
        &mut self,
        a: Rect,
        b: &mut Buffer,
        t: &Theme,
        l: UiLang,
        rows: &[vibe_agents::AgentStatusRecord],
    ) {
        self.load(l);
        if a.height < 4 {
            return;
        }
        breadcrumb(a, b, t, l.tr("Projects", "Проекты"));
        let title = if self.moving.is_some() {
            l.tr("Move to group", "В группу")
        } else {
            l.tr("Projects", "Проекты")
        };
        let inner = Panel::paint(
            Rect {
                height: a.height - 1,
                ..a
            },
            title,
            true,
            t,
            b,
        );
        let h = inner.height.saturating_sub(1) as usize;
        let start = (self.cursor + 1).saturating_sub(h);
        // Only refresh linked checkout membership on catalog or roster changes.
        let paths: Vec<PathBuf> = rows
            .iter()
            .filter(|r| r.owner.workspace.host.0 == "local")
            .map(|r| PathBuf::from(&r.owner.workspace.worktree_id))
            .collect();
        if paths != self.roster_paths {
            self.linked.clear();
            self.roster_paths = paths;
        }
        if !self.roster_paths.is_empty() && self.moving.is_none() {
            for p in self
                .rows
                .iter()
                .flatten()
                .skip(start)
                .take(h)
                .filter(|p| p.kind == Kind::Git && p.host == "local")
            {
                self.linked.entry(p.root.clone()).or_insert_with(|| {
                    vibe_wt::RepoContext::discover(&p.root)
                        .and_then(|r| r.list_worktrees())
                        .unwrap_or_default()
                        .into_iter()
                        .map(|w| w.path)
                        .collect()
                });
            }
        }
        for (i, p) in self.list().iter().enumerate().skip(start).take(h) {
            let (icon, kind) = match p.kind {
                Kind::Git => ("⎇", "Git"),
                Kind::Group => ("◆", l.tr("Group", "Группа")),
                Kind::Folder => ("▣", l.tr("Folder", "Папка")),
                Kind::Task => ("▤", l.tr("Task folder", "Папка задачи")),
            };
            let selected = i == self.cursor;
            let name = super::agents_bridge::display_text(&p.name, false, l);
            let mut candidates = signals::Candidates::default();
            if p.kind != Kind::Group {
                for row in rows {
                    let workspace = &row.owner.workspace;
                    let path = Path::new(&workspace.worktree_id);
                    if workspace.host.0 == p.host
                        && !p.root.as_os_str().is_empty()
                        && (path.starts_with(&p.root)
                            || self
                                .linked
                                .get(&p.root)
                                .is_some_and(|linked| linked.iter().any(|w| w == path)))
                    {
                        candidates.push(row, rows);
                    }
                }
            }
            let signal = candidates
                .select()
                .map_or_else(Span::default, |(agent, creating)| {
                    let glyph = signals::glyph(&agent.mark);
                    let label = if agent.rank == vibe_wt::cards::Rank::WaitingPage {
                        format!("{glyph} {} ", signals::waiting(l))
                    } else {
                        format!("{glyph} ")
                    };
                    Span::styled(label, signals::style(t, creating))
                });
            let line = Line::from(vec![
                Span::styled(
                    if selected { "▎ " } else { "  " },
                    t.role_fg_bold(Role::Rose),
                ),
                signal,
                Span::styled(
                    format!("{name:28} "),
                    if selected {
                        t.role_fg_bold(Role::Text)
                    } else {
                        t.role_fg(Role::Text)
                    },
                ),
                Span::styled(
                    format!("{} {icon} {kind:15}", p.monogram()),
                    p.color.parse::<ratatui_core::style::Color>().map_or_else(
                        |_| t.role_fg(Role::Text),
                        |color| t.role_fg(Role::Text).fg(color),
                    ),
                ),
                Span::styled(
                    super::agents_bridge::display_text(
                        &format!(
                            "{} · {}",
                            if p.host == "local" {
                                l.tr("local", "локально")
                            } else {
                                &p.host
                            },
                            p.root.display()
                        ),
                        false,
                        l,
                    ),
                    t.role_fg(Role::Subtext),
                ),
            ]);
            b.set_line(inner.x, inner.y + (i - start) as u16, &line, inner.width);
        }
        if inner.height > 0 {
            let text = self.details.as_deref().unwrap_or_else(|| {
                if self.list().is_empty() {
                    l.tr("No entries", "Нет записей")
                } else {
                    l.tr("Enter: details", "Enter: сведения")
                }
            });
            b.set_line(
                inner.x,
                inner.bottom() - 1,
                &Line::styled(
                    super::agents_bridge::display_text(text, false, l),
                    t.role_fg(Role::Subtext),
                ),
                inner.width,
            );
        }
        draw_agents_fkeys(
            Rect {
                y: a.bottom() - 1,
                height: 1,
                ..a
            },
            &[
                ("F1", l.tr("Search", "Поиск")),
                ("F3", l.tr("Recipe", "Рецепт")),
                ("F5", l.tr("Refresh", "Обновить")),
                ("F6", l.tr("Move to group", "В группу")),
                ("F9", l.tr("Menu", "Меню")),
                ("F10", l.tr("Quit", "Выход")),
            ],
            t,
            b,
        );
    }
}
#[test]
fn projects_navigation() {
    let mut state = Projects {
        rows: Some(vec![
            Project::new(std::path::Path::new("/a"), Kind::Folder, "local"),
            Project::new(std::path::Path::new("/b"), Kind::Task, "local"),
        ]),
        ..Default::default()
    };
    assert!(state.handle(&Event::Key(KeyCode::Down.into()), UiLang::En));
    assert_eq!(state.cursor, 1);
    assert!(state.handle(&Event::Key(KeyCode::Enter.into()), UiLang::En));
    assert!(state.details.unwrap().contains("/b"));
}

#[cfg(test)]
pub(super) mod captures;

#[test]
fn project_signal_spans_workspaces_in_both_languages() {
    use crate::commands::tree::tui::theme::{PaletteName, Tier};
    use vibe_agents::{AttentionState as State, Tier1Agent};
    let t = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let a = Rect::new(0, 0, 160, 20);
    let mut state = Projects {
        rows: Some(vec![Project::new(
            Path::new("/repo"),
            Kind::Folder,
            "local",
        )]),
        ..Default::default()
    };
    for (lang, copy) in [
        (UiLang::En, "Page waiting for response"),
        (UiLang::Ru, "Страница ждёт ответа"),
    ] {
        let mut rows = vec![
            signals::record("/repo/a", "lead", State::Working),
            signals::record("/repo/b", "browser", State::Asking),
            signals::record("/repo-other", "lead", State::Failed),
        ];
        let mut draw = |rows: &[_]| {
            let mut b = Buffer::empty(a);
            state.draw(a, &mut b, &t, lang, rows);
            b.content.iter().map(|c| c.symbol()).collect::<String>()
        };
        assert!(draw(&rows).contains(copy));
        let mut urgent = signals::record("/repo/c", "lead", State::Failed);
        urgent.owner.provider = Some(Tier1Agent::Claude);
        rows.push(urgent);
        let text = draw(&rows);
        assert!(text.contains('✳') && !text.contains(copy));
    }
}

#[test]
fn projects_only_shows_bound_keys() {
    use crate::commands::tree::tui::theme::{PaletteName, Tier};
    let t = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let a = Rect::new(0, 0, 160, 30);
    let mut b = Buffer::empty(a);
    let mut state = Projects {
        rows: Some(vec![]),
        ..Default::default()
    };
    state.draw(a, &mut b, &t, UiLang::Ru, &[]);
    let bar: String = b.content[b.content.len() - usize::from(a.width)..]
        .iter()
        .map(|c| c.symbol())
        .collect();
    for k in ["F2", "F4", "F7", "F8"] {
        assert!(!bar.contains(k), "{bar}");
    }
    assert!(bar.contains("F6"), "{bar}");
}

#[test]
fn project_trust_reads_legacy_without_migration_and_respects_phase() {
    use vibe_wt::recipe::digest;
    let temp = tempfile::tempdir().unwrap();
    let env = WtEnv {
        xdg_config_home: Some(temp.path().to_owned()),
        ..Default::default()
    };
    let dir = env.vwt_config_dir().unwrap();
    std::fs::create_dir_all(&dir).unwrap();
    let legacy = dir.join("approvals.toml");
    let raw = "[projects]\n";
    std::fs::write(&legacy, raw).unwrap();
    let path = env.approvals_path().unwrap();
    let recipe =
        toml::from_str("workspace_version=1\n[lifecycle]\nsetup=[\"build\"]\ninit=[\"build\"]")
            .unwrap();
    let summary = || Projects::recipe_trust(&env, "repo", &recipe, UiLang::En).unwrap();
    assert!(summary().starts_with("Trusted 0/2"));
    assert!(!path.exists());
    let grant = format!(
        "[agents.repo.hook_trust_approvals.{}.initialize]\ncontent_hash=\"{}\"\napproved_at=1\n",
        digest(b"repo"),
        digest(b"build")
    );
    std::fs::write(&path, &grant).unwrap();
    assert!(summary().starts_with("Trusted 1/2"));
    assert_eq!(std::fs::read_to_string(path).unwrap(), grant);
    assert_eq!(std::fs::read_to_string(legacy).unwrap(), raw);
}
