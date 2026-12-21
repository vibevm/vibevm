#![deny(unsafe_code)]
use super::{git_changes::LiveGitChanges, review_ops::ReviewHunk, *};
use crate::commands::tree::tui::ui::editor::CompareBase;
use vibe_wt::{
    RepoContext,
    git_client::{
        self as git,
        hunk_key::{Layer, SelectionKey},
    },
};
impl FileEditSession {
    pub(super) fn project_review(&self, g: &mut LiveGitChanges) {
        g.indexable = self.live.disk.is_some()
            && self.map_ready().is_ok_and(|m| {
                matches!(m.base, CompareBase::Head { .. } | CompareBase::Index { .. })
            });
        let Some(marks) = self.live.disk.as_ref().and_then(|d| d.selection.as_ref()) else {
            return;
        };
        if !g.indexable {
            return;
        }
        let Ok(hunks) = self.review_hunks() else {
            return;
        };
        for h in &hunks {
            if let Some(s) = &h.saved
                && s.list.is_some()
            {
                let on = marks
                    .included
                    .iter()
                    .any(|k| k.anchor == s.key && k.lines.is_empty());
                g.checks.insert(h.line(), on);
            }
        }
    }
    pub(super) fn toggle_review(&mut self, h: &ReviewHunk) -> Result<()> {
        self.validate_review(h)?;
        let (root, f) = self.checked_file()?;
        let on = self
            .live_git
            .as_ref()
            .and_then(|g| g.checkbox(h.line()))
            .ok_or_else(|| anyhow::anyhow!("No saved selection"))?;
        let store = git::ChangelistStore::new(RepoContext::discover(&root)?.git_common_dir);
        let report = git::reanchor_place(&root, &store, &f.place_id)?;
        let p = report.place;
        ensure!(
            !report.frozen
                && self.live.disk.as_ref().and_then(|d| d.selection.as_ref()) == Some(&p.selection),
            "Selection changed"
        );
        let mut marks = p.selection;
        let key = SelectionKey {
            anchor: h.target()?.key.clone(),
            layer: Layer::HeadWork,
            source_digest: f
                .revision
                .disk_digest
                .ok_or_else(|| anyhow::anyhow!("Missing disk digest"))?,
            lines: vec![],
        };
        marks.included.retain(|m| m.anchor != key.anchor);
        marks.excluded.retain(|m| m.anchor != key.anchor);
        if on {
            marks.excluded.push(key)
        } else {
            marks.included.push(key)
        }
        store.set_selection_checked(&f.place_id, p.revision, marks)?;
        self.refresh_review();
        Ok(())
    }
}
