specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL");
use super::*;
use crate::commands::tree::tui::ui::{DangerOutcome, hit_map::HitTarget};
use FileManagerAction as A;
use ratatui_crossterm::crossterm::event::{
    Event, KeyCode as K, KeyEventKind, KeyModifiers as M, MouseButton, MouseEventKind,
};
impl FileManagerWidget {
    pub fn handle(&mut self, event: &Event, cache: &mut DirMetaCache) -> Option<A> {
        if let Event::Paste(value) = event {
            match &mut self.modal {
                Modal::Filter => self.panes[self.focus].filter.push_str(value),
                Modal::Name { text, .. } => text.push_str(value),
                _ => {}
            }
            return None;
        }
        if let Event::Mouse(m) = event {
            if self.captures() {
                return None;
            }
            let Some(HitTarget::Row { pane, index }) = self.hits.hit(m.column, m.row) else {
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
                    if double {
                        self.open_selected()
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
        let different_roots = self.panes[0].root != self.panes[1].root;
        let p = &mut self.panes[self.focus];
        match &mut self.modal {
            Modal::Danger(paths, state) => {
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
                match k.code {
                    K::Up => v.scroll_by(-1),
                    K::Down => v.scroll_by(1),
                    K::PageDown => v.scroll_by(20),
                    K::PageUp => v.scroll_by(-20),
                    K::Esc => self.modal = Modal::None,
                    _ => {}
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
                    K::Char(c) => text.push(c),
                    K::Enter => {
                        let kind = *kind;
                        let name = std::mem::take(text);
                        self.modal = Modal::None;
                        if kind == 7 {
                            return Some(A::RequestFsOp(FsOp::Mkdir(p.root.clone(), name.into())));
                        }
                        return Some(A::RequestFsOp(FsOp::Rename(
                            p.selected()?.0.clone(),
                            name.into(),
                        )));
                    }
                    _ => {}
                }
                return None;
            }
            Modal::None => {}
        }
        let dual = self.mode == FileManagerMode::DualPane;
        if k.modifiers == M::CONTROL && k.code == K::Char('u') && dual {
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
        if k.modifiers.intersects(M::CONTROL | M::ALT) {
            return None;
        }
        match k.code {
            K::Char('q') => return Some(A::Quit),
            K::Tab if dual => self.focus = 1 - self.focus,
            K::Up | K::Char('k') => p.cursor = p.cursor.saturating_sub(1),
            K::Down | K::Char('j') => {
                p.cursor = (p.cursor + 1).min(p.visible().count().saturating_sub(1))
            }
            K::Backspace => {
                if let Some(root) = p.root.parent() {
                    p.enter(root.into())
                }
            }
            K::Char('~') => {
                if let Some(home) = dirs::home_dir() {
                    p.enter(home)
                }
            }
            K::Char('/') => self.modal = Modal::Filter,
            K::Char('.') => {
                p.hidden = !p.hidden;
                p.cursor = 0
            }
            K::Enter => self.open_selected(),
            K::Char(' ') | K::Insert => {
                let path = p.selected()?.0.clone();
                if !p.marks.remove(&path) {
                    p.marks.insert(path);
                }
            }
            K::F(3) => self.modal = Modal::Loading(viewer::Viewer::start(p.selected()?.0.clone())),
            K::F(4) => return Some(A::RunExternalEditor(p.selected()?.0.clone())),
            K::F(5) | K::F(6) if dual && (k.code == K::F(5) || different_roots) => {
                let src = self.panes[self.focus].sources();
                let dst = self.root(1 - self.focus).into();
                return Some(A::RequestFsOp(if k.code == K::F(5) {
                    FsOp::Copy(src, dst)
                } else {
                    FsOp::Move(src, dst)
                }));
            }
            K::F(6) | K::F(7) => {
                self.modal = Modal::Name {
                    kind: if k.code == K::F(6) { 6 } else { 7 },
                    text: String::new(),
                }
            }
            K::F(8) => {
                let paths = p.sources();
                if !paths.is_empty() {
                    self.modal = Modal::Danger(paths, DangerModalState::new())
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
            K::Char('f') if !dual => return Some(A::OpenInDualFiles(p.root.clone())),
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
    fn open_selected(&mut self) {
        let p = &mut self.panes[self.focus];
        if let Some((path, dir)) = p.selected().cloned() {
            if dir {
                p.enter(path)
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
        .map(|w| w.path.clone())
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
