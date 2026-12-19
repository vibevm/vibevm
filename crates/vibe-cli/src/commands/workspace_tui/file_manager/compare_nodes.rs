#![deny(unsafe_code)]
//! Compare directory nodes and same-named regular file pairs.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use viewer::viewer_diff::{CompareMode, compare_directories};
impl FileManagerWidget {
    pub(crate) fn open_compare_pair(&mut self, left: PathBuf, right: PathBuf, mode: CompareMode) {
        if !self.retarget_dual(left, right) {
            self.status = "Operation in progress".into();
            return;
        }
        self.run_compare(mode);
    }
    pub(super) fn run_compare(&mut self, mode: CompareMode) {
        let label = match mode {
            CompareMode::Quick => "Quick",
            CompareMode::SizeOnly => "SizeOnly",
            CompareMode::ThoroughSha256 => "ThoroughSha256",
        };
        match compare_directories(self.root(0), self.root(1), mode) {
            Ok((left, right)) => {
                self.status = format!(
                    "Compare ({label}): {} left, {} right differ",
                    left.len(),
                    right.len()
                );
                self.panes[0].marks = left;
                self.panes[1].marks = right;
            }
            Err(e) => self.status = e.to_string(),
        }
    }
    pub(crate) fn open_diff_for_selected_pair(&mut self) {
        if self.mode != FileManagerMode::DualPane {
            return;
        }
        let pane = &self.panes[self.focus];
        let Some((path, false)) = pane.selected().filter(|_| !pane.up()) else {
            return;
        };
        let Some(name) = path.file_name() else { return };
        let opposite = self.panes[1 - self.focus].root.join(name);
        let regular = |p: &Path| {
            std::fs::symlink_metadata(p)
                .is_ok_and(|m| m.is_file() && !vibe_reflink::is_symlink_or_junction(&m))
        };
        if !regular(path) || !regular(&opposite) {
            self.status = "Select same-named regular files in both panes".into();
            return;
        }
        let pair = if self.focus == 0 {
            (path.as_path(), opposite.as_path())
        } else {
            (opposite.as_path(), path.as_path())
        };
        self.modal = Modal::Diff(PairViewer::start_pair(
            DiffSideSpec::File(pair.0.into()),
            DiffSideSpec::File(pair.1.into()),
            Default::default(),
        ));
    }
}
