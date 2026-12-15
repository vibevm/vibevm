specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use ratatui_crossterm::crossterm::event::{
    Event, KeyCode as K, KeyEvent, KeyEventKind, KeyModifiers as M,
};
pub(crate) enum CommitAction {
    Handled,
    OpenInFiles(PathBuf),
}
pub(super) struct CommitMessageBuf {
    pub lines: Vec<String>,
    pub row: usize,
    pub col: usize,
    undo_stack: Vec<(Vec<String>, usize, usize)>,
}
impl Default for CommitMessageBuf {
    fn default() -> Self {
        Self {
            lines: vec![String::new()],
            row: 0,
            col: 0,
            undo_stack: vec![],
        }
    }
}
impl CommitMessageBuf {
    pub fn text(&self) -> String {
        self.lines.join("\n")
    }
    pub fn subject_len(&self) -> usize {
        ratatui_core::text::Line::raw(&self.lines[0]).width()
    }
    fn save(&mut self) {
        if self.undo_stack.len() == 100 {
            self.undo_stack.remove(0);
        }
        self.undo_stack
            .push((self.lines.clone(), self.row, self.col));
    }
    pub fn undo(&mut self) {
        if let Some((lines, row, col)) = self.undo_stack.pop() {
            self.lines = lines;
            self.row = row;
            self.col = col;
        }
    }
    fn byte(&self) -> usize {
        self.lines[self.row]
            .char_indices()
            .nth(self.col)
            .map_or(self.lines[self.row].len(), |(i, _)| i)
    }
    pub(super) fn insert(&mut self, text: &str) {
        self.save();
        for ch in text.chars().filter(|c| *c == '\n' || !c.is_control()) {
            let byte = self.byte();
            if ch == '\n' {
                let tail = self.lines[self.row].split_off(byte);
                self.row += 1;
                self.col = 0;
                self.lines.insert(self.row, tail);
            } else {
                self.lines[self.row].insert(byte, ch);
                self.col += 1;
            }
        }
    }
    fn key(&mut self, key: KeyEvent) {
        if key.modifiers == M::CONTROL && key.code == K::Char('z') {
            self.undo();
            return;
        }
        match (key.code, key.modifiers) {
            (K::Char(c), M::NONE | M::SHIFT) => self.insert(&c.to_string()),
            (K::Enter, M::NONE) => self.insert("\n"),
            (K::Backspace, M::NONE) => {
                self.save();
                if self.col > 0 {
                    self.col -= 1;
                    let b = self.byte();
                    self.lines[self.row].remove(b);
                } else if self.row > 0 {
                    let tail = self.lines.remove(self.row);
                    self.row -= 1;
                    self.col = self.lines[self.row].chars().count();
                    self.lines[self.row].push_str(&tail);
                }
            }
            (K::Delete, M::NONE) => {
                self.save();
                let b = self.byte();
                if b < self.lines[self.row].len() {
                    self.lines[self.row].remove(b);
                } else if self.row + 1 < self.lines.len() {
                    let tail = self.lines.remove(self.row + 1);
                    self.lines[self.row].push_str(&tail);
                }
            }
            (K::Left, M::NONE) if self.col > 0 => self.col -= 1,
            (K::Left, M::NONE) if self.row > 0 => {
                self.row -= 1;
                self.col = self.lines[self.row].chars().count();
            }
            (K::Right, M::NONE) if self.col < self.lines[self.row].chars().count() => self.col += 1,
            (K::Right, M::NONE) if self.row + 1 < self.lines.len() => {
                self.row += 1;
                self.col = 0;
            }
            (K::Up, M::NONE) => self.row = self.row.saturating_sub(1),
            (K::Down, M::NONE) => self.row = (self.row + 1).min(self.lines.len() - 1),
            (K::Home, M::NONE) => self.col = 0,
            (K::End, M::NONE) => self.col = self.lines[self.row].chars().count(),
            _ => {}
        }
        self.col = self.col.min(self.lines[self.row].chars().count());
    }
}
impl CommitScreenState {
    pub(super) fn conflict_active(&self) -> bool {
        self.snapshot
            .as_ref()
            .is_some_and(|s| s.repo.conflicts.in_progress.is_some())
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
        if let Event::Paste(text) = event {
            match &mut self.overlay {
                Some(Overlay::New(s) | Overlay::Rename(_, s)) => {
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
        if key.code == K::Char('m') && key.modifiers == M::ALT {
            self.toggle_amend(selector, lang);
            return CommitAction::Handled;
        }
        if self.overlay.is_none()
            && self.focus == CommitFocus::Diff
            && key.modifiers == M::NONE
            && self.diff_key(key.code)
        {
            return CommitAction::Handled;
        }
        if self.overlay.is_some() {
            self.overlay_key(*key, selector, lang);
            return CommitAction::Handled;
        }
        match (key.code, key.modifiers) {
            (K::Char('h'), M::ALT) => self.overlay = Some(Overlay::History(0)),
            (K::F(8), M::NONE) if self.focus != CommitFocus::Message => {
                self.request_rollback(selector, lang);
            }
            (K::Down, M::ALT) | (K::Char('J'), M::SHIFT) => self.jump_file(true),
            (K::Up, M::ALT) | (K::Char('K'), M::SHIFT) => self.jump_file(false),
            (K::F(7), M::SHIFT) if self.focus == CommitFocus::Diff => self.jump_hunk(false),
            (K::F(7), M::NONE) if self.focus == CommitFocus::Diff => self.jump_hunk(true),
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
            (K::Tab, M::NONE) | (K::BackTab, M::SHIFT) => {
                let order = [
                    CommitFocus::Tree,
                    CommitFocus::Diff,
                    CommitFocus::Message,
                    CommitFocus::Buttons,
                ];
                let i = order.iter().position(|f| *f == self.focus).unwrap_or(0);
                self.focus = order[(i + if key.modifiers == M::SHIFT { 3 } else { 1 }) % 4];
            }
            (K::Esc, M::NONE) => self.focus = CommitFocus::Tree,
            (K::Char('r'), M::CONTROL) => {
                if let Some(root) = self.root.clone() {
                    self.activate(root);
                }
            }
            (K::F(2) | K::F(9), M::NONE) => self.overlay = Some(Overlay::Menu(0)),
            _ if self.focus == CommitFocus::Message => self.message.key(*key),
            (K::Char('v'), M::NONE)
                if matches!(self.focus, CommitFocus::Tree | CommitFocus::Diff) =>
            {
                self.diff_mode = match self.diff_mode {
                    CommitDiffMode::Unified => CommitDiffMode::SideBySide,
                    CommitDiffMode::SideBySide => CommitDiffMode::Unified,
                };
                self.diff_scroll = 0;
            }
            (K::Char(']' | '['), M::NONE)
                if matches!(self.focus, CommitFocus::Tree | CommitFocus::Diff) =>
            {
                self.jump_hunk(key.code == K::Char(']'))
            }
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
            (K::Up | K::PageUp, M::NONE) if self.focus == CommitFocus::Diff => {
                self.diff_scroll =
                    self.diff_scroll
                        .saturating_sub(if key.code == K::Up { 1 } else { 10 })
            }
            (K::Down | K::PageDown, M::NONE) if self.focus == CommitFocus::Diff => {
                self.diff_scroll =
                    self.diff_scroll
                        .saturating_add(if key.code == K::Down { 1 } else { 10 })
            }
            (K::Enter, M::NONE) if self.focus == CommitFocus::Buttons => {
                self.submit(selector, lang)
            }
            _ if self.focus == CommitFocus::Tree => return self.tree_key(*key, selector, lang),
            _ => {}
        }
        CommitAction::Handled
    }
    fn jump_hunk(&mut self, next: bool) {
        let (_, jumps) = self.diff_rows(
            self.diff_width.get(),
            &crate::commands::tree::tui::theme::Theme::default(),
            UiLang::En,
        );
        let found = if next {
            jumps.iter().find(|r| **r > self.diff_scroll)
        } else {
            jumps.iter().rev().find(|r| **r < self.diff_scroll)
        };
        if let Some(row) = found {
            self.diff_scroll = *row;
        }
    }
    fn jump_file(&mut self, next: bool) {
        if !matches!(self.focus, CommitFocus::Tree | CommitFocus::Diff) {
            return;
        }
        let paths = self.all_paths();
        let current = self.current_path();
        let at = current
            .as_ref()
            .and_then(|p| paths.iter().position(|v| v == p));
        let index = if next {
            at.map_or(0, |i| (i + 1).min(paths.len().saturating_sub(1)))
        } else {
            at.unwrap_or(paths.len()).saturating_sub(1)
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
            .filter(|i| (!matches!(i, 5 | 6) || self.conflict_active()) && (*i < 8 || untracked))
            .collect()
    }
    pub(super) fn disabled_reason(&self, lang: UiLang) -> Option<&'static str> {
        if self.amend && self.amend_preview.is_none() {
            return Some(lang.tr("Loading last commit…", "Загрузка последнего коммита…"));
        }
        if !self.amend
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
        let rows = self.rows();
        let row = rows.get(self.cursor);
        match key.code {
            K::Up => self.cursor = self.cursor.saturating_sub(1),
            K::Down => self.cursor = (self.cursor + 1).min(rows.len().saturating_sub(1)),
            K::PageUp => self.cursor = self.cursor.saturating_sub(10),
            K::PageDown => self.cursor = (self.cursor + 10).min(rows.len().saturating_sub(1)),
            K::Home => self.cursor = 0,
            K::End => self.cursor = rows.len().saturating_sub(1),
            K::Char(' ') | K::Insert => {
                if let Some(row) = row.filter(|r| r.category < 5) {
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
            K::Char('a' | 'n') => {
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
        self.request_diff(false);
        CommitAction::Handled
    }
    fn open_move(&mut self) {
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
    fn current_list(&self) -> Option<String> {
        self.rows()
            .get(self.cursor)
            .and_then(|r| r.list.clone())
            .or_else(|| self.snapshot.as_ref().map(|s| s.lists.active_id.clone()))
    }
    fn overlay_key(&mut self, key: KeyEvent, selector: bool, lang: UiLang) {
        if key.modifiers != M::NONE
            && !(key.modifiers == M::SHIFT && matches!(key.code, K::Char(_)))
        {
            return;
        }
        let Some(mut overlay) = self.overlay.take() else {
            return;
        };
        if key.code == K::Esc && key.modifiers == M::NONE {
            if matches!(overlay, Overlay::Filter) {
                self.filter.clear();
            }
            return;
        }
        if matches!(overlay, Overlay::DangerConfirm(_)) {
            if key.code == K::Enter {
                if let Overlay::DangerConfirm(confirmation) = overlay {
                    self.confirm(confirmation, selector, lang);
                }
            } else {
                self.overlay = Some(overlay);
            }
            return;
        }
        match &mut overlay {
            Overlay::DangerConfirm(_) => unreachable!(),
            Overlay::HookOutput { scroll, output, .. } => match key.code {
                K::Enter => return,
                K::Up => *scroll = scroll.saturating_sub(1),
                K::Down => {
                    *scroll = scroll.saturating_add(1).min(
                        output
                            .lines()
                            .count()
                            .saturating_sub(1)
                            .min(u16::MAX as usize) as u16,
                    )
                }
                _ => {}
            },
            Overlay::History(index) => {
                let messages = self.history();
                match key.code {
                    K::Up => *index = index.saturating_sub(1),
                    K::Down => *index = (*index + 1).min(messages.len().saturating_sub(1)),
                    K::Enter => {
                        if let Some(message) = messages.get(*index) {
                            self.message.insert(message);
                            self.focus = CommitFocus::Message;
                        }
                        return;
                    }
                    _ => {}
                }
            }
            Overlay::Filter => match key.code {
                K::Char(c) => self.filter.push(c),
                K::Backspace => {
                    self.filter.pop();
                }
                K::Enter => return,
                _ => {}
            },
            Overlay::New(text) | Overlay::Rename(_, text) if key.code != K::Enter => match key.code
            {
                K::Char(c) => text.push(c),
                K::Backspace => {
                    text.pop();
                }
                _ => {}
            },
            Overlay::New(text) => {
                self.mutate(Mutation::Create(text.clone()), selector, lang);
                return;
            }
            Overlay::Rename(id, text) => {
                self.mutate(Mutation::Rename(id.clone(), text.clone()), selector, lang);
                return;
            }
            Overlay::Move(index, path) => {
                let lists = self.snapshot.as_ref().map(|s| &s.lists.lists);
                let count = lists.map_or(0, Vec::len);
                if key.code == K::Down {
                    *index = (*index + 1).min(count.saturating_sub(1));
                }
                if key.code == K::Up {
                    *index = index.saturating_sub(1);
                }
                if key.code == K::Enter {
                    if let Some(list) = lists.and_then(|l| l.get(*index)) {
                        self.mutate(
                            Mutation::Move(list.id.clone(), path.clone()),
                            selector,
                            lang,
                        );
                    }
                    return;
                }
            }
            Overlay::Menu(index) => {
                let indices = self.menu_indices();
                let at = indices.iter().position(|i| i == index).unwrap_or(0);
                if key.code == K::Down {
                    *index = indices[(at + 1).min(indices.len() - 1)];
                }
                if key.code == K::Up {
                    *index = indices[at.saturating_sub(1)];
                }
                if key.code == K::Enter {
                    if *index != 7 && self.refuse_mutation(selector, lang) {
                        return;
                    }
                    let id = self.current_list().unwrap_or_default();
                    match *index {
                        0 => self.overlay = Some(Overlay::New(String::new())),
                        1 => self.overlay = Some(Overlay::Rename(id, String::new())),
                        2 => self.mutate(Mutation::Delete(id), selector, lang),
                        3 => self.mutate(Mutation::Active(id), selector, lang),
                        4 => self.open_move(),
                        5 => self.mutate(Mutation::Continue, selector, lang),
                        6 => self.mutate(Mutation::Abort, selector, lang),
                        8 | 9 => {
                            if let Some(path) =
                                self.current_path().filter(|_| indices.contains(index))
                            {
                                self.mutate(
                                    Mutation::AddIgnore {
                                        path,
                                        local_exclude: *index == 9,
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
                    return;
                }
            }
            Overlay::Properties(_) => {
                if key.code == K::Enter {
                    return;
                }
            }
        }
        self.cursor = self.cursor.min(self.rows().len().saturating_sub(1));
        self.overlay = Some(overlay);
        self.request_diff(false);
    }
}
