#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::super::worktrees::merge_modal::{MergeModalModel, batch_summary, draw_rows};
use super::*;
use anyhow::{Context, Result, ensure};
use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{KeyCode as K, KeyEvent};
use vibe_wt::ops_merge::{MergeBatchItem, MergeBranchOptions, target_resolve};

pub(crate) struct BranchMergeModal {
    items: Vec<BranchMergeItem>,
    keep_branch: bool,
    error: Option<String>,
}
struct BranchMergeItem {
    source: String,
    where_label: String,
    target: String,
    oid: String,
    notice: Option<String>,
    checked_out: Option<MergeModalModel>,
}
pub(super) fn open_branch_merge(s: &mut BranchesState) -> BranchActionOutcome {
    let inspect = || -> Result<BranchMergeModal> {
        let inv = s.inventory.as_ref().context(
            s.lang
                .get()
                .tr("No branch inventory", "Список веток не загружен"),
        )?;
        let ids: Vec<_> = s.dual.marks.ids().into_iter().collect();
        let selected = s
            .selected_ref
            .as_ref()
            .context(s.lang.get().tr("No branch selected", "Ветка не выбрана"))?;
        let names = if ids.len() >= 2 { ids } else { vec![selected] };
        let repo = vibe_wt::RepoContext::discover(&s.repo_root)?;
        let env = vibe_wt::WtEnv::empty();
        let mut items = vec![];
        for id in names {
            let n = inv.nodes.iter().find(|n| &n.full_ref == id).context(
                s.lang
                    .get()
                    .tr("Marked branch disappeared", "Отмеченная ветка исчезла"),
            )?;
            ensure!(
                !n.is_remote,
                s.lang.get().tr(
                    "Remote-only branch cannot be merged locally",
                    "Для слияния нужна локальная ветка"
                )
            );
            let checked_out = if matches!(n.home, BranchHome::Active { .. }) {
                Some(MergeModalModel::inspect_single(
                    n.place_path.as_deref().context(
                        s.lang
                            .get()
                            .tr("Missing active place", "Нет активного места"),
                    )?,
                    &n.name,
                    &n.name,
                )?)
            } else {
                None
            };
            let (target, notice) = if let Some(m) = &checked_out {
                (m.selected_target().to_owned(), m.remote_notice.clone())
            } else {
                let preview = target_resolve::preview_merge_branch_readonly(
                    &s.repo_root,
                    &env,
                    &n.name,
                    None,
                )?;
                (
                    preview["target_branch"]
                        .as_str()
                        .context(s.lang.get().tr("Missing merge target", "Нет цели слияния"))?
                        .into(),
                    preview["remote_notice"].as_str().map(str::to_owned),
                )
            };
            ensure!(
                target != n.name,
                s.lang.get().tr(
                    "Source is the merge target",
                    "Источник совпадает с целью слияния"
                )
            );
            items.push(BranchMergeItem {
                source: n.name.clone(),
                where_label: n.where_label.clone(),
                oid: vibe_wt::branch_oid(&repo, &target)?,
                target,
                notice,
                checked_out,
            });
        }
        Ok(BranchMergeModal {
            items,
            keep_branch: false,
            error: None,
        })
    };
    match super::super::worktrees::merge_modal::inspect_readonly(inspect) {
        Ok(m) => {
            s.overlay = Some(BranchOverlay::Merge(Box::new(m)));
            BranchActionOutcome::Handled
        }
        Err(e) => BranchActionOutcome::Notice(e.to_string()),
    }
}
pub(super) fn handle_branch_merge(
    s: &mut BranchesState,
    mut m: Box<BranchMergeModal>,
    key: KeyEvent,
) -> BranchActionOutcome {
    use BranchActionOutcome::*;
    match key.code {
        K::Esc => return Handled,
        K::Tab => m.keep_branch = !m.keep_branch,
        K::Left | K::Right | K::Char('t') => {
            for item in &mut m.items {
                if let Some(model) = &mut item.checked_out {
                    match model.switch_target(key.code != K::Left) {
                        Ok(()) => {
                            item.target = model.selected_target().into();
                            item.oid = model.expected_target_oid.clone();
                        }
                        Err(e) => m.error = Some(e.to_string()),
                    }
                }
            }
        }
        K::Enter => {
            let result = execute(s, &m);
            s.refresh_from_repo(&s.repo_root.clone());
            return match result {
                Ok(Some(summary)) => Notice(summary),
                Ok(None) => RefreshAll,
                Err(e) => Notice(e.to_string()),
            };
        }
        _ => {}
    }
    s.overlay = Some(BranchOverlay::Merge(m));
    Handled
}
fn execute(s: &BranchesState, m: &BranchMergeModal) -> Result<Option<String>> {
    let env = vibe_wt::WtEnv::empty();
    let repo = vibe_wt::RepoContext::discover(&s.repo_root)?;
    for i in &m.items {
        ensure!(
            vibe_wt::branch_oid(&repo, &i.target)? == i.oid,
            s.lang.get().tr(
                "Merge target changed; review again",
                "Цель слияния изменилась, проверьте ещё раз"
            )
        );
    }
    if m.items.len() == 1 {
        let i = &m.items[0];
        vibe_wt::ops_merge::run_merge_branch(
            &s.repo_root,
            &env,
            &MergeBranchOptions {
                source_branch: i.source.clone(),
                target: Some(i.target.clone()),
                expected_target_oid: Some(i.oid.clone()),
                keep_branch: m.keep_branch,
                ..Default::default()
            },
        )?;
        Ok(None)
    } else {
        let items: Vec<_> = m
            .items
            .iter()
            .map(|i| MergeBatchItem {
                worktree_path: None,
                branch: Some(i.source.clone()),
                target: Some(i.target.clone()),
                rebase: false,
                squash: false,
                keep: m.keep_branch,
                carry_paths: vec![],
            })
            .collect();
        Ok(Some(batch_summary(&vibe_wt::ops_merge::run_merge_batch(
            &s.repo_root,
            &env,
            &items,
        )?)))
    }
}
pub(super) fn draw_branch_merge_modal(
    m: &BranchMergeModal,
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
    lang: UiLang,
) {
    let mut rows = vec![];
    if m.items.len() > 1 {
        rows.push(format!(
            "{}: {} ({})",
            lang.tr("Batch merge", "Групповое слияние"),
            m.items.len(),
            lang.tr(
                "marked branches, sequential, independent failures skipped",
                "отмеченных веток, по очереди, независимые ошибки пропускаются"
            )
        ));
    }
    for i in &m.items {
        rows.push(format!(
            "{}: {} ({})",
            lang.tr("from", "из"),
            i.source,
            localized_place(&i.where_label, lang)
        ));
        rows.push(format!("{}: {}", lang.tr("to", "в"), i.target));
        if let Some(model) = &i.checked_out {
            if model.target_options.len() > 1 {
                rows.push(model.target_row());
            }
            rows.push(model.target_impact_summary.clone());
        }
        if let Some(notice) = &i.notice {
            rows.push(notice.clone());
        }
    }
    rows.push(format!(
        "{}: ({}) {} / ({}) {}",
        lang.tr("After merge: branch", "Ветка после слияния"),
        if m.keep_branch { " " } else { "*" },
        lang.tr("delete", "удалить"),
        if m.keep_branch { "*" } else { " " },
        lang.tr("keep", "оставить")
    ));
    rows.push(
        lang.tr(
            "[< Merge branches >]   [ Cancel ]",
            "[< Слить ветки >]   [ Отмена ]",
        )
        .into(),
    );
    rows.push(
        lang.tr(
            "Left/Right: target · Tab: keep · Enter: merge · Esc: cancel",
            "Left/Right: цель · Tab: оставить · Enter: слить · Esc: отмена",
        )
        .into(),
    );
    if let Some(e) = &m.error {
        rows.push(e.clone());
    }
    for text in &mut rows {
        *text =
            crate::commands::tree::tui::ui::system::wrap::display(text, theme.tier()).into_owned();
    }
    draw_rows(rows, area, buf, theme);
}
