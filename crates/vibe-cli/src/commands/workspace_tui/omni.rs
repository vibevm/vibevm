#![deny(unsafe_code)]
//! Shell-level search and published-package navigation. All painting uses snapshots.
use super::{
    published::PublishedLink,
    search_everywhere::{Activation, Item, SearchOutcome, SearchState, Target},
    *,
};
use crate::commands::tree::tui::ui::system::{
    hint_bar::HintEntry,
    modal::{ListRow, Modal, ModalBlock, ModalKind, ModalSpec},
};
use ratatui_core::text::Span;
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEventKind};

#[derive(Default)]
pub(super) struct Navigation {
    pub(super) search: SearchState,
    keymap_revision: u64,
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
    fn search_items(&self) -> (Vec<Item>, Vec<Target>) {
        let mut items = self.repos.search_rows();
        items.extend(search_providers::collect(self));
        let supplemental = self.checkout_search_items(&mut items);
        items.extend(quick_actions::items(self));
        (items, supplemental)
    }
    pub(super) fn refresh_search_items(&mut self) {
        // Evaluate actions against the underlying screen, not the search overlay.
        let open = std::mem::take(&mut self.omni.search.is_open);
        let (items, supplemental) = self.search_items();
        self.omni.search.is_open = open;
        self.omni.search.supplemental = supplemental;
        self.omni.search.replace_items(items);
        self.omni.keymap_revision = self.user_keymap.revision;
    }
    pub(super) fn poll_navigation(&mut self, changed: bool) -> bool {
        if !self.omni.search.is_open() && self.omni.search.agents.lingering() {
            self.sync_agent_hits();
        }
        let changed = changed
            || (self.omni.search.is_open()
                && self.omni.keymap_revision != self.user_keymap.revision);
        let index = self.repos.poll_index();
        let provider = if self.active != Screen::Network {
            search_providers::poll(self)
        } else {
            false
        };
        if changed || index {
            self.update_links();
        }
        let fts = self.sync_fts();
        if self.omni.search.is_open() && (changed || index || provider || fts) {
            self.refresh_search_items();
        }
        index || provider || fts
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
            let labels: Vec<_> = links
                .iter()
                .map(|link| {
                    format!(
                        "{} · {} · {} · {}",
                        repos::safe_text(&link.repo),
                        repos::safe_text(&link.version),
                        link.kind,
                        link.scope
                    )
                })
                .collect();
            let rows = labels
                .iter()
                .enumerate()
                .map(|(i, label)| ListRow {
                    label,
                    active: i == *idx,
                })
                .collect();
            let l = self.lang;
            let spec = ModalSpec {
                kind: ModalKind::List,
                title: l.tr(
                    "Published in · Choose repository",
                    "Опубликовано · Выберите репозиторий",
                ),
                blocks: vec![ModalBlock::ListRows(rows)],
                buttons: vec![],
                focused_button: 0,
                max_width: 70,
                max_height: 18,
                hint_entries: [
                    ("Enter", l.tr("Open", "Открыть")),
                    ("Esc", l.tr("Cancel", "Отмена")),
                    ("↑/↓", l.tr("Select", "Выбрать")),
                ]
                .into_iter()
                .enumerate()
                .map(|(i, (key, label))| HintEntry {
                    key,
                    label,
                    priority: i as u8,
                    is_help: false,
                })
                .collect(),
            };
            Modal::paint(area, &spec, &self.theme, buf);
        }
    }
    fn go_published(&mut self, link: &PublishedLink) {
        self.navigate(
            Screen::Repos,
            super::NavIntent::Select(Target::Package {
                repo: link.repo.clone(),
                scope: link.scope.clone(),
                coordinate: link.coordinate.clone(),
            }),
        );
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
            use ratatui_crossterm::crossterm::event::KeyModifiers as M;
            if k.kind == KeyEventKind::Press
                && matches!(
                    (k.code, k.modifiers),
                    (KeyCode::F(2), M::NONE) | (KeyCode::Char('k' | 'K'), M::ALT)
                )
            {
                self.omni.search.close();
                let query = self.omni.search.query.clone();
                help_modal::open_with_query(self, &query);
                return Ok(Some(Control::Changed));
            }
            if let SearchOutcome::Selected { target, activation } = self.omni.search.handle(*k) {
                if let Target::Agent(id) = &target {
                    return Ok(Some(self.activate_agent(id, activation)));
                }
                if let Target::Action(search_everywhere::Action::Catalog(entry)) = &target {
                    if entry.addr.group() == "vibe.agents" && !self.is_selector() && !entry.disabled
                    {
                        self.omni.search.accept(target.clone());
                        if self.navigate(Screen::Agents, super::NavIntent::Plain) {
                            self.roster.inbox_active = false;
                            let p = &mut self.roster.pult;
                            let selected = p.selected().cloned();
                            p.stage.sync(&self.roster.snapshot.rows);
                            p.stage.action(entry.addr.name(), selected);
                        }
                        return Ok(Some(Control::Changed));
                    }
                    if entry.addr.group() == "core"
                        && entry.addr.name().starts_with("agents.")
                        && !self.is_selector()
                    {
                        self.omni.search.accept(target.clone());
                        return Ok(Some(self.agent_action(entry.addr.name())));
                    }
                    if activation == Activation::Alternate || entry.disabled {
                        return Ok(Some(Control::Changed));
                    }
                    self.omni.search.accept(target.clone());
                    if entry.editor.is_some() && entry.bindings.is_empty() {
                        self.invoke_editor_command(entry.addr.clone());
                        return Ok(Some(Control::Changed));
                    }
                    return shortcuts_view::run_action(self, &entry.addr, entry.group == 2)
                        .map(Some);
                }
                if let Target::Action(action) = &target
                    && !self.allow_action(action)
                {
                    return Ok(Some(self.inspection_only()));
                }
                let alternate = activation == Activation::Alternate;
                let jump = match &target {
                    Target::Worktree { common_dir, path } if !alternate => Some((
                        Screen::Worktrees,
                        NavIntent::FocusWorktree {
                            common_dir: common_dir.clone(),
                            path: path.clone(),
                        },
                    )),
                    Target::Dir { path } if !alternate => Some((
                        Screen::Files,
                        NavIntent::OpenFiles {
                            left: path.clone(),
                            right: None,
                        },
                    )),
                    Target::Dir { path }
                        if !self
                            .search_dir_meta(path)
                            .is_some_and(|m| m.vibe_coord.is_some()) =>
                    {
                        self.worktree_notice(self.lang.tr(
                            "Not a confirmed Vibe project",
                            "Это не подтверждённый проект Vibe",
                        ));
                        return Ok(Some(Control::Changed));
                    }
                    Target::Worktree { path, .. } | Target::Dir { path } => {
                        Some((Screen::Tree, NavIntent::OpenProject(path.clone())))
                    }
                    _ if alternate => {
                        self.worktree_notice(
                            self.lang
                                .tr("No alternate action", "Нет альтернативного действия"),
                        );
                        return Ok(Some(Control::Changed));
                    }
                    _ => None,
                };
                self.flash = None;
                if let Some((screen, intent)) = jump {
                    if self.navigate(screen, intent) {
                        self.omni.search.accept(target);
                    }
                } else {
                    self.omni.search.accept(target.clone());
                    return Ok(Some(self.teleport(target)?));
                }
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
        let trigger = self
            .shell_action(event, false)
            .is_some_and(|a| a.name() == "search");
        if trigger && k.kind == KeyEventKind::Press {
            return self.open_search_action(captures);
        }
        if (self.active == Screen::Tree
            && self
                .local_action(event, "tree")
                .is_some_and(|a| a.name() == "repos"))
            || (self.active == Screen::Repos
                && k.kind == KeyEventKind::Press
                && self.repos.tree_shortcut(*k))
        {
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
                self.navigate(Screen::Tree, super::NavIntent::Plain);
                return Ok(Some(Control::Changed));
            }
        }
        Ok(None)
    }
    pub(super) fn open_search_action(
        &mut self,
        captures: bool,
    ) -> Result<Option<Control<AppEvent>>> {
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
            self.open_workspace_search(false);
        }
        Ok(Some(Control::Changed))
    }
    pub(super) fn open_workspace_search(&mut self, actions: bool) {
        self.update_checkout_index();
        self.flash = None;
        self.omni.keymap_revision = self.user_keymap.revision;
        let (items, _) = self.search_items();
        let state = &mut self.omni.search;
        state.editor_context = self.file_edit.is_some();
        state.agents.init(&self.roster, self.lang);
        state.snapshot_logs(&self.roster.pult.stage);
        state.open(self.active, self.tree.is_some(), items);
        if actions
            && let Some(i) = state
                .tabs
                .iter()
                .position(|tab| *tab == Some(search_everywhere::Category::Action))
        {
            state.mouse_tab(i);
        }
    }
    fn teleport(&mut self, target: Target) -> Result<Control<AppEvent>> {
        let screen = match &target {
            Target::Worktree { .. } | Target::Dir { .. } => return Ok(Control::Continue),
            Target::Repo { .. } | Target::Package { .. } => Screen::Repos,
            Target::Telegram { .. } | Target::Torrent { .. } => Screen::Network,
            Target::Setting { .. } => Screen::Settings,
            Target::Contrib { .. } => Screen::Contribute,
            Target::Tree(_) => Screen::Tree,
            Target::Agent(_) => return Ok(Control::Continue),
            Target::Action(action) => return quick_actions::run(self, action.clone()),
        };
        self.navigate(screen, super::NavIntent::Select(target));
        Ok(Control::Changed)
    }
}
