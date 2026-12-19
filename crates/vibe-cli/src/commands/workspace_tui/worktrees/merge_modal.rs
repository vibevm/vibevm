#![deny(unsafe_code)]
//! Read-only merge review shared by the Places and Branches panels.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::super::changes::plural_files;
use super::modal_ui::*;
use super::{actions::*, *};
use anyhow::{Context, ensure};

use std::path::Path;
use vibe_wt::{
    RepoContext,
    family::{FamilyStore, overlay_live_inventory},
    ops_merge::*,
};

pub(crate) fn inspect_readonly<T>(inspect: impl FnOnce() -> Result<T>) -> Result<T> {
    vibe_wt::git::audit::without_preview_writes(|| Ok(inspect()))?
}

#[derive(Clone, Debug)]
pub(crate) enum MergeTargetOption {
    PlaceParent(String),
    BranchParent(String),
}
#[derive(Clone, Debug)]
pub(crate) struct MergeModalModel {
    pub source_label: String,
    pub source_branch: String,
    pub source_path: PathBuf,
    pub target_options: Vec<MergeTargetOption>,
    pub selected_target_idx: usize,
    pub target_worktree_path: Option<PathBuf>,
    pub target_impact_summary: String,
    pub outside_git_count: usize,
    pub outside_git_preview: Vec<String>,
    pub carry_paths: Vec<PathBuf>,
    pub keep_worktree: bool,
    pub keep_reason: Option<String>,
    pub remote_notice: Option<String>,
    pub batch_items: Vec<MergeBatchItem>,
    pub expected_target_oid: String,
    batch_models: Vec<Self>,
}
impl MergeModalModel {
    pub(crate) fn inspect_single(path: &Path, branch: &str, label: &str) -> Result<Self> {
        inspect_readonly(|| Self::inspect_single_inner(path, branch, label))
    }
    fn inspect_single_inner(path: &Path, branch: &str, label: &str) -> Result<Self> {
        let repo = RepoContext::discover(path)?;
        let doc = overlay_live_inventory(&FamilyStore::new(&repo.git_common_dir))?;
        let choice = resolve_merge_target_choice(
            &repo,
            &doc,
            path,
            branch,
            None,
            &repo.default_branch_with_offline(true)?.branch,
        )?;
        let target_options = match choice {
            MergeTargetChoice::Resolved { target, .. } => {
                vec![MergeTargetOption::PlaceParent(target)]
            }
            MergeTargetChoice::Diverged {
                place_parent,
                branch_parent,
                ..
            } => vec![
                MergeTargetOption::PlaceParent(place_parent),
                MergeTargetOption::BranchParent(branch_parent),
            ],
        };
        let node = doc.nodes.values().find(|n| Path::new(&n.path) == path);
        let keep_reason = node
            .and_then(|n| {
                doc.nodes
                    .values()
                    .any(|c| c.parent_id.as_ref() == Some(&n.id))
                    .then(|| "has living children".into())
            })
            .or_else(|| {
                doc.places
                    .values()
                    .any(|p| p.git_id == "primary" && Path::new(&p.path) == path)
                    .then(|| "primary worktree".into())
            });
        let mut model = Self {
            source_label: label.into(),
            source_branch: branch.into(),
            source_path: path.into(),
            target_options,
            selected_target_idx: 0,
            target_worktree_path: None,
            target_impact_summary: String::new(),
            outside_git_count: 0,
            outside_git_preview: vec![],
            carry_paths: vec![],
            keep_worktree: keep_reason.is_some(),
            keep_reason,
            remote_notice: target_resolve::remote_still_exists_notice(&doc, branch),
            batch_items: vec![],
            expected_target_oid: String::new(),
            batch_models: vec![],
        };
        model.refresh_target()?;
        Ok(model)
    }
    pub(crate) fn selected_target(&self) -> &str {
        match &self.target_options[self.selected_target_idx] {
            MergeTargetOption::PlaceParent(s) | MergeTargetOption::BranchParent(s) => s,
        }
    }
    pub(crate) fn switch_target(&mut self, right: bool) -> Result<()> {
        inspect_readonly(|| self.switch_target_inner(right))
    }
    fn switch_target_inner(&mut self, right: bool) -> Result<()> {
        let mut next = self.clone();
        let count = next.target_options.len();
        next.selected_target_idx =
            (next.selected_target_idx + if right { 1 } else { count - 1 }) % count;
        next.refresh_target()?;
        // A carry selection belongs to the reviewed destination.
        next.carry_paths.clear();
        for model in &mut next.batch_models {
            model.switch_target(right)?;
        }
        for (item, model) in next.batch_items.iter_mut().zip(&next.batch_models) {
            item.target = Some(model.selected_target().into());
            item.carry_paths.clear();
        }
        *self = next;
        Ok(())
    }
    fn refresh_target(&mut self) -> Result<()> {
        let repo = RepoContext::discover(&self.source_path)?;
        self.expected_target_oid = vibe_wt::branch_oid(&repo, self.selected_target())?;
        self.target_worktree_path = repo
            .list_worktrees()?
            .into_iter()
            .find(|w| !w.is_prunable && w.branch.as_deref() == Some(self.selected_target()))
            .map(|w| w.path);
        let doc = overlay_live_inventory(&FamilyStore::new(&repo.git_common_dir))?;
        self.target_impact_summary = match &self.target_worktree_path {
            Some(path) => {
                let place = doc
                    .places
                    .values()
                    .find(|p| Path::new(&p.path) == path)
                    .context("Target worktree has no place record")?;
                format!(
                    "{} is open in {}; its files will be updated",
                    self.selected_target(),
                    place.id
                )
            }
            None => "Target branch is not open; its saved history will be updated".into(),
        };
        let entries = vibe_wt::git_client::diff_outside_git_against_target(
            &repo,
            &self.source_path,
            self.target_worktree_path.as_deref(),
        )?;
        self.outside_git_count = entries.len();
        self.outside_git_preview = entries.into_iter().take(3).map(|e| e.rel_path).collect();
        Ok(())
    }
    pub(super) fn inspect_batch(app: &WorkspaceApp, job: &mut WorktreeJobRequest) -> Result<Self> {
        inspect_readonly(|| Self::inspect_batch_inner(app, job))
    }
    fn inspect_batch_inner(app: &WorkspaceApp, job: &mut WorktreeJobRequest) -> Result<Self> {
        let w = &app.worktrees;
        let mut models = vec![];
        let mut marked: Vec<_> = w
            .model
            .nodes
            .iter()
            .filter(|n| w.dual.marks.ids().contains(&n.stable_id()))
            .collect();
        ensure!(
            marked.len() == w.dual.marks.ids().len(),
            "Marked checkout disappeared"
        );
        marked.sort_by(|a, b| a.key.path.cmp(&b.key.path));
        for n in marked {
            let t = WorktreeTargetRef::capture(&w.model, n)?;
            let branch = t
                .expected_branch
                .as_deref()
                .context("Marked checkout is detached")?;
            models.push(Self::inspect_single(
                &t.canonical_path,
                branch,
                &n.display_coordinate(),
            )?);
            job.batch_targets.push(t);
        }
        ensure!(models.len() >= 2, "Batch requires two marked checkouts");
        job.survivor = w
            .model
            .nodes
            .iter()
            .filter(|n| {
                !job.batch_targets
                    .iter()
                    .any(|t| n.key.path.starts_with(&t.canonical_path))
            })
            .find_map(|n| WorktreeTargetRef::capture(&w.model, n).ok());
        ensure!(
            job.survivor.is_some(),
            "No surviving checkout outside batch"
        );
        let mut model = models[0].clone();
        model.batch_items = models
            .iter()
            .map(|m| MergeBatchItem {
                worktree_path: Some(m.source_path.clone()),
                branch: None,
                target: Some(m.selected_target().into()),
                rebase: false,
                squash: false,
                keep: m.keep_worktree,
                carry_paths: vec![],
            })
            .collect();
        model.batch_models = models;
        model.apply(job);
        job.verify()?;
        Ok(model)
    }
    pub(super) fn apply(&self, job: &mut WorktreeJobRequest) {
        if self.batch_items.is_empty() {
            job.target.expected_target_oid = Some(self.expected_target_oid.clone());
            job.operation = Operation::Merge {
                target: self.selected_target().into(),
                keep: self.keep_worktree,
                carry_paths: self.carry_paths.clone(),
            };
        } else {
            for target in &mut job.batch_targets {
                if let Some(model) = self
                    .batch_models
                    .iter()
                    .find(|m| m.source_path == target.canonical_path)
                {
                    target.expected_target_oid = Some(model.expected_target_oid.clone());
                }
            }
            job.operation = Operation::MergeBatch(self.batch_items.clone());
        }
    }
    pub(super) fn toggle_keep(&mut self) {
        self.keep_worktree = !self.keep_worktree;
        for item in &mut self.batch_items {
            item.keep = self.keep_worktree;
        }
    }
    pub(crate) fn target_row(&self) -> String {
        self.target_row_lang(UiLang::En)
    }
    fn target_row_lang(&self, l: UiLang) -> String {
        self.target_options
            .iter()
            .enumerate()
            .map(|(i, o)| {
                let (kind, name) = match o {
                    MergeTargetOption::PlaceParent(s) => (
                        l.tr("parent of this worktree", "родитель рабочего дерева"),
                        s,
                    ),
                    MergeTargetOption::BranchParent(s) => {
                        (l.tr("parent of the branch", "родитель ветки"), s)
                    }
                };
                format!(
                    "({}) {name} — {kind}",
                    if i == self.selected_target_idx {
                        "*"
                    } else {
                        " "
                    }
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}
pub(crate) fn batch_summary(r: &MergeBatchReport) -> String {
    let merged = r.results.iter().filter(|r| r.outcome.is_ok()).count();
    format!(
        "Batch merge ({}): {} merged, {} failed: {}",
        r.group_id,
        merged,
        r.results.len() - merged,
        r.results
            .iter()
            .map(|r| format!(
                "{}: {}",
                r.label,
                match &r.outcome {
                    Ok(_) => "merged".into(),
                    Err(e) => e.clone(),
                }
            ))
            .collect::<Vec<_>>()
            .join("; ")
    )
}
pub(super) fn draw_merge_modal(
    m: &MergeModalModel,
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
    error: Option<&str>,
    l: UiLang,
) {
    let mut rows = vec![
        format!("{}: {}", l.tr("From", "Откуда"), m.source_label),
        format!("{}: {}", l.tr("Into", "Куда"), m.selected_target()),
    ];
    if m.target_options.len() > 1 {
        rows.push(
            l.tr(
                "The worktree and the branch have different parents",
                "У рабочего дерева и ветки разные родители",
            )
            .into(),
        );
        rows.extend(m.target_row_lang(l).lines().map(str::to_owned));
    }
    rows.push(match l {
        UiLang::Ru => {
            if let Some(path) = &m.target_worktree_path {
                format!("Файлы будут обновлены: {}", path.display())
            } else {
                "Целевая ветка не открыта, её история обновится".into()
            }
        }
        _ => m.target_impact_summary.clone(),
    });
    if m.batch_items.is_empty() {
        rows.push(format!(
            "{}: {}",
            l.tr("Outside Git", "Вне Git"),
            outside_git_row(
                l,
                m.outside_git_count,
                m.carry_paths.len(),
                m.keep_worktree || m.keep_reason.is_some(),
                true
            )
        ));
    } else {
        rows.push(format!(
            "{}: {} {}",
            l.tr("Batch merge", "Групповое слияние"),
            m.batch_items.len(),
            l.tr(
                "marked worktrees (sequential, independent failures skipped)",
                "отмеченных деревьев (по очереди, ошибки пропускаются)"
            )
        ));
        for item in &m.batch_items {
            if let Some(model) = m
                .batch_models
                .iter()
                .find(|model| item.worktree_path.as_ref() == Some(&model.source_path))
            {
                rows.push(format!(
                    "{} -> {}",
                    model.source_label,
                    item.target.as_deref().unwrap_or("default")
                ));
                rows.push(format!(
                    "{}: {}",
                    l.tr("Outside Git", "Вне Git"),
                    outside_git_row(
                        l,
                        model.outside_git_count,
                        item.carry_paths.len(),
                        item.keep || model.keep_reason.is_some(),
                        false
                    )
                ));
                rows.push(format!(
                    "{} {} {} · {} {}",
                    l.tr("After merge: branch", "После слияния: ветка"),
                    model.source_branch,
                    l.tr("deleted", "удаляется"),
                    l.tr("worktree", "дерево"),
                    if item.keep || model.keep_reason.is_some() {
                        l.tr("kept", "сохраняется")
                    } else {
                        l.tr("removed", "удаляется")
                    }
                ));
                if model.target_options.len() > 1 {
                    rows.extend(model.target_row_lang(l).lines().map(str::to_owned));
                }
            }
        }
    }
    if let Some(s) = &m.remote_notice {
        rows.push(s.clone());
    }
    if m.batch_items.is_empty() {
        let retained = m.keep_worktree || m.keep_reason.is_some();
        rows.push(format!(
            "{} {} {} · {} {}",
            l.tr("After merge: branch", "После слияния: ветка"),
            m.source_branch,
            l.tr("deleted", "удаляется"),
            l.tr("worktree", "дерево"),
            if retained {
                l.tr("kept", "сохраняется")
            } else {
                l.tr("removed", "удаляется")
            }
        ));
        if let Some(reason) = &m.keep_reason {
            rows.push(format!(
                "{}: {}",
                l.tr("Worktree kept", "Дерево сохраняется"),
                match reason.as_str() {
                    "primary worktree" => l.tr("primary worktree", "основное дерево"),
                    "has living children" => l.tr("has living children", "есть потомки"),
                    _ => reason,
                }
            ));
        }
    }
    let action = if m.batch_items.is_empty() {
        l.tr("Merge", "Слить ветки").into()
    } else {
        format!(
            "{} {} {}",
            l.tr("Merge", "Слить"),
            m.batch_items.len(),
            l.tr("items", "деревьев")
        )
    };
    let body = rows
        .iter()
        .map(|s| repos::safe_text(s))
        .collect::<Vec<_>>()
        .join("\n");
    let mut blocks = vec![ModalBlock::Paragraph(&body)];
    if let Some(e) = error {
        blocks.insert(0, ModalBlock::Warning(e));
    }
    let mut dialog = spec(
        l,
        ModalKind::Confirm,
        l.tr("Merge", "Слияние"),
        blocks,
        &action,
        true,
    );
    if m.target_options.len() > 1 {
        dialog
            .hint_entries
            .push(hint("←/→", l.tr("Target", "Цель")));
    }
    dialog
        .hint_entries
        .push(hint("Tab", l.tr("Keep worktree", "Сохранить дерево")));
    Modal::paint(area, &dialog, theme, buf);
}
fn outside_git_row(
    l: UiLang,
    count: usize,
    selected: usize,
    retained: bool,
    picker: bool,
) -> String {
    if l == UiLang::Ru {
        return format!(
            "Отличий: {count}, к переносу: {selected}; остальные {}{}",
            if retained {
                "останутся в исходном дереве"
            } else {
                "попадут в корзину"
            },
            if picker && count > 0 {
                " · c: выбрать файлы"
            } else {
                ""
            }
        );
    }
    let mut text = if selected == 0 {
        let fate = if retained {
            " (they stay in the source worktree)"
        } else {
            ", they go to trash with the worktree"
        };
        format!(
            "{} {}; none selected to carry{fate}",
            plural_files(count),
            if count == 1 { "differs" } else { "differ" }
        )
    } else {
        format!(
            "{selected} of {} selected to carry; the rest {}",
            plural_files(count),
            if retained {
                "stay in the source worktree"
            } else {
                "go to trash"
            }
        )
    };
    if picker && count > 0 {
        text.push_str(" · c: choose files");
    }
    text
}
pub(crate) fn draw_rows(rows: Vec<String>, area: Rect, buf: &mut Buffer, theme: &Theme) {
    let body = rows
        .iter()
        .filter(|s| !s.starts_with("[ ") || !s.contains("[ Cancel ]"))
        .map(|s| repos::safe_text(s))
        .collect::<Vec<_>>()
        .join("\n");
    let dialog = spec(
        UiLang::En,
        ModalKind::Confirm,
        "Merge",
        vec![ModalBlock::Paragraph(&body)],
        "Merge",
        true,
    );
    Modal::paint(area, &dialog, theme, buf);
}

#[cfg(test)]
#[path = "tests_w2c_modals.rs"]
mod tests_w2c_modals;
