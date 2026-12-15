specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-WORKTREES");
use super::*;
impl WorkspaceApp {
    pub(in crate::commands::workspace_tui) fn refresh_worktrees(
        &mut self,
        focus: Option<(PathBuf, PathBuf)>,
    ) -> bool {
        let w = &mut self.worktrees;
        let generation = w.generation.wrapping_add(1);
        let root = focus
            .as_ref()
            .map_or_else(|| self.root.clone(), |(_, p)| p.clone());
        if !self.prober.submit(
            ProbeOwner::Inventory,
            generation,
            Listing::Worktrees(root.clone()),
        ) {
            return false;
        }
        if let (Some(common), Some(path)) = (&w.model.common, w.selected.as_ref()) {
            w.remember.insert(common.clone(), path.path.clone());
        }
        w.generation = generation;
        w.launch_path = Some(root);
        w.focus = focus;
        true
    }
    pub(in crate::commands::workspace_tui) fn probe_tick(&mut self) -> bool {
        let mut changed = self.files.tick() | self.embedded_files.tick();
        if self.active == Screen::Files {
            self.files.visible_probe_requests(&mut self.prober);
        }
        let w = &mut self.worktrees;
        changed |= self
            .prober
            .drain(&mut self.dir_cache, |owner, event| match owner {
                ProbeOwner::EmbeddedLeft => self.embedded_files.apply_probe_updates(owner, event),
                ProbeOwner::Inventory => match event {
                    Update::WorktreeInventory(s) => w.install(WorktreeModel::join(s)),
                    Update::Error(e) => w.install(WorktreeModel {
                        warning: Some(repos::safe_text(&e)),
                        ..Default::default()
                    }),
                    _ => {}
                },
                _ => self.files.apply_probe_updates(owner, event),
            });
        if self.active == Screen::Worktrees {
            self.sync_embedded();
            self.embedded_files.visible_probe_requests(&mut self.prober);
        }
        if changed {
            self.update_checkout_index();
        }
        changed
    }
}
