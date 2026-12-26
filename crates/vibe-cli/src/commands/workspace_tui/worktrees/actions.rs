#![deny(unsafe_code)]
//! Capture a command against the displayed inventory, never against a row ordinal.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-WORKTREES");
use super::*;
use anyhow::{Context, ensure};
use std::{path::Path, sync::Arc};
use vibe_wt::{
    RepoContext,
    family::{FamilyDocument, FamilyStore},
};

#[derive(Clone, Copy)]
pub(super) enum WorktreeCommand {
    Create,
    Merge,
    Remove,
    Sleep,
    Wake,
}
impl WorktreeCommand {
    pub(super) fn from_key(key: K) -> Option<Self> {
        Some(match key {
            K::Char('n' | 'т') => Self::Create,
            K::Char('m' | 'ь') => Self::Merge,
            K::Char('s') => Self::Sleep,
            K::Char('u') => Self::Wake,
            K::F(8) => Self::Remove,
            _ => return None,
        })
    }
}
#[derive(Clone)]
pub(super) struct WorktreeTargetRef {
    pub common_dir: PathBuf,
    pub canonical_path: PathBuf,
    pub family_id: Option<String>,
    pub expected_branch: Option<String>,
    pub expected_parent: Option<String>,
    pub expected_target_oid: Option<String>,
    pub is_detached: bool,
    head: Option<String>,
    // The retained handle also prevents inode reuse while a dialog/job is outstanding.
    pin: Arc<vibe_safefs::Project>,
}
impl WorktreeTargetRef {
    pub(super) fn capture(model: &WorktreeModel, node: &inventory::Node) -> Result<Self> {
        Ok(Self {
            common_dir: node.key.common.clone().context("No repository identity")?,
            canonical_path: node.key.path.clone(),
            family_id: node.key.family_id.clone(),
            expected_branch: node.branch.clone(),
            expected_parent: node
                .parent
                .and_then(|i| model.nodes[i].key.family_id.clone()),
            expected_target_oid: None,
            is_detached: node.detached,
            head: node.head.clone(),
            pin: node
                .pin
                .clone()
                .context("Checkout identity unavailable; refresh inventory")?,
        })
    }
    pub(super) fn verify_checkout(
        &self,
        rows: &[vibe_wt::WorktreeInfo],
        check_head: bool,
    ) -> Result<()> {
        let row = rows
            .iter()
            .find(|r| r.path == self.canonical_path && !r.is_prunable && !r.is_bare)
            .context("Checkout no longer registered")?;
        ensure!(
            row.branch == self.expected_branch
                && row.is_detached == self.is_detached
                && (!check_head
                    || row.head.as_ref().filter(|v| !v.bytes().all(|b| b == b'0'))
                        == self.head.as_ref())
                && vibe_safefs::Project::open(&row.path)?.root_identity()?
                    == self.pin.root_identity()?,
            "Checkout changed since inventory; refresh and review"
        );
        Ok(())
    }
    fn verify_family(&self, doc: &FamilyDocument) -> Result<()> {
        let path = vibe_wt::strip_verbatim_prefix(&self.canonical_path);
        let mut matches = doc.nodes.values().filter(|n| Path::new(&n.path) == path);
        let node = matches.next();
        ensure!(
            matches.next().is_none()
                && node.map(|n| &n.id) == self.family_id.as_ref()
                && node.and_then(|n| n.parent_id.as_ref()) == self.expected_parent.as_ref()
                && node.is_none_or(|n| n.branch == self.expected_branch),
            "Family identity, branch or parent changed; refresh and review"
        );
        Ok(())
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Removal {
    Leaf,
    Reparent,
    Recursive,
}
#[derive(Clone)]
pub(super) enum Operation {
    Create {
        branch: String,
        child: bool,
        no_stash: bool,
    },
    Merge {
        target: String,
        keep: bool,
        carry_paths: Vec<PathBuf>,
    },
    MergeBatch(Vec<vibe_wt::ops_merge::MergeBatchItem>),
    Sleep,
    Wake,
    Remove(Removal),
    PurgeNow,
}
#[derive(Clone)]
pub(in crate::commands::workspace_tui) struct WorktreeJobRequest {
    pub(super) target: WorktreeTargetRef,
    pub(super) operation: Operation,
    pub(super) descendants: Vec<WorktreeTargetRef>,
    pub(super) batch_targets: Vec<WorktreeTargetRef>,
    pub(super) survivor: Option<WorktreeTargetRef>,
    parent: Option<WorktreeTargetRef>,
}
impl WorktreeJobRequest {
    pub(super) fn verify(&self) -> Result<RepoContext> {
        let t = &self.target;
        let repo = RepoContext::discover(&t.canonical_path)?;
        ensure!(
            repo.git_common_dir.canonicalize()? == t.common_dir,
            "Repository changed"
        );
        let rows = repo.list_worktrees()?;
        let doc = FamilyStore::new(&t.common_dir).read()?;
        ensure!(
            doc.pending.is_empty(),
            "Family operation pending; inspect before retrying"
        );
        t.verify_checkout(&rows, true)?;
        t.verify_family(&doc)?;
        for target in &self.batch_targets {
            ensure!(
                target.common_dir == t.common_dir,
                "Batch repository changed"
            );
            target.verify_checkout(&rows, true)?;
            target.verify_family(&doc)?;
        }
        if matches!(self.operation, Operation::MergeBatch(_)) {
            let survivor = self.survivor.as_ref().context("No batch survivor")?;
            survivor.verify_checkout(&rows, false)?;
            survivor.verify_family(&doc)?;
            ensure!(
                !self
                    .batch_targets
                    .iter()
                    .any(|t| survivor.canonical_path.starts_with(&t.canonical_path)),
                "Batch survivor is a victim"
            );
        }
        if let Some(parent) = &self.parent {
            parent.verify_checkout(&rows, false)?;
            parent.verify_family(&doc)?;
        }
        if !matches!(self.operation, Operation::Create { .. }) {
            let mut ids = std::collections::BTreeSet::new();
            let mut todo: Vec<_> = t.family_id.iter().collect();
            while let Some(p) = todo.pop() {
                for n in doc
                    .nodes
                    .values()
                    .filter(|n| n.parent_id.as_ref() == Some(p))
                {
                    ensure!(ids.insert(&n.id), "Family cycle");
                    todo.push(&n.id);
                }
            }
            ensure!(
                ids.len() == self.descendants.len(),
                "Subtree changed or incompletely registered"
            );
            for d in &self.descendants {
                ensure!(
                    d.family_id.as_ref().is_some_and(|id| ids.contains(id)),
                    "Subtree changed"
                );
                d.verify_checkout(&rows, true)?;
                d.verify_family(&doc)?;
            }
        }
        Ok(repo)
    }
    pub(super) fn merge_target(&self, repo: &RepoContext) -> Result<String> {
        Ok(match &self.parent {
            Some(p) => p.expected_branch.clone().context("Parent is detached")?,
            None => repo.default_branch_with_offline(true)?.branch,
        })
    }
}
impl WorkspaceApp {
    pub(super) fn lifecycle_request(&self, cmd: WorktreeCommand) -> Result<WorktreeJobRequest> {
        let w = &self.worktrees;
        ensure!(
            w.model.warning.is_none(),
            "Family topology unavailable; refresh inventory"
        );
        let node = w
            .model
            .nodes
            .iter()
            .find(|n| {
                if matches!(cmd, WorktreeCommand::Merge) && w.dual.marks.ids().len() >= 2 {
                    w.dual.marks.ids().contains(&n.stable_id())
                } else {
                    Some(&n.key) == w.selected.as_ref()
                }
            })
            .context("No live highlighted checkout")?;
        let capture = |n: &inventory::Node| WorktreeTargetRef::capture(&w.model, n);
        let target = capture(node)?;
        let parent = node
            .parent
            .map(|i| capture(&w.model.nodes[i]))
            .transpose()?;
        let survivor = parent.clone().or_else(|| {
            w.model
                .nodes
                .iter()
                .find(|n| n.primary && n.key != node.key)
                .and_then(|n| capture(n).ok())
        });
        let mut todo = node.children.clone();
        let mut descendants = Vec::new();
        while let Some(i) = todo.pop() {
            let n = &w.model.nodes[i];
            descendants.push(capture(n)?);
            todo.extend(&n.children);
        }
        let operation = match cmd {
            WorktreeCommand::Create => Operation::Create {
                branch: {
                    let root = &node.key.path;
                    let name = RepoContext::discover(root)
                        .and_then(|repo| repo.git_checked(root, &["config", "--get", "user.name"]))
                        .unwrap_or_default();
                    let prefix = w
                        .sidebar
                        .git
                        .branch_prefix(name.trim(), cfg!(windows))
                        .map_err(|e| anyhow::anyhow!("Invalid branch prefix: {e:?}"))?;
                    if prefix.is_empty() {
                        String::new()
                    } else {
                        format!("{prefix}/")
                    }
                },
                child: true,
                no_stash: false,
            },
            WorktreeCommand::Merge => Operation::Merge {
                target: String::new(),
                keep: true,
                carry_paths: vec![],
            },
            WorktreeCommand::Sleep => Operation::Sleep,
            WorktreeCommand::Wake => Operation::Wake,
            WorktreeCommand::Remove => Operation::Remove(Removal::Leaf),
        };
        let mut req = WorktreeJobRequest {
            target,
            operation,
            descendants,
            batch_targets: vec![],
            survivor,
            parent,
        };
        let repo = req.verify()?;
        if matches!(cmd, WorktreeCommand::Merge) && w.dual.marks.ids().len() < 2 {
            ensure!(
                !req.target.is_detached && req.target.expected_branch.is_some(),
                "Cannot merge detached checkout"
            );
            let target = req.merge_target(&repo)?;
            ensure!(
                Some(&target) != req.target.expected_branch.as_ref(),
                "Source is the merge target"
            );
            req.target.expected_target_oid = Some(vibe_wt::branch_oid(&repo, &target)?);
            req.operation = Operation::Merge {
                target,
                keep: true,
                carry_paths: vec![],
            };
        }
        Ok(req)
    }
}

struct WorktreeKeyHint {
    keys: &'static str,
    en: &'static str,
    ru: &'static str,
}
const BROWSE_KEYBAR: &[WorktreeKeyHint] = &[
    WorktreeKeyHint {
        keys: "^N/n",
        en: "New",
        ru: "Новое",
    },
    WorktreeKeyHint {
        keys: "m",
        en: "Merge",
        ru: "Слить",
    },
    WorktreeKeyHint {
        keys: "F8",
        en: "Remove",
        ru: "Удалить",
    },
    WorktreeKeyHint {
        keys: "d",
        en: "Remove clean leaf",
        ru: "Удалить чистый лист",
    },
    WorktreeKeyHint {
        keys: "a",
        en: "Agent",
        ru: "Агент",
    },
    WorktreeKeyHint {
        keys: "p",
        en: "Inspect",
        ru: "Просмотр",
    },
];
const SELECTOR_KEYBAR: &[WorktreeKeyHint] = &[
    WorktreeKeyHint {
        keys: "Enter",
        en: "Choose",
        ru: "Выбрать",
    },
    WorktreeKeyHint {
        keys: "^N/n",
        en: "New",
        ru: "Новое",
    },
    WorktreeKeyHint {
        keys: "p",
        en: "Inspect",
        ru: "Просмотр",
    },
    WorktreeKeyHint {
        keys: "→",
        en: "Drill",
        ru: "Глубже",
    },
];
pub(in crate::commands::workspace_tui) fn format_keybar(
    selector: bool,
    lang: UiLang,
    ascii: bool,
    w: &Worktrees,
) -> String {
    let sep = if ascii { " | " } else { " · " };
    key_hints(selector, lang, w)
        .into_iter()
        .map(|(key, label)| format!("{key}: {label}"))
        .collect::<Vec<_>>()
        .join(sep)
}
pub(super) fn key_hints(
    selector: bool,
    lang: UiLang,
    w: &Worktrees,
) -> Vec<(String, &'static str)> {
    let items = if selector {
        SELECTOR_KEYBAR
    } else {
        BROWSE_KEYBAR
    };
    items
        .iter()
        .map(|h| {
            (
                w.shortcut(
                    match h.keys {
                        "^N/n" => "create",
                        "m" => "merge",
                        "F8" => "remove",
                        "d" => "remove.clean",
                        "a" => "agent",
                        "p" => "project",
                        "Enter" => "enter",
                        _ => "right",
                    },
                    h.keys,
                ),
                lang.tr(h.en, h.ru),
            )
        })
        .collect()
}
