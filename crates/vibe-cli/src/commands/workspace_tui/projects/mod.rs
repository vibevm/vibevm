#![deny(unsafe_code)]
use super::{Theme, UiLang};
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
use vibe_wt::{
    WtEnv,
    config::ApprovalsStore,
    recipe::{
        catalog::{Catalog, Kind, Project},
        import::effective,
    },
};
#[derive(Default)]
pub(super) struct Projects {
    rows: Option<Vec<Project>>,
    cursor: usize,
    details: Option<String>,
    moving: Option<Project>,
    groups: Vec<Project>,
}
impl Projects {
    fn load(&mut self, l: UiLang) {
        if self.rows.is_none() {
            match Catalog::load(&WtEnv::from_process()) {
                Ok(c) => self.rows = Some(c.rows.into_iter().filter(|p| !p.hidden).collect()),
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
        let count = (|| -> Option<(usize, usize)> {
            let recipe = effective(&p.root, &env).ok()??;
            let repo = vibe_wt::git::RepoContext::discover(&p.root).ok()?;
            let key = repo.git_common_dir.to_str()?;
            let store = ApprovalsStore::load(&env.approvals_path()?).ok()?;
            Some((
                recipe
                    .scripts()
                    .filter(|s| store.is_approved(key, s))
                    .count(),
                recipe.scripts().count(),
            ))
        })();
        match count {
            Some((n, total)) => format!("{} {n}/{total} · {path}", l.tr("Trusted", "Доверено")),
            None => format!(
                "{} · {path}",
                l.tr("No readable recipe", "Нет доступного рецепта")
            ),
        }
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
    pub(super) fn draw(&mut self, a: Rect, b: &mut Buffer, t: &Theme, l: UiLang) {
        self.load(l);
        if a.height < 4 {
            return;
        }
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
        for (i, p) in self.list().iter().enumerate().skip(start).take(h) {
            let kind = match p.kind {
                Kind::Git => "Git",
                Kind::Group => l.tr("Group", "Группа"),
                Kind::Folder => l.tr("Folder", "Папка"),
                Kind::Task => l.tr("Task folder", "Папка задачи"),
            };
            let role = if i == self.cursor {
                Role::Iris
            } else {
                Role::Text
            };
            let name = super::agents_bridge::display_text(&p.name, false, l);
            let line = Line::from(vec![
                Span::styled(
                    format!(
                        "{} [{}] ",
                        if i == self.cursor { ">" } else { " " },
                        p.monogram()
                    ),
                    t.role_fg_bold(Role::Foam),
                ),
                Span::styled(format!("{name:28} {kind:18}"), t.role_fg(role)),
                Span::styled(
                    super::agents_bridge::display_text(
                        &format!("{} · {}", p.host, p.root.display()),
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
                ("F3", l.tr("Recipe", "Рецепт")),
                ("F5", l.tr("Refresh", "Обновить")),
                ("F6", l.tr("Move to group", "В группу")),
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
