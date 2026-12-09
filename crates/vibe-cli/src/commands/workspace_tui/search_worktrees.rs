//! Read-only checkout projection shared by the palette, chrome and local package views.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-WORKTREES");
use super::{
    search_everywhere::{Category, Item, Target},
    worktree_identity::{ColorToken, resolve_worktree_identity},
    *,
};
use crate::commands::tree::tui::theme::worktree_color::WorktreeColorPolicy;
use ratatui_core::text::Span;
use std::{collections::BTreeMap, path::Path, sync::Arc};

#[derive(Clone, Debug)]
pub(super) struct Checkout {
    pub common: PathBuf,
    pub path: PathBuf,
    pub branch: String,
    pub slot: Option<u64>,
}
impl Checkout {
    pub fn intent(&self) -> NavIntent {
        NavIntent::FocusWorktree {
            common_dir: self.common.clone(),
            path: self.path.clone(),
        }
    }
    pub fn label(&self) -> String {
        let branch = if self.branch.is_empty() {
            "detached"
        } else {
            &self.branch
        };
        match self.slot {
            Some(n) => format!("{branch} #{n}"),
            None => branch.into(),
        }
    }
}
#[derive(Clone)]
pub(super) struct CheckoutIndex {
    roots: Arc<BTreeMap<PathBuf, Checkout>>,
    policy: WorktreeColorPolicy,
}
impl Default for CheckoutIndex {
    fn default() -> Self {
        Self {
            roots: Default::default(),
            policy: WorktreeColorPolicy {
                color_heuristic: true,
                monochrome_role: Default::default(),
            },
        }
    }
}
impl CheckoutIndex {
    pub fn collect(app: &WorkspaceApp) -> Self {
        let mut roots = BTreeMap::new();
        let common = app.worktrees.common_dir();
        for (path, meta) in app.dir_cache.iter() {
            let Some(dir) = &meta.git_common_dir else {
                continue;
            };
            if Some(dir) == common
                || !usable(path)
                || !usable(dir)
                || !(meta.is_primary_worktree
                    || meta.worktree_branch.is_some()
                    || meta.wt_slot.is_some()
                    || meta.family_id.is_some()
                    || meta.rainbow_slot.is_some())
            {
                continue;
            }
            roots.insert(
                path.clone(),
                Checkout {
                    common: dir.clone(),
                    path: path.clone(),
                    branch: repos::safe_text(meta.worktree_branch.as_deref().unwrap_or("")),
                    slot: meta.rainbow_slot.or(meta.wt_slot),
                },
            );
        }
        roots.extend(app.worktrees.checkouts().map(|row| (row.path.clone(), row)));
        Self {
            roots: Arc::new(roots),
            policy: app.color_policy,
        }
    }
    pub fn containing(&self, path: &Path) -> Option<&Checkout> {
        let (root, _) = resolve_worktree_identity(
            path,
            path.ancestors().filter_map(|p| {
                let c = self.roots.get(p)?;
                Some((
                    c.path.as_path(),
                    ColorToken {
                        slot: c.slot.unwrap_or_default(),
                        step: 0,
                    },
                ))
            }),
        )?;
        self.roots.get(root)
    }
    pub fn accent(&self, row: &Checkout, theme: &Theme) -> ratatui_core::style::Style {
        theme.worktree_accent(row.slot.unwrap_or_default(), 0, &self.policy)
    }
    pub fn marker(&self, path: &Path, theme: &Theme) -> Option<Span<'static>> {
        let row = self.containing(path)?;
        Some(Span::styled(
            format!("WT {} ", row.label()),
            self.accent(row, theme),
        ))
    }
    pub fn search_items(&self, app: &WorkspaceApp, items: &mut Vec<Item>) {
        items.extend(self.roots.values().map(|row| Item {
            category: Category::Worktree,
            title: row.label(),
            subtitle: display(&row.path),
            aliases: vec![display(&row.common), "worktree рабочее дерево".into()],
            target: Target::Worktree {
                common_dir: row.common.clone(),
                path: row.path.clone(),
            },
        }));
        items.extend(
            app.dir_cache
                .iter()
                .filter(|(path, _)| usable(path))
                .map(|(path, meta)| Item {
                    category: Category::Dir,
                    title: display(path.file_name().map(Path::new).unwrap_or(path)),
                    subtitle: display(path),
                    aliases: vec![
                        repos::safe_text(meta.vibe_coord.as_deref().unwrap_or("")),
                        "directory каталог".into(),
                    ],
                    target: Target::Dir { path: path.clone() },
                }),
        );
    }
}
impl WorkspaceApp {
    pub(super) fn update_checkout_index(&mut self) {
        self.checkouts = CheckoutIndex::collect(self);
        self.repos.checkouts = self.checkouts.clone();
        self.contrib.checkouts = self.checkouts.clone();
        self.omni.search.checkouts = self.checkouts.clone();
    }
}
fn usable(path: &Path) -> bool {
    path.is_absolute()
        && !path
            .components()
            .any(|c| c == std::path::Component::ParentDir)
}
fn display(path: &Path) -> String {
    repos::safe_text(&path.to_string_lossy())
}
