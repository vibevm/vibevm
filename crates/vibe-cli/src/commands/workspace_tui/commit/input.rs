#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use ratatui_crossterm::crossterm::event::{
    Event, KeyCode as K, KeyEvent, KeyEventKind, KeyModifiers as M,
};
pub(crate) enum CommitAction {
    Handled,
    Edit(PathBuf, Option<usize>),
    OpenInFiles(PathBuf),
}
impl CommitScreenState {
    pub(super) fn toggle_amend(&mut self, selector: bool, lang: UiLang) {
        if self.refuse_mutation(selector, lang) {
            return;
        }
        self.amend_req_id = self.amend_req_id.wrapping_add(1);
        self.amend = !self.amend;
        self.amend_preview = None;
        if self.amend {
            self.enqueue(Command::LoadAmendPreview {
                req_id: self.amend_req_id,
            });
        } else if matches!(
            &self.overlay,
            Some(Overlay::DangerConfirm(Confirmation {
                action: ConfirmAction::Amend { .. },
                ..
            }))
        ) {
            self.push_after_commit = false;
            self.overlay = None;
        }
    }

    pub(super) fn interactive(&self) -> Option<&vibe_wt::replay_core::InteractiveRebaseState> {
        self.snapshot.as_ref()?.interactive_rebase.as_ref()
    }
    pub(super) fn can_abort(&self) -> bool {
        self.interactive().map_or_else(
            || self.conflict_active(),
            super::super::log::rebase_modal::halted,
        )
    }
    pub(super) fn conflict_active(&self) -> bool {
        self.snapshot.as_ref().is_some_and(|s| {
            s.interactive_rebase.is_some() || s.repo.conflicts.in_progress.is_some()
        })
    }

    pub(crate) fn focus(&self) -> CommitFocus {
        self.focus
    }
    pub(crate) fn grouping(&self) -> CommitGrouping {
        self.grouping
    }

    pub(crate) fn captures(&self) -> bool {
        self.focus == CommitFocus::Message || self.overlay.is_some()
    }
    pub(crate) fn handle(&mut self, event: &Event, selector: bool, lang: UiLang) -> CommitAction {
        use ratatui_crossterm::crossterm::event::{MouseButton, MouseEventKind};
        if let Event::Mouse(mouse) = event {
            if self.preview_focused() && !self.remote_active && !self.inspecting_push {
                self.preview.as_mut().unwrap().mouse(*mouse);
            } else if mouse.kind == MouseEventKind::Down(MouseButton::Left)
                && self.overlay.is_some()
                && !self.remote_active
                && !self.inspecting_push
            {
                self.modal_click((mouse.column, mouse.row).into(), selector, lang);
            }
            return CommitAction::Handled;
        }
        self.modal_layout.get_mut().take();
        if let Event::Paste(text) = event {
            match &mut self.overlay {
                Some(Overlay::New(s) | Overlay::Rename(_, s) | Overlay::ShelveTitle(s)) => {
                    s.extend(text.chars().filter(|c| !c.is_control()))
                }
                Some(Overlay::Filter) => {
                    self.filter.extend(text.chars().filter(|c| !c.is_control()))
                }
                None if self.focus == CommitFocus::Message => self.message.insert(text),
                _ => {}
            }
            return CommitAction::Handled;
        }
        let Event::Key(key) = event else {
            return CommitAction::Handled;
        };
        if key.kind != KeyEventKind::Press {
            return CommitAction::Handled;
        }
        if self.remote_active && key.code == K::Esc {
            self.remote_cancel.store(true, Ordering::Release);
            self.notice = Some("Cancelling remote operation…".into());
            return CommitAction::Handled;
        }
        if self.remote_active || self.inspecting_push {
            return CommitAction::Handled;
        }
        if matches!(self.overlay, Some(Overlay::PushPreview(_))) {
            self.overlay_key(*key, selector, lang);
            return CommitAction::Handled;
        }
        let translated = if self.preview_focused() {
            self.keys.event(*key, |a| {
                matches!(a.group(), "vibe.diff" | "vibe.commit.diff" | "vibe.commit")
                    && !matches!(
                        a.name(),
                        "stage" | "mark" | "stage.all" | "unstage.all" | "all" | "clear"
                    )
            })
        } else {
            self.translate(*key)
        };
        let Some(ref key) = translated else {
            return CommitAction::Handled;
        };
        if key.code == K::Char('i') && key.modifiers == M::ALT && self.overlay.is_none() {
            self.dispatch_index(Command::ModeCounts, selector, lang);
            return CommitAction::Handled;
        }
        if key.code == K::Char('m') && key.modifiers == M::ALT {
            self.toggle_amend(selector, lang);
            return CommitAction::Handled;
        }
        self.narrow_notice = None;
        if self.overlay.is_none()
            && self.focus == CommitFocus::Diff
            && let Some(action) = self.diff_key(*key, selector, lang)
        {
            return action;
        }
        if self.overlay.is_some() {
            self.overlay_key(*key, selector, lang);
            return CommitAction::Handled;
        }
        match (key.code, key.modifiers) {
            (K::Char('s'), M::ALT) if self.focus != CommitFocus::Message => {
                self.request_shelve(selector, lang)
            }
            (K::Char('h'), M::ALT) => self.overlay = Some(Overlay::History(0)),
            (K::F(8), M::NONE) if self.focus != CommitFocus::Message => {
                self.request_rollback(selector, lang);
            }
            (K::Char('K' | 'k'), mods)
                if self.focus != CommitFocus::Message && mods == (M::CONTROL | M::SHIFT) =>
            {
                if self.refuse_mutation(selector, lang) {
                    return CommitAction::Handled;
                }
                if self.disabled_reason(lang).is_none() {
                    self.submit_and_push(selector, lang);
                } else {
                    self.request_push_preview(selector, lang);
                }
            }
            (K::Char('k'), M::CONTROL) => self.focus_message(),
            (K::Char('s') | K::Enter, M::CONTROL) => self.submit(selector, lang),
            (K::Char('z'), M::CONTROL) if self.focus != CommitFocus::Message => {
                if !self.refuse_mutation(selector, lang) {
                    self.undo_req_id = self.undo_req_id.wrapping_add(1);
                    self.enqueue(Command::PreviewUndo {
                        req_id: self.undo_req_id,
                    });
                }
            }
            (K::Tab, M::NONE) | (K::BackTab, M::NONE | M::SHIFT) => {
                let order = [
                    CommitFocus::Tree,
                    CommitFocus::Diff,
                    CommitFocus::Message,
                    CommitFocus::Buttons,
                ];
                let i = order.iter().position(|f| *f == self.focus).unwrap_or(0);
                self.zoom = false;
                self.focus = order[(i + if key.code == K::BackTab { 3 } else { 1 }) % 4];
            }
            (K::Esc, M::NONE) => self.focus = CommitFocus::Tree,
            (K::Char('r'), M::CONTROL) => {
                if let Some(root) = self.root.clone() {
                    self.activate(root);
                }
            }
            (K::F(2) | K::F(9), M::NONE) => {
                self.overlay = Some(Overlay::Menu(self.menu_indices()[0]))
            }
            _ if self.focus == CommitFocus::Message => self.message.key(*key),
            (K::Down, M::ALT) | (K::Char('J'), M::SHIFT) => self.jump_file(true),
            (K::Up, M::ALT) | (K::Char('K'), M::SHIFT) => self.jump_file(false),
            (K::Char('g'), M::NONE)
                if matches!(self.focus, CommitFocus::Tree | CommitFocus::Diff) =>
            {
                self.grouping = match self.grouping {
                    CommitGrouping::Directory => CommitGrouping::Flat,
                    CommitGrouping::Flat => CommitGrouping::Module,
                    CommitGrouping::Module => CommitGrouping::Directory,
                };
                self.cursor = 0;
                self.request_diff(false);
            }
            (K::Char('r'), M::NONE) if self.focus == CommitFocus::Diff => self.request_diff(true),
            (K::Left | K::Right, M::NONE) if self.focus == CommitFocus::Buttons => {
                self.commit_button ^= 1
            }
            (K::Enter, M::NONE) if self.focus == CommitFocus::Buttons => {
                if self.commit_button == 0 {
                    self.submit(selector, lang)
                } else {
                    self.submit_and_push(selector, lang)
                }
            }
            _ if self.focus == CommitFocus::Tree => return self.tree_key(*key, selector, lang),
            _ => {}
        }
        CommitAction::Handled
    }
    pub(super) fn jump_file(&mut self, next: bool) {
        if !matches!(self.focus, CommitFocus::Tree | CommitFocus::Diff) {
            return;
        }
        if self.staging() {
            let rows = self.rows();
            let files: Vec<_> = rows
                .iter()
                .enumerate()
                .filter(|(_, r)| r.path.is_some() && r.pair != DiffPair::HeadDisk)
                .map(|(i, _)| i)
                .collect();
            if let Some(i) = if next {
                files.iter().find(|i| **i > self.cursor).or(files.first())
            } else {
                files
                    .iter()
                    .rev()
                    .find(|i| **i < self.cursor)
                    .or(files.last())
            } {
                self.cursor = *i;
                self.request_diff(false);
            }
            return;
        }
        let paths = self.all_paths();
        let current = self.current_path();
        let at = current
            .as_ref()
            .and_then(|p| paths.iter().position(|v| v == p));
        let index = if next {
            at.map_or(0, |i| (i + 1) % paths.len().max(1))
        } else {
            at.filter(|i| *i > 0)
                .unwrap_or(paths.len())
                .saturating_sub(1)
        };
        if let Some(path) = paths.get(index) {
            self.collapsed.clear();
            self.filter.clear();
            if let Some(i) = self
                .rows()
                .iter()
                .position(|r| r.path.as_ref() == Some(path))
            {
                self.cursor = i;
                self.request_diff(false);
            }
        }
    }
    pub(super) fn menu_indices(&self) -> Vec<usize> {
        if self.staging() {
            return [7, 18, 19, 20, 21, 5, 6]
                .into_iter()
                .filter(|i| (*i != 5 || self.conflict_active()) && (*i != 6 || self.can_abort()))
                .collect();
        }
        if let Some(indices) = self.shelf_menu_indices() {
            return indices;
        }
        let untracked = self.current_path().is_some_and(|p| {
            self.snapshot.as_ref().is_some_and(|s| {
                s.repo
                    .changes
                    .entries
                    .iter()
                    .any(|e| e.rel_path == p && e.kind == ChangeKind::Untracked)
            })
        });
        (0..10)
            .filter(|i| {
                (*i != 5 || self.conflict_active())
                    && (*i != 6 || self.can_abort())
                    && (*i < 8 || untracked)
            })
            .chain([10, 18, 19, 20, 21])
            .collect()
    }
    pub(super) fn disabled_reason(&self, lang: UiLang) -> Option<&'static str> {
        if self.conflict_active()
            || self
                .snapshot
                .as_ref()
                .is_some_and(|s| !s.repo.conflicts.entries.is_empty())
        {
            return Some(lang.tr(
                "Resolve conflicts before committing",
                "Сначала разрешите конфликты",
            ));
        }
        if self.amend && self.amend_preview.is_none() {
            return Some(lang.tr("Loading last commit…", "Загрузка последнего коммита…"));
        }
        if !self.amend
            && self.staging()
            && !self
                .snapshot
                .as_ref()
                .unwrap()
                .repo
                .changes
                .entries
                .iter()
                .any(|e| e.staged && !e.is_dir)
        {
            return Some(lang.tr(
                "Index is empty — press Space to stage",
                "Индекс пуст — добавьте правки клавишей Space",
            ));
        }
        if !self.amend
            && !self.staging()
            && self.snapshot.as_ref().is_some_and(|s| {
                s.lists
                    .lists
                    .iter()
                    .any(|list| list.id == s.lists.active_id && list.paths.is_empty())
                    && !s.repo.changes.entries.is_empty()
            })
            && self
                .selection
                .resolve_selected_paths(&self.all_paths())
                .is_empty()
        {
            return Some(lang.tr("Active changelist is empty", "Активный список пуст"));
        }
        if !self.amend
            && !self.staging()
            && self
                .selection
                .resolve_selected_paths(&self.all_paths())
                .is_empty()
        {
            Some(lang.tr("Select files to commit", "Выберите файлы для коммита"))
        } else if self.message.text().trim().is_empty() {
            Some(lang.tr("Enter a commit message", "Введите сообщение коммита"))
        } else {
            None
        }
    }
    fn tree_key(&mut self, key: KeyEvent, selector: bool, lang: UiLang) -> CommitAction {
        if key.modifiers != M::NONE {
            return CommitAction::Handled;
        }
        if self.special_tree_key(key.code, selector, lang) {
            return CommitAction::Handled;
        }
        let rows = self.rows();
        let row = rows.get(self.cursor);
        match key.code {
            K::Enter if row.is_some_and(|r| r.category == 0 && r.path.is_some()) => {
                self.focus = CommitFocus::Diff
            }
            K::Insert if self.staging() => return CommitAction::Handled,
            K::Char(' ') if self.staging() => {
                if let Some(r) = row {
                    self.stage_row(r, selector, lang);
                }
                return CommitAction::Handled;
            }
            K::Char('a' | 'n') if self.staging() => {
                self.stage_all(key.code == K::Char('n'), selector, lang);
                return CommitAction::Handled;
            }
            K::Char('n') => self.selection.clear_all(),
            K::F(6 | 7) | K::Delete if self.staging() => return CommitAction::Handled,
            K::Delete if row.is_some_and(|r| r.category == 6) => {
                self.shelf_menu(13, selector, lang);
                return CommitAction::Handled;
            }
            K::Delete if row.is_some_and(|r| r.category == 10) => {
                self.shelf_menu(16, selector, lang);
                return CommitAction::Handled;
            }
            K::Enter if row.is_some_and(|r| r.category == 10) => {
                self.shelf_menu(14, selector, lang);
                return CommitAction::Handled;
            }
            K::Up => self.cursor = self.cursor.saturating_sub(1),
            K::Down => self.cursor = (self.cursor + 1).min(rows.len().saturating_sub(1)),
            K::PageUp => self.cursor = self.cursor.saturating_sub(10),
            K::PageDown => self.cursor = (self.cursor + 10).min(rows.len().saturating_sub(1)),
            K::Home => self.cursor = 0,
            K::End => self.cursor = rows.len().saturating_sub(1),
            K::Char(' ') | K::Insert => {
                if let Some(row) = row.filter(|r| matches!(r.category, 0 | 2..=4)) {
                    let checked = row.paths.iter().all(|p| self.selection.is_selected(p));
                    for path in &row.paths {
                        if self.selection.is_selected(path) == checked {
                            self.selection.toggle_path(path, false, &row.paths);
                        }
                    }
                }
            }
            K::Left | K::Right | K::Enter => {
                if let Some(row) = row.filter(|r| r.path.is_none()) {
                    if key.code == K::Left
                        || key.code == K::Enter && !self.collapsed.contains(&row.key)
                    {
                        self.collapsed.insert(row.key.clone());
                    } else {
                        self.collapsed.remove(&row.key);
                    }
                }
            }
            K::Char('a') => {
                if let Some(s) = &self.snapshot {
                    if let Some(list) = s.lists.lists.iter().find(|l| l.id == s.lists.active_id) {
                        for p in &list.paths {
                            if self.selection.is_selected(p) != (key.code == K::Char('a')) {
                                self.selection.toggle_path(p, false, &list.paths);
                            }
                        }
                    }
                }
            }
            K::Char('/') => self.overlay = Some(Overlay::Filter),
            K::F(7) if !self.refuse_mutation(selector, lang) => {
                self.overlay = Some(Overlay::New(String::new()))
            }
            K::F(6) if !self.refuse_mutation(selector, lang) => self.open_move(),
            K::F(4) => {
                if let (Some(root), Some(path)) = (&self.root, self.current_path()) {
                    return CommitAction::OpenInFiles(root.join(path));
                }
            }
            K::Char('i') => {
                if let Some(path) = self.current_path() {
                    if let Some(e) = self
                        .snapshot
                        .as_ref()
                        .and_then(|s| s.repo.changes.entries.iter().find(|e| e.rel_path == path))
                    {
                        self.overlay = Some(Overlay::Properties(format!(
                            "{}\n{}: {}\n{}: {}\n{}: {:o}\nMM: {}",
                            path,
                            lang.tr("Status", "Статус"),
                            status(e.kind, lang),
                            lang.tr("Size", "Размер"),
                            e.size_bytes.unwrap_or(0),
                            lang.tr("Mode", "Режим"),
                            e.new_mode.unwrap_or(0),
                            e.staged_outside_vwt
                        )));
                    }
                }
            }
            _ => {}
        }
        if matches!(key.code, K::Char(' ' | 'a' | 'n') | K::Insert) {
            self.refresh_overlay();
        }
        self.request_diff(false);
        CommitAction::Handled
    }
    pub(super) fn open_move(&mut self) {
        if let Some(path) = self.current_path() {
            if self
                .snapshot
                .as_ref()
                .is_some_and(|s| s.lists.lists.iter().any(|l| l.paths.contains(&path)))
            {
                self.overlay = Some(Overlay::Move(0, path));
            }
        }
    }
    pub(super) fn current_list(&self) -> Option<String> {
        self.rows()
            .get(self.cursor)
            .and_then(|r| r.list.clone())
            .or_else(|| self.snapshot.as_ref().map(|s| s.lists.active_id.clone()))
    }
    pub(super) fn activate_menu(
        &mut self,
        index: usize,
        indices: &[usize],
        selector: bool,
        lang: UiLang,
    ) {
        let id = self.current_list().unwrap_or_default();
        match index {
            0 => self.overlay = Some(Overlay::New(String::new())),
            1 => self.overlay = Some(Overlay::Rename(id, String::new())),
            2 => self.mutate(Mutation::Delete(id), selector, lang),
            3 => self.mutate(Mutation::Active(id), selector, lang),
            4 => self.open_move(),
            5 if self.conflict_active() => self.mutate(Mutation::Continue, selector, lang),
            6 if self.can_abort() => self.danger(DangerAction::Abort, selector, lang),
            18 => self.start_remote(Command::RunFetch),
            19 => self.start_remote(|c| Command::RunPull(vibe_wt::git_client::PullMode::Merge, c)),
            20 => self.start_remote(|c| Command::RunPull(vibe_wt::git_client::PullMode::Rebase, c)),
            21 => self.request_push_preview(selector, lang),
            10..=17 => self.shelf_menu(index, selector, lang),
            8 | 9 => {
                if let Some(path) = self.current_path().filter(|_| indices.contains(&index)) {
                    self.mutate(
                        Mutation::AddIgnore {
                            path,
                            local_exclude: index == 9,
                        },
                        selector,
                        lang,
                    );
                }
            }
            _ => {
                if let Some(root) = self.root.clone() {
                    self.activate(root);
                }
            }
        }
    }
}

impl CommitScreenState {
    pub(crate) fn worktree_root(&self) -> Option<&Path> {
        self.root.as_deref()
    }
    pub(crate) fn focus_message(&mut self) {
        self.focus = CommitFocus::Message;
    }
}
