#![deny(unsafe_code)]
//! Read-only snapshots are refreshed by events, never by rendering.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
pub(super) struct CachedPreview {
    pub key: SelectionKey,
    pub text: String,
    pub report: Option<vibe_wt::PlaceQuickPreview>,
    supplemental: Vec<String>,
}
impl CachedPreview {
    pub(super) fn draw_quick(&self, area: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang) {
        use ratatui_core::{text::Line, widgets::Widget};
        use ratatui_widgets::paragraph::{Paragraph, Wrap};
        if area.is_empty() {
            return;
        }
        let name = self
            .report
            .as_ref()
            .map(|p| p.branch.as_deref().unwrap_or(&p.place_label))
            .unwrap_or(lang.tr("Unavailable", "Недоступно"));
        use crate::commands::tree::tui::ui::system::{panel::Panel, wrap};
        let title = format!(
            "{} · {}",
            lang.tr("Quick preview", "Просмотр"),
            repos::safe_text(name)
        );
        let inner = Panel::paint(area, &title, false, theme, buf);
        if inner.is_empty() {
            return;
        }
        let mut lines = Vec::new();
        let plain = |s: String| {
            Line::styled(
                wrap::display(&repos::safe_text(&s), theme.tier()).into_owned(),
                theme.text(),
            )
        };
        if let Some(p) = &self.report {
            let branch = p
                .branch
                .as_deref()
                .unwrap_or(lang.tr("detached", "без ветки"));
            lines.push(plain(p.worktree_path.display().to_string()));
            if let Some(target) = &p.target_branch {
                lines.push(plain(format!(
                    "{}: {branch}  ·  {} {target}",
                    lang.tr("Branch", "Ветка"),
                    lang.tr("vs", "с")
                )));
                lines.push(plain(format!(
                    "{}: {}  ·  {}: {}  ·  {}: {} ({target})",
                    lang.tr("Dirty", "Изменено"),
                    p.dirty_count,
                    lang.tr("Ahead", "Впереди"),
                    p.ahead_of_target,
                    lang.tr("Behind", "Позади"),
                    p.behind_of_target
                )));
            } else {
                lines.push(plain(format!(
                    "{}: {branch} ({})",
                    lang.tr("Branch", "Ветка"),
                    lang.tr("primary", "основное")
                )));
                lines.push(plain(format!(
                    "{}: {}",
                    lang.tr("Dirty", "Изменено"),
                    p.dirty_count
                )));
            }
            lines.extend(self.supplemental.iter().cloned().map(plain));
            lines.push(Line::default());
            lines.push(Line::styled(
                lang.tr("Recent commits", "Последние коммиты"),
                theme.panel_title(false),
            ));
            for c in &p.recent_commits {
                lines.push(plain(format!("  {} {}", c.short_oid, c.subject)));
            }
            lines.push(Line::default());
            let stat = p
                .diffstat_summary
                .as_deref()
                .filter(|s| !s.trim().is_empty());
            let heading = match (&p.target_branch, stat) {
                (Some(t), Some(_)) => {
                    format!("{} {t}", lang.tr("Changes vs", "Изменения относительно"))
                }
                (Some(t), None) => {
                    format!(
                        "{} {t}",
                        lang.tr("No committed changes vs", "Нет отличий от")
                    )
                }
                _ => lang.tr("Working tree", "Рабочее дерево").into(),
            };
            lines.push(Line::styled(
                repos::safe_text(&heading),
                theme.panel_title(false),
            ));
            if let Some(stat) = stat {
                lines.extend(stat.lines().map(|s| plain(format!("  {s}"))));
            }
        } else {
            lines.extend(
                self.text
                    .lines()
                    .filter(|s| !s.ends_with(": vwt relocate"))
                    .map(|s| plain(s.into())),
            );
        }
        Paragraph::new(lines).wrap(Wrap { trim: false }).render(
            Rect::new(
                inner.x,
                inner.y,
                inner.width,
                inner.height.saturating_sub(1),
            ),
            buf,
        );
        buf.set_stringn(
            inner.x,
            inner.bottom() - 1,
            lang.tr("Space / Esc: close", "Space / Esc: закрыть"),
            inner.width as usize,
            theme.dim(),
        );
    }
}
impl WorkspaceApp {
    pub(super) fn refresh_place_preview(&mut self) {
        let Some(key) = self.worktrees.selected.clone() else {
            self.worktrees.preview_cache = None;
            return;
        };
        let result =
            vibe_wt::inspect_place_quick_preview(&key.path, &vibe_wt::WtEnv::empty(), None);
        let l = self.lang;
        let relocation = l.tr("Physical relocation", "Перемещение");
        let (text, report) = match result {
            Ok(p) => (
                format!(
                    "{}\n{}\n{}: {}\n{}: {}  {}: {}  {}: {}\n{}\n{}\n{relocation}: vwt relocate",
                    p.place_label,
                    p.worktree_path.display(),
                    l.tr("Branch", "Ветка"),
                    p.branch.as_deref().unwrap_or(l.tr("detached", "без ветки")),
                    l.tr("Dirty", "Изменено"),
                    p.dirty_count,
                    l.tr("Ahead", "Впереди"),
                    p.ahead_of_target,
                    l.tr("Behind", "Позади"),
                    p.behind_of_target,
                    p.recent_commits
                        .iter()
                        .map(|c| format!("{} {}", c.short_oid, c.subject))
                        .collect::<Vec<_>>()
                        .join("\n"),
                    p.diffstat_summary.as_deref().unwrap_or("")
                ),
                Some(p),
            ),
            Err(e) => (format!("{e}\n{relocation}: vwt relocate"), None),
        };
        let supplemental = report
            .as_ref()
            .map(|p| self.worktrees.sidebar.preview_lines(p, l))
            .unwrap_or_default();
        self.worktrees.preview_cache = Some(CachedPreview {
            supplemental,
            key,
            text: text
                .lines()
                .map(repos::safe_text)
                .collect::<Vec<_>>()
                .join("\n"),
            report,
        });
    }
    pub(super) fn remove_clean_leaf(&mut self) -> Control<AppEvent> {
        if self
            .worktrees
            .cursor()
            .is_some_and(|i| !self.worktrees.model.nodes[i].children.is_empty())
        {
            self.worktree_notice(
                &self
                    .lang
                    .tr(
                        "Clean leaf only: worktree has children; use F8",
                        "Только чистый лист: есть дочерние деревья; используйте F8",
                    )
                    .replace("F8", &self.worktrees.shortcut("remove", "F8")),
            );
            return Control::Changed;
        }
        let clean = self.worktrees.selected.as_ref().is_some_and(|k| {
            vibe_wt::classify_clean_leaf_place(&k.path, &vibe_wt::WtEnv::empty(), None)
                .is_ok_and(|v| v == vibe_wt::CleanLeafVerdict::CleanLeaf)
        });
        self.refresh_place_preview();
        let report = self
            .worktrees
            .preview_cache
            .as_ref()
            .and_then(|c| c.report.as_ref());
        if clean
            && report.is_some_and(|p| p.integrated && p.ahead_of_target == 0 && p.dirty_count == 0)
        {
            match self.lifecycle_request(actions::WorktreeCommand::Remove) {
                Ok(job) => {
                    self.worktree_notice(&format!(
                        "Move to trash; {} undo",
                        self.worktrees.shortcut("undo", "Ctrl+Z")
                    ));
                    return self.submit(PendingAction::Worktree(Box::new(job)));
                }
                Err(e) => self.worktree_notice(&e.to_string()),
            }
        } else {
            let reason = if report.is_some_and(|p| p.dirty_count > 0) {
                self.lang.tr(
                    "Clean leaf only: worktree has changes; use F8",
                    "Только чистый лист: в рабочем дереве есть изменения; используйте F8",
                )
            } else {
                self.lang.tr(
                    "Cannot verify a clean, merged leaf; use F8",
                    "Не удалось подтвердить чистый слитый лист; используйте F8",
                )
            };
            self.worktree_notice(&reason.replace("F8", &self.worktrees.shortcut("remove", "F8")));
        }
        Control::Changed
    }
    pub(super) fn preview_undo(&mut self) {
        let cwd = self
            .worktrees
            .selected
            .as_ref()
            .map_or_else(|| self.root.clone(), |k| k.path.clone());
        match vibe_wt::run_undo(
            &cwd,
            &vibe_wt::WtEnv::empty(),
            &vibe_wt::UndoOptions {
                dry_run: true,
                ..Default::default()
            },
        ) {
            Ok(report) => {
                self.worktrees.overlay = Some(modals::WorktreeOverlay::Undo {
                    cwd,
                    op_id: report.op_id,
                    summary: report.summary,
                    state: Default::default(),
                })
            }
            Err(e) => self.worktree_notice(&e.to_string()),
        }
    }
}
