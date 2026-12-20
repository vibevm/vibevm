#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);

mod diff_job;
mod input;
mod render;
pub(super) use render::size as display_size;
#[cfg(test)]
mod tests;

use crate::commands::tg_i18n::UiLang;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};
use vibe_wt::{
    RepoContext, WtResult,
    git_client::{self, SelectionSet},
};

pub(crate) enum ChangesMode {
    CarryOutsideGit {
        source_label: String,
        target_label: String,
    },
    // Retained for read-only rendering fixtures; Worktrees navigates to Commit.
    #[cfg_attr(not(test), allow(dead_code))]
    CommitSelected,
}

pub(crate) enum ChangesOverlayAction {
    Continue,
    Cancelled,
    ConfirmedCarry(Vec<PathBuf>),
}

pub(crate) struct ChangeNodeRow {
    pub rel_path: String,
    pub name: String,
    pub depth: usize,
    pub is_dir: bool,
    pub is_cache: bool,
    pub collapsed_file_count: Option<usize>,
    pub status_tag: String,
    pub size_bytes: u64,
    pub is_symlink: bool,
}

pub(crate) struct ChangesProviderState {
    pub worktree_root: PathBuf,
    pub mode: ChangesMode,
    pub branch: Option<String>,
    pub selection: SelectionSet,
    pub rows: Vec<ChangeNodeRow>,
    /// Cache directories are display-only: carry accepts regular leaf files.
    /// They remain in the unselected summary, subject to trash eviction quota.
    pub leaf_paths: Vec<String>,
    pub collapsed_dirs: BTreeSet<String>,
    /// Index into visible_rows(), not the underlying inventory.
    pub cursor: usize,
    pub filter: String,
    pub filter_active: bool,
    pub diff_preview: Option<diff_job::Preview>,
    pub reveal_secrets: bool,
    pub commit_message: Option<String>,
    pub error: Option<String>,
}

impl ChangesProviderState {
    fn hint(&self, lang: UiLang) -> &'static str {
        if self.diff_preview.as_ref().is_some_and(|p| p.focused) {
            return lang.tr(
                "Tab: tree · v: view · w: words · z: fold · Esc: close",
                "Tab: дерево · v: вид · w: слова · z: свернуть · Esc: закрыть",
            );
        }
        match self.mode {
            ChangesMode::CarryOutsideGit { .. } => {
                lang.tr("Space: check · d: diff · a: all · n: none · Enter: confirm · Esc: cancel",
                    "Пробел: выбрать · d: различия · a: всё · n: ничего · Enter: подтвердить · Esc: отмена")
            }
            ChangesMode::CommitSelected if self.commit_message.is_none() => {
                lang.tr("Space: check · d: diff · a: all · n: none · Enter: next · Esc: cancel",
                    "Пробел: выбрать · d: различия · a: всё · n: ничего · Enter: далее · Esc: отмена")
            }
            ChangesMode::CommitSelected => lang.tr("Text: Type message · Enter: commit · Esc: back",
                "Текст: Введите сообщение · Enter: коммит · Esc: назад"),
        }
    }

    pub(crate) fn for_carry(
        repo: &RepoContext,
        source_root: &Path,
        target_root: Option<&Path>,
        source_label: String,
        target_label: String,
    ) -> WtResult<Self> {
        let rows = git_client::diff_outside_git_against_target(repo, source_root, target_root)?
            .into_iter()
            .map(|e| ChangeNodeRow {
                name: basename(&e.rel_path),
                depth: e.rel_path.matches('/').count(),
                rel_path: e.rel_path,
                is_dir: e.is_dir,
                is_cache: e.is_cache,
                collapsed_file_count: e.collapsed_file_count,
                status_tag: if e.is_cache {
                    "cache"
                } else {
                    match e.kind {
                        git_client::OutsideGitDiffKind::New => "new",
                        git_client::OutsideGitDiffKind::Changed => "changed",
                    }
                }
                .into(),
                size_bytes: e.size_bytes,
                is_symlink: e.is_symlink,
            })
            .collect();
        Ok(Self::from_rows(
            source_root,
            ChangesMode::CarryOutsideGit {
                source_label,
                target_label,
            },
            rows,
        ))
    }

    #[cfg(test)]
    pub(crate) fn for_commit(worktree_root: &Path) -> WtResult<Self> {
        use git_client::ChangeKind;
        let snapshot = git_client::inspect_repo_snapshot(worktree_root)?;
        let rows = snapshot
            .changes
            .entries
            .into_iter()
            .filter(|e| e.kind != ChangeKind::IgnoredOwn)
            .map(|e| ChangeNodeRow {
                name: basename(&e.rel_path),
                depth: e.rel_path.matches('/').count(),
                rel_path: e.rel_path,
                is_dir: e.is_dir,
                is_cache: e.is_cache,
                collapsed_file_count: e.collapsed_file_count,
                status_tag: match e.kind {
                    ChangeKind::Staged => "staged",
                    ChangeKind::Added => "new",
                    ChangeKind::Deleted => "deleted",
                    ChangeKind::Untracked => "untracked",
                    ChangeKind::IgnoredCache => "cache",
                    _ => "modified",
                }
                .into(),
                size_bytes: e.size_bytes.unwrap_or(0),
                is_symlink: e.is_symlink,
            })
            .collect();
        let mut state = Self::from_rows(worktree_root, ChangesMode::CommitSelected, rows);
        state.branch = snapshot.branch;
        Ok(state)
    }

    fn from_rows(root: &Path, mode: ChangesMode, rows: Vec<ChangeNodeRow>) -> Self {
        let mut tree: BTreeMap<String, ChangeNodeRow> =
            rows.into_iter().map(|r| (r.rel_path.clone(), r)).collect();
        for path in tree.keys().cloned().collect::<Vec<_>>() {
            let mut parent = path.as_str();
            while let Some((p, _)) = parent.rsplit_once('/') {
                tree.entry(p.into()).or_insert_with(|| ChangeNodeRow {
                    rel_path: p.into(),
                    name: basename(p),
                    depth: p.matches('/').count(),
                    is_dir: true,
                    is_cache: false,
                    collapsed_file_count: None,
                    status_tag: String::new(),
                    size_bytes: 0,
                    is_symlink: false,
                });
                parent = p;
            }
        }
        let mut rows: Vec<_> = tree.into_values().collect();
        // Component sorting keeps a folder and all its descendants contiguous.
        rows.sort_by(|a, b| a.rel_path.split('/').cmp(b.rel_path.split('/')));
        for i in 0..rows.len() {
            if rows[i].is_dir && !rows[i].is_cache {
                rows[i].size_bytes = rows
                    .iter()
                    .filter(|r| {
                        (!r.is_dir || r.is_cache) && descendant(&r.rel_path, &rows[i].rel_path)
                    })
                    .map(|r| r.size_bytes)
                    .sum();
            }
        }
        let leaf_paths = rows
            .iter()
            .filter(|r| {
                !r.is_dir
                    && !r.is_cache
                    && (!matches!(mode, ChangesMode::CarryOutsideGit { .. })
                        || (!r.is_symlink && regular_leaf(root, &r.rel_path)))
            })
            .map(|r| r.rel_path.clone())
            .collect();
        let collapsed_dirs = rows
            .iter()
            .filter(|r| r.is_dir && r.is_cache)
            .map(|r| r.rel_path.clone())
            .collect();
        Self {
            worktree_root: root.into(),
            mode,
            branch: None,
            selection: SelectionSet::default(),
            rows,
            leaf_paths,
            collapsed_dirs,
            cursor: 0,
            filter: String::new(),
            filter_active: false,
            diff_preview: None,
            reveal_secrets: false,
            commit_message: None,
            error: None,
        }
    }

    pub(crate) fn selected_summary(&self) -> (usize, u64, usize, u64) {
        let mut totals = (0, 0, 0, 0);
        for row in self.rows.iter().filter(|r| !r.is_dir || r.is_cache) {
            let count = row.collapsed_file_count.unwrap_or(1);
            if self.leaf_paths.contains(&row.rel_path) && self.selection.is_selected(&row.rel_path)
            {
                totals.0 += count;
                totals.1 += row.size_bytes;
            } else {
                totals.2 += count;
                totals.3 += row.size_bytes;
            }
        }
        totals
    }

    /// Revalidate every component without following links at confirmation time.
    /// The carry operation performs its own authoritative validation again.
    pub(crate) fn selected_carry_paths(&self) -> Vec<PathBuf> {
        self.selection
            .resolve_selected_paths(&self.leaf_paths)
            .into_iter()
            .filter(|p| {
                self.rows
                    .iter()
                    .any(|r| r.rel_path == *p && !r.is_dir && !r.is_symlink)
                    && regular_leaf(&self.worktree_root, p)
            })
            .map(PathBuf::from)
            .collect()
    }

    pub(crate) fn visible_rows(&self) -> Vec<usize> {
        let filter = self.filter.to_lowercase();
        self.rows
            .iter()
            .enumerate()
            .filter(|(_, row)| {
                !self
                    .collapsed_dirs
                    .iter()
                    .any(|p| descendant(&row.rel_path, p))
                    && (filter.is_empty()
                        || row.rel_path.to_lowercase().contains(&filter)
                        || row.is_dir
                            && self.rows.iter().any(|child| {
                                descendant(&child.rel_path, &row.rel_path)
                                    && child.rel_path.to_lowercase().contains(&filter)
                            }))
            })
            .map(|(i, _)| i)
            .collect()
    }
}

fn basename(path: &str) -> String {
    path.rsplit('/').next().unwrap_or(path).into()
}
fn descendant(path: &str, parent: &str) -> bool {
    path.strip_prefix(parent)
        .is_some_and(|s| s.starts_with('/'))
}
fn regular_leaf(root: &Path, rel: &str) -> bool {
    let parts: Vec<_> = rel.split('/').collect();
    if rel.is_empty()
        || rel.contains('\\')
        || parts
            .iter()
            .any(|p| p.is_empty() || matches!(*p, "." | "..") || p.eq_ignore_ascii_case(".git"))
    {
        return false;
    }
    let mut path = root.to_path_buf();
    for (i, part) in parts.iter().enumerate() {
        path.push(part);
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            return false;
        };
        if meta.is_symlink()
            || if i + 1 == parts.len() {
                !meta.is_file()
            } else {
                !meta.is_dir()
            }
        {
            return false;
        }
    }
    true
}

pub(super) fn plural_files(n: usize) -> String {
    plural_files_for(n, UiLang::En)
}

pub(crate) fn plural_files_for(n: usize, lang: UiLang) -> String {
    match lang {
        UiLang::En => {
            if n == 1 {
                "1 file".into()
            } else {
                format!("{n} files")
            }
        }
        UiLang::Ru => {
            let m10 = n % 10;
            let m100 = n % 100;
            if m10 == 1 && m100 != 11 {
                format!("{n} файл")
            } else if (2..=4).contains(&m10) && !(12..=14).contains(&m100) {
                format!("{n} файла")
            } else {
                format!("{n} файлов")
            }
        }
    }
}
