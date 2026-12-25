#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::super::clipboard;
use super::*;
use Pane::*;

pub(super) fn moved(i: usize, k: K, page: usize, len: usize) -> usize {
    let last = len.saturating_sub(1);
    match k {
        K::Home => 0,
        K::End => last,
        K::Up => i.saturating_sub(1),
        K::Down => i.saturating_add(1),
        K::PageUp => i.saturating_sub(page.max(1)),
        K::PageDown => i.saturating_add(page.max(1)),
        _ => i,
    }
    .min(last)
}
impl LogScreenState {
    pub(crate) fn handle_branch_click(&mut self, col: u16, row: u16, l: UiLang) -> bool {
        let g = self.geometry.get();
        if self.captures() || !g.rows.contains((col, row).into()) {
            return false;
        }
        let i = g.start + usize::from(row - g.rows.y);
        if i >= self.rows(l).len() {
            return false;
        }
        self.branch = i;
        self.focus = Branches;
        self.enter_branch(l);
        true
    }
    fn enter_branch(&mut self, l: UiLang) {
        let Some(row) = self.rows(l).into_iter().nth(self.branch) else {
            return;
        };
        if row.collapsible {
            if !self.collapsed.remove(&row.key) {
                self.collapsed.insert(row.key);
            }
            let mut g = self.geometry.get();
            g.rows = Rect::default();
            self.geometry.set(g);
        } else {
            if self.filter.branches.contains(&row.key) {
                self.filter.branches.clear();
            } else {
                self.filter.branches = vec![row.key];
            }
            self.reload();
        }
    }
    pub(super) fn show_table(&mut self) {
        let g = self.geometry.get();
        if g.width < 84 {
            self.branches_open = Some(false);
        }
    }
    fn cycle(&mut self, back: bool) {
        let g = self.geometry.get();
        let open = self.open(g.width);
        let panes: &[Pane] = match LogLayoutMode::for_size(g.width, g.height, open) {
            LogLayoutMode::OnePane => {
                self.show_table();
                &[Table, Details]
            }
            LogLayoutMode::Stacked if open => &[Branches, Details],
            LogLayoutMode::TwoPaneBranchesTop if g.height < 22 => &[Branches, Table],
            _ if open => &[Branches, Table, Details],
            _ => &[Table, Details],
        };
        let index = panes
            .iter()
            .position(|p| *p == self.focus)
            .unwrap_or(panes.len() - 1);
        self.focus = panes[(index + if back { panes.len() - 1 } else { 1 }) % panes.len()];
    }
    fn navigate(&mut self, k: K, l: UiLang) {
        let g = self.geometry.get();
        match self.focus {
            Table => self.select(moved(self.cursor, k, g.table_height, self.commits.len())),
            Branches => {
                self.branch = moved(self.branch, k, g.rows.height as usize, self.rows(l).len())
            }
            Details => {
                let len = self.details().map_or(0, |d| d.files.len());
                // Scroll long messages before moving through the changed-file rows.
                let before_files = g
                    .details_rows
                    .saturating_sub(len)
                    .saturating_add(1)
                    .saturating_sub(g.details_height);
                let position = if self.file == 0 {
                    self.scroll.min(before_files)
                } else {
                    before_files + self.file
                };
                let next = moved(position, k, g.details_height, before_files + len.max(1));
                self.file = next.saturating_sub(before_files);
                self.scroll = next.min(g.details_rows.saturating_sub(g.details_height));
            }
        }
    }
    fn open_file(&self) -> LogAction {
        if let Some(root) = &self.root
            && let Some(f) = self.details().and_then(|d| d.files.get(self.file))
        {
            return LogAction::OpenInFiles(root.join(&f.path));
        }
        LogAction::Handled
    }
    fn tag(&self, l: UiLang) -> Option<(String, String)> {
        if self.focus == Branches
            && let Some(BranchTreeRow {
                kind: BranchTreeRowKind::Item(item),
                ..
            }) = self.rows(l).get(self.branch)
            && item.group == BranchTreeGroup::Tags
        {
            return Some((item.label.clone(), item.where_label.clone()));
        }
        None
    }
    pub(super) fn history(&mut self, action: modals::History, selector: bool) {
        use history_ops::Rewrite;
        use modals::History::*;
        if !matches!(action, Compare | Working) && self.refuse(selector) {
            return;
        }
        if self.remote_busy {
            return self.say(
                "Remote operation in progress",
                "Сетевая операция выполняется",
            );
        }
        use vibe_wt::git_client::PullMode;
        match action {
            Fetch => return self.enqueue(Request::Fetch),
            PullMerge => return self.enqueue(Request::Pull(PullMode::Merge)),
            PullRebase => return self.enqueue(Request::Pull(PullMode::Rebase)),
            Push => return self.enqueue(Request::InspectPush),
            Continue => return self.enqueue(Request::ContinueRebase),
            Recover => return self.enqueue(Request::RecoverRebase),
            Abort => return self.enqueue(Request::InspectRewriteSafety(Rewrite::Abort)),
            _ => {}
        }
        let Some(id) = self.oid().map(str::to_owned) else {
            return self.say("No commit selected", "Не выбран коммит");
        };
        let mut ids = if self.marks.is_empty() {
            vec![id.clone()]
        } else {
            self.commits
                .iter()
                .rev()
                .filter(|c| self.marks.contains(&c.oid))
                .map(|c| c.oid.clone())
                .collect()
        };
        let req = match action {
            Cherry => Request::CherryPick(ids),
            Revert => {
                ids.reverse();
                Request::Revert(ids)
            }
            Working => return self.start_diff(ComparisonKind::DiffCommitVsWt(id)),
            Compare if ids.len() == 2 => {
                return self
                    .start_diff(ComparisonKind::DiffTwoCommits(ids.remove(0), ids.remove(0)));
            }
            Reset => Request::InspectRewriteSafety(Rewrite::Reset(id)),
            Drop => Request::InspectRewriteSafety(Rewrite::DropSelected(ids)),
            Reword => Request::InspectRewriteSafety(Rewrite::Reword(id)),
            Squash if ids.len() >= 2 => Request::InspectRewriteSafety(Rewrite::Squash(ids)),
            Interactive => Request::InspectRewriteSafety(Rewrite::Interactive(id)),
            _ => return self.say("Check two commits first", "Сначала отметьте два коммита"),
        };
        self.enqueue(req);
    }
    pub(super) fn refuse(&mut self, selector: bool) -> bool {
        if selector {
            self.say(
                "Selection mode: inspection only",
                "Режим выбора: только просмотр",
            );
        }
        selector
    }
    pub(super) fn action(&mut self, code: K, m: M, selector: bool, l: UiLang) -> LogAction {
        match (code, m) {
            (K::Char('='), M::NONE) if !selector => {
                if let (Some(root), Some(row)) = (self.root.clone(), self.commits.get(self.cursor))
                {
                    self.comparison
                        .revision(root, row.oid.clone(), row.short_oid.clone(), None);
                }
            }
            (K::Char('K' | 'k'), mods) if mods == (M::CONTROL | M::SHIFT) => {
                self.history(modals::History::Push, selector)
            }
            (K::Esc, M::NONE) if self.remote_busy => {
                self.remote_cancel.store(true, Ordering::Release);
                self.say("Cancelling remote operation…", "Отмена сетевой операции…");
            }
            (K::Char('t') | K::F(8), M::NONE) | (K::Char('z'), M::CONTROL)
                if self.refuse(selector) => {}
            (K::Tab, M::NONE) => self.cycle(false),
            (K::BackTab | K::Tab, M::SHIFT) | (K::BackTab, M::NONE) => self.cycle(true),
            (K::Home | K::End | K::Up | K::Down | K::PageUp | K::PageDown, M::NONE) => {
                self.navigate(code, l)
            }
            (K::Enter, M::NONE) => match self.focus {
                Branches => self.enter_branch(l),
                Table => {
                    if self.geometry.get().height < 22 {
                        self.branches_open = Some(false);
                    }
                    self.focus = Details;
                    self.select(self.cursor);
                }
                Details => self.commit_diff(),
            },
            (K::F(4), M::NONE) => return self.open_file(),
            (K::Char('b'), M::NONE) => {
                let open = !self.open(self.geometry.get().width);
                self.branches_open = Some(open);
                self.focus = if open { Branches } else { Table };
            }
            (K::Char('f'), M::NONE) => {
                self.filter.only_my_family = !self.filter.only_my_family;
                self.reload();
            }
            (K::Char('v'), M::NONE) if self.last_remote_error_output.is_some() => {
                self.overlay = self
                    .last_remote_error_output
                    .clone()
                    .map(|text| Overlay::GitOutput(text, 0))
            }
            (K::Char('/'), M::NONE) => self.overlay = Some(Overlay::filter(&self.filter)),
            (K::Char('g'), M::CONTROL) => self.overlay = Some(Overlay::Jump(String::new())),
            (K::Char(' ') | K::Insert, M::NONE) => {
                if let Some(oid) = self.oid().map(str::to_owned) {
                    if self.marks.contains(&oid) {
                        self.marks.retain(|v| *v != oid);
                    } else {
                        self.marks.push(oid);
                    }
                }
            }
            (K::Char('y'), M::NONE) => {
                if let Some(oid) = self.oid() {
                    if clipboard::copy(oid, clipboard::ClipboardMode::current()).is_ok() {
                        let s = short(oid);
                        self.notice = Some((format!("Copied {s}"), format!("Скопировано: {s}")));
                    } else {
                        self.say("Copy failed", "Не удалось скопировать");
                    }
                }
            }
            (K::Char('t'), M::NONE) => {
                if let Some(oid) = self.oid() {
                    self.overlay = Some(Overlay::CreateTag(
                        oid.into(),
                        self.commits[self.cursor].subject.clone(),
                        Default::default(),
                        0,
                    ));
                } else {
                    self.say("No commit selected", "Не выбран коммит");
                }
            }
            (K::Char('c'), M::NONE) => self.history(modals::History::Cherry, selector),
            (K::Char('x'), M::NONE) => self.history(modals::History::Reset, selector),
            (K::F(8), M::NONE) if self.focus == Table => {
                self.history(modals::History::Drop, selector)
            }
            (K::F(8), M::NONE) => {
                if let Some((name, oid)) = self.tag(l) {
                    self.overlay = Some(Overlay::DeleteTag(name, oid, false));
                } else {
                    self.say("No tag selected", "Не выбран тег");
                }
            }
            (K::F(3), M::NONE) if self.focus != Details && self.marks.len() == 2 => {
                self.history(modals::History::Compare, selector)
            }
            (K::F(3), M::NONE) => {
                self.commit_diff();
            }
            (K::Char('z'), M::CONTROL) => self.enqueue(Request::PreviewUndo),
            (K::Char('r'), M::CONTROL) => self.reload(),
            (K::F(2) | K::F(9), M::NONE) => {
                self.overlay = Some(Overlay::Menu(modals_menu::initial(self, l)))
            }
            (K::Char('n') | K::F(7), M::NONE) => self.say(
                &format!(
                    "Open [{}] Branches (F7) to create a branch",
                    super::super::Screen::Branches.digit()
                ),
                &format!(
                    "Для создания ветки откройте [{}] Ветки (F7)",
                    super::super::Screen::Branches.digit()
                ),
            ),
            _ => {}
        }
        LogAction::Handled
    }
    pub(crate) fn handle(&mut self, event: &Event, selector: bool, l: UiLang) -> LogAction {
        if self.diff.is_some() {
            return self.diff_event(event, selector, l);
        }
        if self.comparison.active() {
            match event {
                Event::Mouse(m) => self.comparison.mouse(*m),
                Event::Key(k) if k.kind == KeyEventKind::Press => {
                    return self
                        .comparison
                        .key(*k)
                        .map_or(LogAction::Handled, |(p, n)| LogAction::Edit(p, n));
                }
                _ => {}
            }
            return LogAction::Handled;
        }
        if let Event::Key(key) = event
            && key.kind == KeyEventKind::Press
        {
            let Some(key) = self.translate(*key) else {
                return LogAction::Handled;
            };
            self.notice = None;
            if let Some(overlay) = self.overlay.take() {
                self.modal_key(overlay, key, selector, l);
            } else {
                return self.action(key.code, key.modifiers, selector, l);
            }
        }
        LogAction::Handled
    }
}
