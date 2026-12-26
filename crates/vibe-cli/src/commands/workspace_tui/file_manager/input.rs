#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL");
use super::*;
use crate::commands::tree::tui::ui::{DangerOutcome, hit_map::HitTarget};
use FileManagerAction as A;
use pane::{PaneViewMode::*, SortKey::*};
use ratatui_crossterm::crossterm::event::KeyEvent;
use ratatui_crossterm::crossterm::event::{
    Event, KeyCode as K, KeyEventKind, KeyModifiers as M, MouseButton, MouseEventKind,
};
use viewer::viewer_diff::{CompareMode, preserve_relative_subdir};
impl FileManagerWidget {
    pub fn handle(&mut self, event: &Event, cache: &mut DirMetaCache) -> Option<A> {
        if self.comparison.active() {
            match event {
                Event::Mouse(m) => self.comparison.mouse(*m),
                Event::Key(k) if k.kind == KeyEventKind::Press => {
                    return self
                        .comparison
                        .key(*k)
                        .map(|(p, line)| A::EditFile(p, line));
                }
                _ => {}
            }
            return None;
        }
        let translated;
        let event = if let Event::Key(k) = event
            && matches!(self.modal, Modal::Diff(_))
        {
            translated = Event::Key(self.comparison.pair_key(*k)?);
            &translated
        } else if let Event::Key(k) = event
            && matches!(&self.modal, Modal::Viewer(v) if !v.prompting())
        {
            translated = Event::Key(self.viewer_keys.event(*k, |_| true)?);
            &translated
        } else if let Event::Key(k) = event
            && (!self.captures() || self.cmdline_active)
        {
            translated = Event::Key(self.mapped_key(*k)?);
            &translated
        } else {
            event
        };
        if let Event::Key(k) = event
            && k.kind == KeyEventKind::Press
            && !self.captures()
            && !self.cmdline_active
            && matches!(k.code, K::Char('c' | 'C'))
            && (k.modifiers == M::ALT | M::SHIFT || k.modifiers == M::ALT | M::SHIFT | M::CONTROL)
        {
            self.copy_path(k.modifiers.contains(M::CONTROL));
            return None;
        }
        let action = self.handle_inner(event, cache);
        self.sync_slots();
        action
    }
    fn handle_inner(&mut self, event: &Event, cache: &mut DirMetaCache) -> Option<A> {
        if let Some(progress) = &self.delete_progress {
            if matches!(
                event,
                Event::Key(KeyEvent {
                    code: K::Esc,
                    kind: KeyEventKind::Press,
                    ..
                })
            ) {
                progress.cancel.store(true, Relaxed);
            }
            return None;
        }
        if let Event::Paste(value) = event {
            match &mut self.modal {
                Modal::Filter => self.panes[self.focus].filter.push_str(value),
                Modal::Name { text, .. } => text.push_str(value),
                _ => {
                    if let Some(edit) = self.edit_field() {
                        edit.0.push_str(&render::safe(value))
                    }
                }
            }
            return None;
        }
        if let Event::Mouse(m) = event {
            if let Modal::Diff(d) = &mut self.modal
                && d.mouse(*m)
            {
                return None;
            }
            if matches!(
                m.kind,
                MouseEventKind::ScrollUp | MouseEventKind::ScrollDown
            ) {
                match &mut self.modal {
                    Modal::Viewer(v) => {
                        v.wheel(m.kind);
                        return None;
                    }
                    _ => {}
                }
            }
            let hit = self.hits.hit(m.column, m.row)?;
            if m.kind == MouseEventKind::Down(MouseButton::Left) {
                if matches!(
                    self.modal,
                    Modal::Viewer(_) | Modal::Diff(_) | Modal::Archive(_) | Modal::Find(_)
                ) && let HitTarget::Pane(n @ 2..=10) = hit
                {
                    return self.handle_inner(&Event::Key(KeyEvent::new(K::F(n), M::NONE)), cache);
                }
                match hit {
                    HitTarget::Key(code, mods) => {
                        return self.handle_inner(&Event::Key(KeyEvent::new(code, mods)), cache);
                    }
                    HitTarget::ToggleRow { pane, index } if !self.captures() => {
                        self.focus = pane as usize;
                        let p = &mut self.panes[self.focus];
                        match index {
                            0 => {
                                return self.handle_inner(
                                    &Event::Key(KeyEvent::new(K::Backspace, M::NONE)),
                                    cache,
                                );
                            }
                            1 => self.menu(6),
                            _ => {
                                let sort = [Name, Size, MTime][index - 2];
                                p.sort_rev = sort == p.sort && !p.sort_rev;
                                p.sort = sort;
                                p.sort_rows();
                            }
                        }
                        return None;
                    }
                    _ => {}
                }
            }
            if self.captures() {
                return None;
            }
            let HitTarget::Row { pane, index } = hit else {
                return None;
            };
            let i = pane as usize;
            let p = &mut self.panes[i];
            match m.kind {
                MouseEventKind::Down(MouseButton::Left) => {
                    self.focus = i;
                    p.cursor = index;
                    let path = p.selected()?.0.clone();
                    let double = self
                        .last_click
                        .take()
                        .is_some_and(|(t, v)| v == path && t.elapsed().as_millis() < 450);
                    self.last_click = Some((Instant::now(), path));
                    let dir = p.selected()?.1;
                    if double {
                        self.open_selected()
                    } else {
                        self.preview_click(dir);
                    }
                }
                MouseEventKind::ScrollDown => {
                    p.cursor = (p.cursor + 1).min(p.visible().count().saturating_sub(1))
                }
                MouseEventKind::ScrollUp => p.cursor = p.cursor.saturating_sub(1),
                _ => {}
            }
            return None;
        }
        let Event::Key(k) = event else { return None };
        if k.kind != KeyEventKind::Press {
            return None;
        }
        if k.code == K::Char('?')
            && k.modifiers.is_empty()
            && (!self.captures()
                || matches!(self.modal, Modal::Diff(_) | Modal::Archive(_))
                || matches!(&self.modal,Modal::Viewer(v) if !v.prompting()))
        {
            return Some(A::DispatchShellKey(k.code, M::NONE));
        }
        if k.code == K::F(1) {
            return Some(A::OpenSearchEverywhere);
        }
        if self.transfer.is_some() || self.edit_field().is_some() {
            return self.dialog_key(*k);
        }
        if k.code == K::F(10) && self.captures() {
            self.modal = Modal::None;
            return None;
        }
        if matches!(self.modal, Modal::Menu(..)) {
            return match self.menu_key(k.code)? {
                menu::MenuDispatch::Key(code, mods) => {
                    self.handle_inner(&Event::Key(KeyEvent::new(code, mods)), cache)
                }
                menu::MenuDispatch::Launch(cmd) => Some(A::LaunchApp(cmd)),
                menu::MenuDispatch::Shell(code, mods) => Some(A::DispatchShellKey(code, mods)),
            };
        }

        if matches!(self.modal, Modal::None) && self.slot_key(*k) {
            return None;
        }
        if matches!(self.modal, Modal::Panelize(_)) {
            self.panelize_key(*k);
            return None;
        }
        let p = &mut self.panes[self.focus];
        match &mut self.modal {
            Modal::Archive(browser) => {
                use viewer::viewer_archive::ArchiveOutcome::*;
                let dest_dir = if self.mode == FileManagerMode::DualPane {
                    self.panes[1 - self.focus].root.clone()
                } else {
                    p.root.clone()
                };
                if k.code == K::F(5) {
                    return Some(A::RequestFsOp(FsOp::ExtractArchive(
                        browser.clone(),
                        dest_dir,
                    )));
                }
                match browser.handle_key(*k, &dest_dir) {
                    Stay => (),
                    Preview(v) => self.modal = Modal::Viewer(v),
                    ExitArchive => self.modal = Modal::None,
                }
                return None;
            }
            Modal::Find(find) => {
                use viewer::viewer_find::FindOutcome::*;
                let outcome = find.handle_key(*k);
                if matches!(outcome, Stay) {
                    return None;
                }
                self.modal = Modal::None;
                match outcome {
                    Stay | Close => (),
                    Chdir(dir) => p.enter(dir),
                    View(path) => self.modal = Modal::Loading(viewer::Viewer::start(path)),
                    Edit(path, line) => return Some(A::EditFile(path, line)),
                    Panelize(paths) => p.set_panelized(paths),
                }
                return None;
            }
            Modal::Menu(..) => return None,
            Modal::Chord => {
                self.modal = Modal::None;
                if let K::Char(c @ ('q' | 'i')) = k.code {
                    self.preview = (self.preview != Some(c)).then_some(c);
                    self.quick = None;
                } else {
                    match k.code {
                        K::Char(c @ ('c' | 's' | 'l')) => self.attributes(c),
                        K::Char('!') => self.open_panelize(),
                        K::Char('d') => self.compare_folders(CompareMode::Quick),
                        K::Char('z') => self.compare_folders(CompareMode::SizeOnly),
                        K::Char('D') => self.compare_folders(CompareMode::ThoroughSha256),
                        _ => {}
                    }
                }
                return None;
            }
            Modal::Danger(paths, _, state) => {
                let choice = state.handle_key(*k);
                if choice != DangerOutcome::Pending {
                    let paths = std::mem::take(paths);
                    self.modal = Modal::None;
                    if choice == DangerOutcome::Confirmed {
                        return Some(A::RequestFsOp(FsOp::Delete(paths)));
                    }
                }
                return None;
            }
            Modal::Viewer(v) => {
                if v.handle_key(*k) {
                    self.modal = Modal::None;
                }
                return None;
            }
            Modal::Diff(d) => {
                if d.handle_key(*k) {
                    self.modal = Modal::None;
                } else if let Some((path, line)) = d.take_edit() {
                    return Some(A::EditFile(path, line));
                }
                return None;
            }
            Modal::Loading(_) => {
                if k.code == K::Esc {
                    self.modal = Modal::None
                }
                return None;
            }
            Modal::Filter => {
                match k.code {
                    K::Char(c) => p.filter.push(c),
                    K::Backspace => {
                        p.filter.pop();
                    }
                    K::Esc => {
                        p.filter.clear();
                        self.modal = Modal::None
                    }
                    K::Enter => self.modal = Modal::None,
                    _ => {}
                }
                p.cursor = 0;
                return None;
            }
            Modal::Name { kind, text } => {
                match k.code {
                    K::Esc => self.modal = Modal::None,
                    K::Backspace => {
                        text.pop();
                    }
                    K::Char(c) => {
                        text.push(c);
                        if *kind == b's' {
                            let pos = p.visible().position(|(path, _)| {
                                path.file_name().is_some_and(|n| {
                                    n.to_string_lossy()
                                        .to_lowercase()
                                        .starts_with(&text.to_lowercase())
                                })
                            });
                            if let Some(i) = pos {
                                p.cursor = i;
                            }
                        }
                    }
                    K::Enter => {
                        let kind = *kind;
                        let name = std::mem::take(text);
                        self.modal = Modal::None;
                        if kind == b's' {
                            return None;
                        }
                        p.mask(kind, &name);
                    }
                    _ => {}
                }
                return None;
            }
            Modal::None => {}
            _ => return None,
        }
        let dual = self.mode == FileManagerMode::DualPane;
        if k.modifiers == M::CONTROL && k.code == K::Char('u') && dual {
            self.slot_state.swap_slots();
            self.panes.swap(0, 1);
            self.focus = 1 - self.focus;
            self.refresh();
            return None;
        }
        if k.modifiers == M::ALT && k.code == K::Char('i') && dual {
            let root = p.root.clone();
            self.panes[1 - self.focus].enter(root);
            return None;
        }
        let last = p.visible().count().saturating_sub(1);
        let prompt = |kind| Modal::Name {
            kind,
            text: String::new(),
        };
        match (k.modifiers, k.code) {
            (_, K::Char('?')) if k.modifiers.contains(M::ALT) => self.find(),
            (M::CONTROL, K::Char('x')) => self.modal = Modal::Chord,
            (_, K::Enter) if k.modifiers.contains(M::ALT) => self.append_name(),
            (_, K::Char(':')) => self.cmdline_active = true,
            (M::ALT, K::Char(c @ ('b' | 'r'))) => self.pick_revision(c == 'b'),
            (M::ALT, K::Home) => {
                if let Some(home) = dirs::home_dir() {
                    self.panes[self.focus].enter(home)
                }
            }
            (M::ALT, K::Char('t')) => {
                p.view = match p.view {
                    Full => Brief,
                    Brief => Long,
                    Long => Full,
                }
            }
            (M::CONTROL, K::Char(' ')) | (_, K::Null) => {
                if !p.up()
                    && self.sizing.is_none()
                    && let Some((path, true)) = p.selected()
                {
                    let job = ops::spawn_dir_size(path.clone(), Default::default());
                    self.sizing = Some((path.clone(), job));
                }
            }
            (M::CONTROL, K::Char('r')) => self.refresh(),
            (M::ALT, K::Char('o')) if dual => {
                let path = p.target().to_owned();
                p.cursor = (p.cursor + 1).min(last);
                self.panes[1 - self.focus].enter(path)
            }
            (M::ALT, K::Char('y' | 'u')) => {
                p.at =
                    p.at.saturating_add_signed(if k.code == K::Char('y') { -1 } else { 1 })
                        .min(p.history.len() - 1);
                p.enter(p.history[p.at].clone())
            }
            (M::CONTROL, K::Char('\\')) => self.menu(7),
            (_, K::Char('h' | 'H')) if k.modifiers.contains(M::ALT) => self.menu(6),
            (M::ALT | M::CONTROL, K::Char('s')) => self.modal = prompt(b's'),
            (M::CONTROL, K::PageUp | K::Char('t')) => {
                let code = if k.code == K::PageUp {
                    K::Backspace
                } else {
                    K::Insert
                };
                return self.handle_inner(&Event::Key(KeyEvent::new(code, M::NONE)), cache);
            }
            _ => return self.normal(k, cache),
        }
        None
    }
    fn normal(&mut self, k: &KeyEvent, cache: &mut DirMetaCache) -> Option<A> {
        if k.modifiers.intersects(M::CONTROL | M::ALT) {
            return None;
        }
        let dual = self.mode == FileManagerMode::DualPane;
        let p = &mut self.panes[self.focus];
        let last = p.visible().count().saturating_sub(1);
        match k.code {
            K::Char('d') if dual => self.open_diff_for_selected_pair(),
            K::Home => p.cursor = 0,
            K::End => p.cursor = last,
            K::PageDown => p.cursor = (p.cursor + p.page.max(1)).min(last),
            K::PageUp => p.cursor = p.cursor.saturating_sub(p.page.max(1)),
            K::Char(c @ ('+' | '-' | '\\')) => {
                self.modal = Modal::Name {
                    kind: c as u8,
                    text: String::new(),
                }
            }
            K::Char('*') => p.mask(b'*', "*"),
            K::F(2) => self.menu(5),
            K::F(9) => self.menu(self.focus * 4),
            K::F(10) | K::Char('q') => return Some(A::Quit),
            K::Tab if dual => self.focus = 1 - self.focus,
            K::Up | K::Char('k') => p.cursor = p.cursor.saturating_sub(1),
            K::Down | K::Char('j') => {
                p.cursor = (p.cursor + 1).min(p.visible().count().saturating_sub(1))
            }
            K::Backspace if p.panelized => p.enter(p.root.clone()),
            K::Backspace => {
                if let Some(root) = p.root.parent() {
                    p.enter(root.into())
                }
            }
            K::Char('/') => self.modal = Modal::Filter,
            K::Char('.') => {
                p.hidden = !p.hidden;
                p.cursor = 0
            }
            K::Enter => self.open_selected(),
            K::Char(' ') | K::Insert => {
                if p.up() {
                    p.cursor = last.min(1);
                    return None;
                }
                let path = p.selected()?.0.clone();
                if k.code == K::Insert {
                    p.cursor = (p.cursor + 1).min(last)
                }
                if !p.marks.remove(&path) {
                    p.marks.insert(path);
                }
            }
            K::F(4) if k.modifiers.contains(M::SHIFT) => self.open_prompt(k),
            K::F(3 | 4) if p.up() => {}
            K::F(3) => self.modal = Modal::Loading(viewer::Viewer::start(p.selected()?.0.clone())),
            K::F(4) => return Some(A::RunExternalEditor(p.selected()?.0.clone())),
            K::F(5..=7) => self.open_prompt(k),
            K::F(8) | K::Delete if k.code == K::F(8) || k.modifiers == M::SHIFT => {
                let paths = p.sources();
                if !paths.is_empty() {
                    let preflight = self.history_sink.preflight_delete(&paths);
                    self.modal = Modal::Danger(paths, preflight, DangerModalState::new())
                }
            }
            K::Char('a' | 'ф') => return Some(A::LaunchAgentHere(p.target().into())),
            K::Char('o' | 'щ') => {
                let path = p.target();
                return Some(if cache.get(path).is_some_and(|r| r.vibe_coord.is_some()) {
                    A::OpenProjectInTree(path.into())
                } else {
                    A::Notify("Not a Vibe project".into())
                });
            }
            K::Char('w' | 'ц') => {
                let path = p.target();
                if let Some(common) = cache.get(path).and_then(|r| r.git_common_dir.clone()) {
                    return Some(A::JumpToWorktree(common, path.into()));
                }
                return Some(A::Notify("No worktree at this directory".into()));
            }
            K::Char('f') if !dual => return Some(A::OpenInDualFiles(self.active_root().into())),
            K::Char('=') if dual => {
                let path = p.target().to_owned();
                let (tx, rx) = std::sync::mpsc::sync_channel(1);
                self.compare = Some(rx);
                std::thread::spawn(move || {
                    let _ = tx.send(compare_target(&path));
                });
            }
            _ => {}
        }
        None
    }
    pub(super) fn find(&mut self) {
        self.modal = Modal::Find(viewer::viewer_find::FindFileModal::new(
            self.active_root().to_path_buf(),
        ));
    }
    fn open_selected(&mut self) {
        let p = &mut self.panes[self.focus];
        if let Some((path, dir)) = p.selected().cloned() {
            if dir {
                p.enter(path)
            } else if viewer::viewer_archive::is_archive_path(&path) {
                match viewer::viewer_archive::ArchiveBrowser::open(&path) {
                    Ok(a) => self.modal = Modal::Archive(a),
                    Err(e) => self.status = e.to_string(),
                }
            } else {
                self.modal = Modal::Loading(viewer::Viewer::start(path))
            }
        }
    }
}
pub(super) fn compare_target(path: &Path) -> anyhow::Result<PathBuf> {
    let repo = vibe_wt::RepoContext::discover(path)?;
    let rows = repo.list_worktrees()?;
    let current = rows
        .iter()
        .filter(|w| path.starts_with(&w.path))
        .max_by_key(|w| w.path.components().count());
    let family = vibe_wt::family::FamilyStore::new(&repo.git_common_dir).read()?;
    let parent = current
        .and_then(|w| {
            family
                .nodes
                .values()
                .find(|n| Path::new(&n.path) == vibe_wt::strip_verbatim_prefix(&w.path))
        })
        .and_then(|n| family.nodes.get(n.parent_id.as_ref()?))
        .and_then(|n| {
            rows.iter().find(|w| {
                !w.is_prunable
                    && !w.is_bare
                    && Path::new(&n.path) == vibe_wt::strip_verbatim_prefix(&w.path)
            })
        });
    parent
        .or_else(|| rows.first().filter(|w| !w.is_bare && !w.is_prunable))
        .map(|w| {
            current.map_or_else(
                || w.path.clone(),
                |wt| preserve_relative_subdir(path, &wt.path, &w.path),
            )
        })
        .ok_or_else(|| anyhow::anyhow!("No verified parent or primary checkout"))
}

#[cfg(test)]
impl FileManagerWidget {
    pub(in crate::commands::workspace_tui) fn hold_test_op(
        &mut self,
        rx: Receiver<anyhow::Result<String>>,
    ) {
        self.op = Some(rx);
    }
}
