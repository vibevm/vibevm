specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use ratatui_core::{buffer::Buffer, layout::Rect};
use vibe_wt::BranchSnapshotEntryKind as Kind;

#[derive(Debug, Clone)]
pub(crate) struct BranchSnapshotViewer {
    pub repo_hint: PathBuf,
    pub full_ref: String,
    pub display_name: String,
    pub commit_oid: String,
    pub subdir: String,
    pub listing: vibe_wt::BranchSnapshotListing,
    pub cursor: usize,
    pub preview: Option<vibe_wt::BranchSnapshotFile>,
    pub notice: Option<String>,
    pub read_only: bool,
}
impl BranchSnapshotViewer {
    pub(crate) fn open(repo_hint: PathBuf, full_ref: &str) -> Result<Self, String> {
        let listing = vibe_wt::list_branch_snapshot_dir(&repo_hint, full_ref, "")
            .map_err(|e| e.to_string())?;
        Ok(Self {
            repo_hint,
            full_ref: full_ref.into(),
            display_name: listing.display_name.clone(),
            commit_oid: listing.commit_oid.clone(),
            subdir: String::new(),
            read_only: listing.read_only,
            listing,
            cursor: 0,
            preview: None,
            notice: None,
        })
    }
    pub(crate) fn move_cursor(&mut self, delta: isize) {
        self.cursor = self
            .cursor
            .saturating_add_signed(delta)
            .min(self.listing.entries.len().saturating_sub(1));
    }
    fn load(&mut self, subdir: &str) {
        match vibe_wt::list_branch_snapshot_dir(&self.repo_hint, &self.full_ref, subdir) {
            Ok(listing) => {
                self.commit_oid.clone_from(&listing.commit_oid);
                self.subdir.clone_from(&listing.subdir);
                self.listing = listing;
                self.cursor = 0;
                self.preview = None;
                self.notice = None;
            }
            Err(e) => self.notice = Some(e.to_string()),
        }
    }
    pub(crate) fn enter(&mut self) {
        let Some(entry) = self.listing.entries.get(self.cursor).cloned() else {
            return;
        };
        self.notice = None;
        match entry.kind {
            Kind::Tree => self.load(&entry.rel_path),
            Kind::Blob | Kind::Symlink => match vibe_wt::read_branch_snapshot_file(
                &self.repo_hint,
                &self.full_ref,
                &entry.rel_path,
                64 * 1024,
            ) {
                Ok(file) => {
                    self.commit_oid.clone_from(&file.commit_oid);
                    self.preview = Some(file);
                }
                Err(e) => self.notice = Some(e.to_string()),
            },
            Kind::Submodule => {
                self.notice = Some(format!(
                    "Submodule pointer @{}",
                    entry.object_id.chars().take(7).collect::<String>()
                ))
            }
        }
    }
    pub(crate) fn go_up(&mut self) -> bool {
        if self.preview.take().is_some() {
            return true;
        }
        if self.subdir.is_empty() {
            return false;
        }
        let parent = self
            .subdir
            .rsplit_once('/')
            .map_or("", |(p, _)| p)
            .to_owned();
        self.load(&parent);
        true
    }
    pub(crate) fn draw(&self, area: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang) {
        use super::render::{frame, line};
        let short: String = self.commit_oid.chars().take(7).collect();
        let title = format!(
            " {} · {} @{} ",
            lang.tr(
                "read-only · branch snapshot",
                "только чтение · снимок ветки"
            ),
            repos::safe_text(&self.display_name),
            short
        );
        let inner = frame(area, buf, theme, &title);
        line(
            inner,
            0,
            buf,
            theme.dim(),
            &format!("/{}  (read-only Git tree)", repos::safe_text(&self.subdir)),
        );
        if let Some(file) = &self.preview {
            let banner = if file.is_binary {
                " [binary file — preview suppressed]"
            } else if file.truncated {
                " [truncated]"
            } else {
                ""
            };
            line(
                inner,
                1,
                buf,
                theme.text(),
                &format!(
                    "{} · {} bytes{banner}",
                    repos::safe_text(&file.rel_path),
                    file.total_bytes
                ),
            );
            if !file.is_binary {
                for (i, text) in String::from_utf8_lossy(&file.content)
                    .lines()
                    .take(inner.height.saturating_sub(3) as usize)
                    .enumerate()
                {
                    line(
                        inner,
                        i as u16 + 2,
                        buf,
                        theme.text(),
                        &repos::safe_text(text),
                    );
                }
            }
        } else {
            let height = inner.height.saturating_sub(2) as usize;
            let start = self.cursor.saturating_sub(height.saturating_sub(1));
            for (i, entry) in self
                .listing
                .entries
                .iter()
                .enumerate()
                .skip(start)
                .take(height)
            {
                let suffix = match entry.kind {
                    Kind::Tree => "/",
                    Kind::Symlink => "@",
                    Kind::Submodule => " (submodule)",
                    Kind::Blob => "",
                };
                let size = entry
                    .size_bytes
                    .map(|s| format!("  {s}"))
                    .unwrap_or_default();
                line(
                    inner,
                    (i - start) as u16 + 1,
                    buf,
                    if i == self.cursor {
                        theme.selection()
                    } else {
                        theme.text()
                    },
                    &format!("{}{suffix}{size}", repos::safe_text(&entry.name)),
                );
            }
        }
        let hint = self.notice.as_deref().unwrap_or(if self.preview.is_some() {
            "Backspace / Esc: back to tree"
        } else {
            "Enter: open · Backspace: up · Esc: close"
        });
        line(
            inner,
            inner.height.saturating_sub(1),
            buf,
            theme.dim(),
            &repos::safe_text(hint),
        );
    }
}
