//! File browsing state, independent of the enclosing terminal and shell.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL");
mod input;
mod native;
mod ops;
mod ops_guard;
mod pane;
mod render;
mod viewer;
use super::{
    dir_prober::{AsyncDirProber, Listing, Update},
    tui_store::dir_meta_cache::DirMetaCache,
};
use crate::commands::tree::tui::ui::{DangerModalState, hit_map::HitMap};
pub(super) use ops::FsOp;
use pane::Pane;
use std::{
    path::{Path, PathBuf},
    sync::mpsc::Receiver,
    time::Instant,
};
mod state;
use state::Modal;
pub(super) use state::{FileManagerAction, FileManagerMode};
pub(super) struct FileManagerWidget {
    mode: FileManagerMode,
    panes: [Pane; 2],
    focus: usize,
    modal: Modal,
    hits: HitMap,
    last_click: Option<(Instant, PathBuf)>,
    pub status: String,
    op: Option<Receiver<anyhow::Result<String>>>,
    compare: Option<Receiver<anyhow::Result<PathBuf>>>,
}
impl FileManagerWidget {
    pub fn new(mode: FileManagerMode, left: PathBuf, right: Option<PathBuf>) -> Self {
        Self {
            mode,
            panes: [Pane::new(left.clone()), Pane::new(right.unwrap_or(left))],
            focus: 0,
            modal: Modal::None,
            hits: Default::default(),
            last_click: None,
            status: String::new(),
            op: None,
            compare: None,
        }
    }
    pub fn root(&self, index: usize) -> &Path {
        &self.panes[index].root
    }
    pub fn mouse_hit(&self, e: &ratatui_crossterm::crossterm::event::Event) -> bool {
        matches!(e,ratatui_crossterm::crossterm::event::Event::Mouse(m) if self.hits.hit(m.column,m.row).is_some())
    }
    pub fn captures(&self) -> bool {
        !matches!(self.modal, Modal::None)
    }
    pub fn refresh(&mut self) {
        for p in &mut self.panes {
            p.generation = p.generation.wrapping_add(1);
            p.pending = true;
        }
        self.hits.clear();
    }
    pub fn visible_probe_requests(&mut self, prober: &mut AsyncDirProber) {
        for (i, p) in self.panes.iter_mut().enumerate() {
            if p.pending
                && (i == 0 || self.mode == FileManagerMode::DualPane)
                && prober.submit(
                    (i + 1) as u8,
                    p.generation,
                    Listing::Directory(p.root.clone()),
                )
            {
                p.pending = false;
            }
        }
    }
    pub fn apply_probe_updates(&mut self, id: u8, update: Update) {
        let Some(p) = id
            .checked_sub(1)
            .and_then(|i| self.panes.get_mut(i as usize))
        else {
            return;
        };
        if p.pending {
            return;
        }
        match update {
            Update::Files(rows, more) => {
                p.update(rows, more);
                self.hits.clear()
            }
            Update::Error(e) => {
                p.update(Vec::new(), false);
                self.status = e
            }
            _ => {}
        }
    }
    pub fn execute(&mut self, op: FsOp, root: PathBuf) {
        if self.op.is_some() {
            self.status = "Operation in progress".into();
            return;
        }
        let roots = [root, self.root(0).into(), self.root(1).into()];
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        self.op = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(op.run(&roots));
        });
    }
    pub fn tick(&mut self) -> bool {
        let mut changed = false;
        if let Modal::Loading(rx) = &self.modal
            && let Ok(result) = rx.try_recv()
        {
            self.modal = match result {
                Ok(v) => Modal::Viewer(v),
                Err(e) => {
                    self.status = e.to_string();
                    Modal::None
                }
            };
            changed = true
        }
        if let Some(rx) = &self.op
            && let Ok(result) = rx.try_recv()
        {
            self.status = result.unwrap_or_else(|e| format!("{e:#}"));
            self.op = None;
            self.refresh();
            changed = true
        }
        if let Some(rx) = &self.compare
            && let Ok(result) = rx.try_recv()
        {
            self.compare = None;
            match result {
                Ok(p) => self.panes[1 - self.focus].enter(p),
                Err(e) => self.status = e.to_string(),
            };
            changed = true
        }
        changed
    }
}

#[cfg(test)]
mod tests;
