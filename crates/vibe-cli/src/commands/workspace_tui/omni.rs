//! Shell-level search and published-package navigation. All painting uses snapshots.
use super::{
    published::PublishedLink,
    search_everywhere::{Item, SearchOutcome, SearchState, Target},
    *,
};
use crate::commands::tree::tui::ui::Window;
use ratatui_core::text::{Line, Span};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEventKind, KeyModifiers};

#[derive(Default)]
pub(super) struct Navigation {
    pub(super) search: SearchState,
    links: Vec<PublishedLink>,
    chooser: Option<(Vec<PublishedLink>, usize)>,
}
impl WorkspaceApp {
    fn project_coord(&self) -> Option<&str> {
        self.tree
            .as_ref()
            .map(|t| t.tree.project.self_coord.as_str())
            .filter(|s| s.contains('/'))
    }
    fn update_links(&mut self) {
        self.omni.links = self
            .project_coord()
            .map(|c| self.repos.published_matches(c))
            .unwrap_or_default();
    }
    fn search_items(&self) -> Vec<Item> {
        let mut items = self.repos.search_rows();
        items.extend(search_providers::collect(self));
        items.extend(quick_actions::items(self));
        items
    }
    pub(super) fn poll_navigation(&mut self, changed: bool) -> bool {
        let index = self.repos.poll_index();
        let provider = if self.active != Screen::Network {
            search_providers::poll(self)
        } else {
            false
        };
        if changed || index {
            self.update_links();
        }
        if self.omni.search.is_open() && (changed || index || provider) {
            let items = self.search_items();
            self.omni.search.replace_items(items);
        }
        index || provider
    }
    pub(super) fn draw_published_pill(
        &self,
        bar: Rect,
        used: u16,
        buf: &mut Buffer,
        theme: &Theme,
    ) -> Option<Rect> {
        let link = self.omni.links.first()?;
        let full = if self.omni.links.len() == 1 {
            format!(
                " ↗ {} @{}  [g] ",
                repos::safe_text(&link.repo),
                repos::safe_text(&link.version)
            )
        } else {
            format!(
                " ↗ {} {} [g] ",
                self.omni.links.len(),
                self.lang.tr("repos", "реп.")
            )
        };
        let free = bar.right().saturating_sub(used);
        let label = if Span::raw(&full).width() <= free as usize {
            &full
        } else {
            "↗ [g]"
        };
        let width = Span::raw(label).width() as u16;
        if free >= width {
            buf.set_stringn(
                bar.right() - width,
                bar.y,
                label,
                width as usize,
                theme.status_value(),
            );
            return Some(Rect::new(bar.right() - width, bar.y, width, 1));
        }
        None
    }
    pub(super) fn navigation_open(&self) -> bool {
        self.omni.search.is_open() || self.omni.chooser.is_some()
    }
    pub(super) fn draw_navigation(&mut self, area: Rect, buf: &mut Buffer) {
        if self.omni.search.is_open() {
            search_render::draw_with_hits(
                area,
                buf,
                &self.omni.search,
                &self.theme,
                self.lang,
                &mut self.mouse.hits,
            );
        } else if let Some((links, idx)) = &self.omni.chooser {
            let inner = Window::centered(
                area,
                buf,
                Line::styled(
                    self.lang.tr(
                        " Published in · Choose repository ",
                        " Опубликовано · Выберите репозиторий ",
                    ),
                    self.theme.title(),
                ),
                area.width.min(70),
                area.height.min(links.len().min(14) as u16 + 3),
                &self.theme,
            );
            let offset = idx.saturating_sub(inner.height.saturating_sub(1) as usize);
            for (row, (i, link)) in links
                .iter()
                .enumerate()
                .skip(offset)
                .take(inner.height as usize)
                .enumerate()
            {
                buf.set_stringn(
                    inner.x,
                    inner.y + row as u16,
                    format!(
                        "{} {} · {} · {} · {}",
                        if i == *idx { "▸" } else { " " },
                        repos::safe_text(&link.repo),
                        repos::safe_text(&link.version),
                        link.kind,
                        link.scope
                    ),
                    inner.width as usize,
                    if i == *idx {
                        self.theme.selection()
                    } else {
                        self.theme.text()
                    },
                );
            }
        }
    }
    fn go_published(&mut self, link: &PublishedLink) {
        if self
            .repos
            .jump_package(&link.repo, &link.scope, &link.coordinate)
        {
            self.active = Screen::Repos;
            self.flash = None;
        } else {
            self.unavailable();
        }
    }
    pub(super) fn unavailable(&mut self) {
        self.flash = Some(crate::commands::tree::tui::ui::Toast::new(
            self.lang.tr(
                "Target unavailable; refresh and try again",
                "Цель недоступна; обновите данные и повторите",
            ),
            crate::commands::tree::tui::ui::ToastKind::Warning,
            std::time::Duration::from_secs(4),
        ));
    }
    pub(super) fn navigation_event(
        &mut self,
        event: &Event,
        captures: bool,
    ) -> Result<Option<Control<AppEvent>>> {
        let Event::Key(k) = event else {
            return Ok(None);
        };
        if self.omni.search.is_open() {
            if let SearchOutcome::Selected(target) = self.omni.search.handle(*k) {
                self.flash = None;
                return Ok(Some(self.teleport(target)?));
            }
            return Ok(Some(Control::Changed));
        }
        if let Some((links, i)) = &mut self.omni.chooser {
            if k.kind == KeyEventKind::Press {
                match k.code {
                    KeyCode::Esc => self.omni.chooser = None,
                    KeyCode::Up => *i = i.saturating_sub(1),
                    KeyCode::Down => *i = (*i + 1).min(links.len().saturating_sub(1)),
                    KeyCode::Enter => {
                        let chosen = links.get(*i).cloned();
                        self.omni.chooser = None;
                        if let Some(link) = chosen {
                            self.go_published(&link);
                        }
                    }
                    _ => {}
                }
            }
            return Ok(Some(Control::Changed));
        }
        let trigger = matches!(
            (k.code, k.modifiers),
            (KeyCode::F(1), KeyModifiers::NONE) | (KeyCode::Char('k' | 'K'), KeyModifiers::CONTROL)
        );
        let trigger = trigger
            || (matches!(k.code, KeyCode::Char('p' | 'P'))
                && (k.modifiers == KeyModifiers::CONTROL
                    || k.modifiers == (KeyModifiers::CONTROL | KeyModifiers::SHIFT)));
        if trigger && k.kind == KeyEventKind::Press {
            if captures && !(self.active == Screen::Repos && self.repos.palette_allowed()) {
                return Ok(None);
            }
            if self.active == Screen::Settings
                && self
                    .settings
                    .as_ref()
                    .is_some_and(|s| s.has_unsaved_changes())
            {
                self.flash = Some(crate::commands::tree::tui::ui::Toast::new(
                    self.lang.tr(
                        "Save or reset settings before searching",
                        "Сохраните или сбросьте изменения перед поиском",
                    ),
                    crate::commands::tree::tui::ui::ToastKind::Warning,
                    std::time::Duration::from_secs(4),
                ));
            } else {
                search_providers::prepare(self)?;
                self.repos.start_index();
                self.flash = None;
                let items = self.search_items();
                self.omni
                    .search
                    .open(self.active, self.tree.is_some(), items);
            }
            return Ok(Some(Control::Changed));
        }
        if k.kind == KeyEventKind::Press && k.code == KeyCode::Char('g') && k.modifiers.is_empty() {
            if self.active == Screen::Tree && !captures {
                self.update_links();
                match self.omni.links.as_slice() {
                    [] => {}
                    [one] => self.go_published(&one.clone()),
                    _ => self.omni.chooser = Some((self.omni.links.clone(), 0)),
                };
                return Ok(Some(Control::Changed));
            }
            if self.active == Screen::Repos
                && let Some(tree) = &mut self.tree
                && self
                    .repos
                    .return_from_profile(&tree.tree.project.self_coord)
            {
                search_providers::select_root(tree);
                self.active = Screen::Tree;
                self.flash = None;
                return Ok(Some(Control::Changed));
            }
        }
        Ok(None)
    }
    fn teleport(&mut self, target: Target) -> Result<Control<AppEvent>> {
        let ok = match target {
            Target::Repo { repo, scope } => {
                let ok = self.repos.jump_repo(&repo, &scope);
                if ok {
                    self.active = Screen::Repos;
                }
                ok
            }
            Target::Package {
                repo,
                scope,
                coordinate,
            } => {
                let ok = self.repos.jump_package(&repo, &scope, &coordinate);
                if ok {
                    self.active = Screen::Repos;
                }
                ok
            }
            Target::Telegram { account, repo } => {
                search_providers::jump_telegram(self, account.as_deref(), repo.as_deref())
            }
            Target::Torrent { info_hash } => {
                let selected = self.tg.select_torrent(&info_hash);
                if selected {
                    self.active = Screen::Network;
                }
                selected
            }
            Target::Setting { page, key } => {
                search_providers::jump_setting(self, &page, key.as_deref())?
            }
            Target::Tree(id) => search_providers::jump_tree(self, &id),
            Target::Contrib { area, package } => {
                let selected = self.contrib.focus(&area, package.as_deref());
                if selected {
                    self.activate_contrib();
                    self.active = Screen::Contribute;
                }
                selected
            }
            Target::Action(action) => return quick_actions::run(self, action),
        };
        if !ok {
            self.unavailable();
        }
        Ok(Control::Changed)
    }
}
