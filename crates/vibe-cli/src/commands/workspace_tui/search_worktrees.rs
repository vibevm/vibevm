#![deny(unsafe_code)]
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
    pub family_id: Option<String>,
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
    place_labels: Arc<BTreeMap<PathBuf, String>>,
    policy: WorktreeColorPolicy,
}
impl Default for CheckoutIndex {
    fn default() -> Self {
        Self {
            roots: Default::default(),
            place_labels: Default::default(),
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
        let common = app.worktrees.common_dir().map(|p| normalize(p));
        for (_, meta) in app.dir_cache.iter() {
            if let Some(row) = Checkout::cached(meta)
                && Some(&row.common) != common.as_ref()
            {
                roots.insert(row.path.clone(), row);
            }
        }
        roots.extend(app.worktrees.checkouts().map(|row| (row.path.clone(), row)));
        Self {
            roots: Arc::new(roots),
            place_labels: Arc::new(app.worktrees.place_labels().collect::<BTreeMap<_, _>>()),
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
    pub(super) fn set_place_label(&mut self, path: PathBuf, label: String) {
        Arc::make_mut(&mut self.place_labels).insert(path, label);
    }
    pub(super) fn place_display_label(&self, row: &Checkout) -> String {
        self.place_labels
            .get(&row.path)
            .map(|s| repos::safe_text(s))
            .unwrap_or_else(|| {
                repos::safe_text(&row.path.file_name().unwrap_or_default().to_string_lossy())
            })
    }
    #[cfg(test)]
    pub fn accent(&self, row: &Checkout, theme: &Theme) -> ratatui_core::style::Style {
        self.marker_style(row, theme)
    }
    fn marker_style(&self, row: &Checkout, theme: &Theme) -> ratatui_core::style::Style {
        theme.worktree_accent(row.slot.unwrap_or_default(), 0, &self.policy)
    }
    pub fn marker(&self, path: &Path, theme: &Theme) -> Option<Span<'static>> {
        let row = self.containing(path)?;
        Some(Span::styled(
            format!("WT {} ", row.label()),
            self.marker_style(row, theme),
        ))
    }
}
use super::tui_store::dir_meta_cache::DirMeta;

pub(super) fn normalize(path: &Path) -> PathBuf {
    vibe_wt::strip_verbatim_prefix(path).components().collect()
}
impl Checkout {
    pub(super) fn cached(meta: &DirMeta) -> Option<Self> {
        let common = meta.git_common_dir.as_ref()?;
        if !usable(&meta.path)
            || !usable(common)
            || !(meta.is_primary_worktree
                || meta.worktree_branch.is_some()
                || meta.wt_slot.is_some()
                || meta.family_id.is_some()
                || meta.rainbow_slot.is_some())
        {
            return None;
        }
        Some(Self {
            common: normalize(common),
            path: normalize(&meta.path),
            branch: repos::safe_text(meta.worktree_branch.as_deref().unwrap_or("")),
            slot: meta.rainbow_slot.or(meta.wt_slot),
            family_id: meta.family_id.clone(),
        })
    }
    pub(super) fn item(&self) -> Item {
        Item {
            category: Category::Worktree,
            title: self.label(),
            subtitle: display(&self.path),
            aliases: vec![
                display(&self.common),
                "worktree рабочее дерево".into(),
                repos::safe_text(self.family_id.as_deref().unwrap_or("")),
            ],
            target: Target::Worktree {
                common_dir: self.common.clone(),
                path: self.path.clone(),
            },
        }
    }
}
pub(super) fn dir_item(meta: &DirMeta) -> Item {
    let path = normalize(&meta.path);
    Item {
        category: Category::Dir,
        title: display(path.file_name().map(Path::new).unwrap_or(&path)),
        subtitle: display(&path),
        aliases: vec![
            repos::safe_text(meta.vibe_coord.as_deref().unwrap_or("")),
            "directory каталог".into(),
        ],
        target: Target::Dir { path },
    }
}
impl WorkspaceApp {
    pub(super) fn update_checkout_index(&mut self) {
        self.inventory_gen = self.inventory_gen.wrapping_add(1);
        self.checkouts = CheckoutIndex::collect(self);
        self.repos.checkouts = self.checkouts.clone();
        self.contrib.checkouts = self.checkouts.clone();
        self.omni.search.checkouts = self.checkouts.clone();
        self.refresh_header_coords();
    }
}
pub(super) fn usable(path: &Path) -> bool {
    path.is_absolute()
        && !path
            .components()
            .any(|c| c == std::path::Component::ParentDir)
}
fn display(path: &Path) -> String {
    repos::safe_text(&path.to_string_lossy())
}
