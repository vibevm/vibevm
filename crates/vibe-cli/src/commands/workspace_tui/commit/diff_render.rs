//! Diff projection and rendering use accepted in-memory data.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::render::{cells, clean_text};
use super::{CommitDiffMode, CommitFocus, CommitScreenState};
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::theme::{Theme, Tier},
};
use ratatui_core::{
    buffer::Buffer,
    layout::{Constraint as C, Direction, Layout, Rect},
    text::{Line, Span},
    widgets::Widget,
};
use ratatui_widgets::{
    block::Block,
    paragraph::{Paragraph, Wrap},
};
use vibe_wt::git_client::{DiffLine, DiffLineKind};
impl CommitScreenState {
    pub(super) fn draw_diff(
        &self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        lang: UiLang,
        narrow: bool,
    ) {
        self.diff_width.set(area.width);
        let mut title = vec![Span::raw(lang.tr("Diff", "Различия"))];
        if self.diff_mode == CommitDiffMode::SideBySide && area.width < 72 {
            title.push(Span::styled(
                lang.tr(" · Unified (narrow <72)", " · Одна колонка (узко <72)"),
                theme.dim(),
            ));
        }
        if let Some(diff) = &self.diff {
            title.push(Span::raw(format!(" · {}", clean_text(&diff.rel_path))));
        }
        if narrow {
            title.push(Span::raw(
                lang.tr(" · Tab: switch slot", " · Tab: сменить слот"),
            ));
        }
        let block = Block::bordered().title(Line::from(title)).border_style(
            if self.focus == CommitFocus::Diff {
                theme.accent()
            } else {
                theme.border()
            },
        );
        let inner = block.inner(area);
        block.render(area, buf);
        let mm = self.snapshot.as_ref().is_some_and(|s| {
            s.repo
                .changes
                .entries
                .iter()
                .any(|e| Some(&e.rel_path) == self.diff_path.as_ref() && e.staged_outside_vwt)
        });
        let warning = lang.tr("Partly staged outside vwt. Committing a selection resets what was staged; your files are not changed.", "Часть изменений проиндексирована вне vwt. Коммит выбранного сбросит прежнюю индексацию; файлы на диске не изменятся.");
        let warning_height = if mm {
            (Line::raw(warning).width() as u16 / inner.width.max(1) + 2).min(inner.height)
        } else {
            0
        };
        let areas = Layout::default()
            .direction(Direction::Vertical)
            .constraints([C::Length(warning_height), C::Min(0)])
            .split(inner);
        if mm {
            Paragraph::new(warning)
                .wrap(Wrap { trim: false })
                .style(theme.warning())
                .render(areas[0], buf);
        }
        let (lines, _) = self.diff_rows(area.width, theme, lang);
        Paragraph::new(lines)
            .scroll((self.diff_scroll, 0))
            .render(areas[1], buf);
    }
    pub(super) fn diff_rows(
        &self,
        width: u16,
        theme: &Theme,
        lang: UiLang,
    ) -> (Vec<Line<'static>>, Vec<u16>) {
        let Some(diff) = &self.diff else {
            return (
                vec![Line::raw(lang.tr("Select a file", "Выберите файл"))],
                vec![],
            );
        };
        let mut rows = vec![Line::styled(
            lang.tr(
                if theme.tier() == Tier::T0 {
                    "HEAD -> working files"
                } else {
                    "HEAD → working files"
                },
                if theme.tier() == Tier::T0 {
                    "HEAD -> рабочие файлы"
                } else {
                    "HEAD → рабочие файлы"
                },
            ),
            theme.dim(),
        )];
        let mut jumps = vec![];
        if diff.is_secret_masked {
            rows.push(Line::raw(
                lang.tr("Secret masked · r: reveal", "Секрет скрыт · r: показать"),
            ));
        }
        if diff.is_binary {
            rows.push(Line::raw(lang.tr("Binary file", "Двоичный файл")));
        }
        let side = self.diff_mode == CommitDiffMode::SideBySide && width >= 72;
        if !diff.is_secret_masked {
            for hunk in &diff.hunks {
                if hunk.header.starts_with("@@") {
                    jumps.push(rows.len() as u16);
                    rows.push(Line::styled(clean_text(&hunk.header), theme.dim()));
                }
                let lines: Vec<_> = hunk.lines.iter().filter(|l| !metadata(l)).collect();
                let mut i = 0;
                while i < lines.len() {
                    let line = lines[i];
                    if line.kind == DiffLineKind::Header && line.text.starts_with("@@") {
                        jumps.push(rows.len() as u16);
                    }
                    if side && matches!(line.kind, DiffLineKind::Removed | DiffLineKind::Added) {
                        let start = i;
                        while i < lines.len() && lines[i].kind == DiffLineKind::Removed {
                            i += 1;
                        }
                        let split = i;
                        while i < lines.len() && lines[i].kind == DiffLineKind::Added {
                            i += 1;
                        }
                        for n in 0..(split - start).max(i - split) {
                            rows.push(pair(
                                lines[start..split].get(n).copied(),
                                lines[split..i].get(n).copied(),
                                width,
                                theme,
                            ));
                        }
                    } else {
                        rows.push(if side && line.kind == DiffLineKind::Context {
                            pair(Some(line), Some(line), width, theme)
                        } else {
                            Line::styled(
                                format!(
                                    "{:>4} {:>4} {}",
                                    number(line.old_line),
                                    number(line.new_line),
                                    clean_text(&line.text)
                                ),
                                style(line.kind, theme),
                            )
                        });
                        i += 1;
                    }
                }
            }
        }
        if diff.truncated {
            rows.push(Line::styled(
                lang.tr("Diff truncated", "Различия сокращены"),
                theme.dim(),
            ));
        }
        (rows, jumps)
    }
}
fn metadata(line: &DiffLine) -> bool {
    line.kind == DiffLineKind::Header
        && ["diff --git ", "index ", "--- ", "+++ "]
            .iter()
            .any(|p| line.text.starts_with(p))
}
fn number(n: Option<usize>) -> String {
    n.map(|n| n.to_string()).unwrap_or_default()
}
fn style(kind: DiffLineKind, theme: &Theme) -> ratatui_core::style::Style {
    match kind {
        DiffLineKind::Added => theme.success(),
        DiffLineKind::Removed => theme.danger(),
        _ => theme.text(),
    }
}
fn pair(
    old: Option<&DiffLine>,
    new: Option<&DiffLine>,
    width: u16,
    theme: &Theme,
) -> Line<'static> {
    let left_width = width.saturating_sub(5) / 2;
    let right_width = width.saturating_sub(5 + left_width);
    let column = |line: Option<&DiffLine>, old: bool, width: u16| {
        let text = line
            .map(|l| {
                format!(
                    "{:>4} {}",
                    number(if old { l.old_line } else { l.new_line }),
                    clean_text(&l.text)
                )
            })
            .unwrap_or_default();
        let text = cells(&text, width);
        let pad = width as usize - Line::raw(&text).width();
        Span::styled(
            format!("{text}{}", " ".repeat(pad)),
            line.map_or(theme.text(), |l| style(l.kind, theme)),
        )
    };
    Line::from(vec![
        column(old, true, left_width),
        Span::styled(
            if theme.tier() == Tier::T0 {
                " | "
            } else {
                " │ "
            },
            theme.dim(),
        ),
        column(new, false, right_width),
    ])
}
