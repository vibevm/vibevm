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
        let width = area.width.min(120);
        let content_width = usize::from(width.saturating_sub(2)).max(1);
        let mut rows = vec![
            Line::raw(format!("From: {}", safe_text(&self.source_label))),
            Line::raw(if self.by_place {
                "Scope: this worktree and its child worktrees"
            } else {
                "Scope: this branch and its descendant branches"
            }),
            Line::raw(format!(
                "{} · {} · {}",
                counted(self.place_count, "place", "places"),
                counted(self.branch_count, "branch", "branches"),
                counted(self.commit_count, "commit", "commits")
            )),
        ];
        let focused = self.fields()[self.focus % self.fields().len()];
        for field in self.fields() {
            if matches!(field, Field::NameTemplate | Field::DescendantsTogether) {
                rows.push(Line::styled("Options:", theme.dim()));
            }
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
                        (SubtreeModalStrategy::OwnWork, "3: Own work"),
                    ] {
                        let style = if focused == *field {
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
                        for line in explanation_lines(
                            &safe_text(&self.strategy_explanation(strategy)),
                            content_width,
                        ) {
                            rows.push(Line::styled(
                                line,
                                if self.strategy == strategy {
                                    theme.text()
                                } else {
                                    theme.dim()
                                },
                            ));
                        }
                    }
                    continue;
                }
                Field::NameTemplate => {
                    let mut preview = self
                        .sample_branch_names
                        .iter()
                        .take(2)
                        .map(|name| safe_text(&self.name_template.replace("{name}", name)))
                        .collect::<Vec<_>>()
                        .join(", ");
                    if self.sample_branch_names.len() > 2 {
                        preview.push_str(", …");
                    }
                    format!(
                        "Name template: {} → {preview}",
                        safe_text(&self.name_template)
                    )
                }
                Field::CreateWorktrees => {
                    format!("{} Create worktrees", check(self.create_worktrees))
                }
                Field::WithUncommitted => format!(
                    "{} Include uncommitted changes",
                    check(self.with_uncommitted)
                ),
                Field::AllLivingBranches => {
                    format!(
                        "{} Include branches not open in any worktree",
                        check(self.all_living_branches)
                    )
                }
                Field::CatchUp => {
                    format!(
                        "{} Catch up on target — replay onto latest commits of the target",
                        check(self.catch_up)
                    )
                }
                Field::RunHooks => format!("{} Run hooks", check(self.run_hooks)),
                Field::DescendantsTogether => format!(
                    "{} Move descendants together",
                    check(self.descendants_together)
                ),
                Field::ExternalDependents => format!(
                    "{} Include external dependents — also move branches branched off this subtree",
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
        if self.drops_signatures
            && matches!(
                self.strategy,
                SubtreeModalStrategy::Accumulate | SubtreeModalStrategy::OwnWork
            )
        {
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
        let height = (rows
            .iter()
            .map(|l| wrapped_height(l, content_width))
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

// Account for word wrapping, including indentation and long unbroken names.
// Keeping trailing whitespace in each word makes this a conservative estimate.
fn wrapped_height(line: &Line<'_>, width: usize) -> usize {
    let mut height = 1;
    let mut used = 0;
    for word in line.to_string().split_inclusive(char::is_whitespace) {
        let cells = Line::raw(word).width();
        if used > 0 && used + cells > width {
            height += 1;
            used = 0;
        }
        height += cells.saturating_sub(1) / width;
        used += if cells == 0 {
            0
        } else {
            (cells - 1) % width + 1
        };
    }
    height
}

fn explanation_lines(text: &str, width: usize) -> Vec<String> {
    let indent = " ".repeat(4.min(width.saturating_sub(1)));
    let mut rows = Vec::new();
    let mut line = indent.clone();
    for word in text.split_whitespace() {
        let space = usize::from(line.len() > indent.len());
        if space > 0 && Line::raw(&line).width() + 1 + Line::raw(word).width() > width {
            rows.push(line);
            line = indent.clone();
        }
        if line.len() > indent.len() {
            line.push(' ');
        }
        line.push_str(word);
    }
    rows.push(line);
    rows
}
