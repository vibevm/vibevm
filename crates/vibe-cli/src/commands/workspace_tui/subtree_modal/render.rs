specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use crate::commands::{tree::tui::theme::Theme, workspace_tui::repos::safe_text};
use ratatui_core::{buffer::Buffer, layout::Rect, text::Line, widgets::Widget};
use ratatui_widgets::{
    block::Block,
    clear::Clear,
    paragraph::{Paragraph, Wrap},
};

impl SubtreeModalState {
    pub(crate) fn draw(&self, area: Rect, buf: &mut Buffer, theme: &Theme) {
        let verb = if self.kind == SubtreeModalKind::Copy {
            "Copy"
        } else {
            "Move"
        };
        let mut rows = vec![
            Line::raw(format!(
                "From: {} ({})",
                safe_text(&self.source_label),
                if self.by_place {
                    "worktree subtree"
                } else {
                    "branch subtree"
                }
            )),
            Line::raw(format!("Path: {}", safe_text(&self.source_path_crumb))),
            Line::raw(format!(
                "{} places · {} branches · {} commits",
                self.place_count, self.branch_count, self.commit_count
            )),
        ];
        let focused = self.fields()[self.focus % self.fields().len()];
        for field in self.fields() {
            let check = |value| if value { "[x]" } else { "[ ]" };
            let label = match field {
                Field::Destination => format!(
                    "Into: {}",
                    self.destinations
                        .get(self.dest_idx)
                        .map(|s| safe_text(s))
                        .unwrap_or_else(|| "No destinations".into())
                ),
                Field::Strategy => {
                    for (strategy, label) in [
                        (SubtreeModalStrategy::AsIs, "1: As is"),
                        (SubtreeModalStrategy::Accumulate, "2: Accumulate"),
                        (
                            SubtreeModalStrategy::OwnWorkWave6,
                            "Own work · coming in Wave 6",
                        ),
                    ] {
                        let style = if strategy == SubtreeModalStrategy::OwnWorkWave6 {
                            theme.dim()
                        } else if focused == *field {
                            theme.accent()
                        } else {
                            theme.text()
                        };
                        rows.push(Line::styled(
                            format!(
                                "  ({}) {label}",
                                if self.strategy == strategy { "*" } else { " " }
                            ),
                            style,
                        ));
                    }
                    continue;
                }
                Field::NameTemplate => format!("Name template: {}", safe_text(&self.name_template)),
                Field::CreateWorktrees => {
                    format!("{} Create worktrees", check(self.create_worktrees))
                }
                Field::WithUncommitted => format!(
                    "{} Include uncommitted changes",
                    check(self.with_uncommitted)
                ),
                Field::AllLivingBranches => {
                    format!("{} All living branches", check(self.all_living_branches))
                }
                Field::RunHooks => format!("{} Run hooks", check(self.run_hooks)),
                Field::DescendantsTogether => format!(
                    "{} Move descendants together",
                    check(self.descendants_together)
                ),
                Field::ExternalDependents => format!(
                    "{} Include external dependents",
                    check(self.include_external_dependents)
                ),
            };
            rows.push(Line::styled(
                format!("{} {label}", if focused == *field { ">" } else { " " }),
                if focused == *field {
                    theme.accent()
                } else {
                    theme.text()
                },
            ));
        }
        rows.push(Line::styled(self.preview(), theme.text()));
        if self.strategy == SubtreeModalStrategy::Accumulate && self.drops_signatures {
            rows.push(Line::styled(
                "Rewritten commits lose their signatures",
                theme.warning(),
            ));
        }
        for (label, notices) in [
            ("External dependents", &self.external_dependents),
            ("External merges", &self.external_merges),
            ("Remote", &self.remote_notices),
        ] {
            for notice in notices {
                rows.push(Line::styled(
                    format!("{label}: {}", safe_text(notice)),
                    theme.warning(),
                ));
            }
        }
        if let Some(reason) = self.cannot_confirm() {
            rows.push(Line::styled(
                format!("Cannot {}: {}", verb.to_lowercase(), safe_text(reason)),
                theme.warning(),
            ));
        }
        rows.push(Line::styled(
            format!("[ {verb} subtree ]   [ Cancel ]"),
            if self.cannot_confirm().is_some() {
                theme.dim()
            } else {
                theme.accent()
            },
        ));
        rows.push(Line::styled(
            "Tab: field · ←/→: choice · Space: toggle · Enter: confirm · Esc: cancel",
            theme.dim(),
        ));
        let width = area.width.min(120);
        let content_width = usize::from(width.saturating_sub(2)).max(1);
        let height = (rows
            .iter()
            .map(|l| l.width().max(1).div_ceil(content_width))
            .sum::<usize>()
            + 2)
        .min(usize::from(area.height)) as u16;
        let modal = Rect::new(
            area.x + (area.width - width) / 2,
            area.y + (area.height - height) / 2,
            width,
            height,
        );
        Clear.render(modal, buf);
        Paragraph::new(rows)
            .wrap(Wrap { trim: false })
            .style(theme.panel())
            .block(
                Block::bordered()
                    .title(format!(" {verb} subtree "))
                    .border_style(theme.border()),
            )
            .render(modal, buf);
    }
}
