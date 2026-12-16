//! Diff projection and rendering use accepted in-memory data.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::render::{cells, clean_text};
use super::{CommitDiffMode, CommitFocus, CommitScreenState, DiffItem, RawLineKind};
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
        if self.selectable_hunks().is_some() {
            return self.raw_rows(width, theme, lang);
        }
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
    fn raw_projection(&self, width: u16) -> Vec<Vec<DiffItem>> {
        let mut rows = vec![];
        let Some((_, hunks)) = self.selectable_hunks() else {
            return rows;
        };
        for h in hunks {
            rows.push(vec![DiffItem::HunkHeader {
                hunk_index: h.hunk_index,
            }]);
            let item = |i| DiffItem::RawLine {
                hunk_index: h.hunk_index,
                raw_line_index: i,
            };
            if self.diff_mode == CommitDiffMode::SideBySide && width >= 72 {
                let old: Vec<_> = h
                    .lines
                    .iter()
                    .enumerate()
                    .filter(|(_, l)| l.kind == RawLineKind::Removed)
                    .map(|(i, _)| i)
                    .collect();
                let new: Vec<_> = h
                    .lines
                    .iter()
                    .enumerate()
                    .filter(|(_, l)| l.kind == RawLineKind::Added)
                    .map(|(i, _)| i)
                    .collect();
                for n in 0..old.len().max(new.len()) {
                    rows.push(
                        old.get(n)
                            .into_iter()
                            .chain(new.get(n))
                            .map(|i| item(*i))
                            .collect(),
                    );
                }
            } else {
                rows.extend(
                    h.lines
                        .iter()
                        .enumerate()
                        .filter(|(_, l)| l.kind != RawLineKind::Context)
                        .map(|(i, _)| vec![item(i)]),
                );
            }
        }
        rows
    }
    pub(super) fn raw_cursor_row(&self, width: u16) -> usize {
        self.diff_items()
            .get(self.diff_cursor)
            .and_then(|item| {
                self.raw_projection(width)
                    .iter()
                    .position(|row| row.contains(item))
            })
            .unwrap_or(0)
            + 1
    }
    fn raw_rows(&self, width: u16, theme: &Theme, lang: UiLang) -> (Vec<Line<'static>>, Vec<u16>) {
        let Some((path, hunks)) = self.selectable_hunks() else {
            return (vec![], vec![]);
        };
        let mut rows = vec![Line::styled(
            lang.tr("HEAD → working files", "HEAD → рабочие файлы"),
            theme.dim(),
        )];
        let mut jumps = vec![];
        let items = self.diff_items();
        let active = items.get(self.diff_cursor);
        for row in self.raw_projection(width) {
            let mut line = match row[0] {
                DiffItem::HunkHeader { hunk_index } => {
                    let Some(h) = hunks.iter().find(|h| h.hunk_index == hunk_index) else {
                        continue;
                    };
                    jumps.push(rows.len() as u16);
                    let selected = h
                        .lines
                        .iter()
                        .enumerate()
                        .filter(|(i, l)| {
                            l.kind != RawLineKind::Context
                                && self.line_selected(path, hunk_index, *i)
                        })
                        .count();
                    let total = h
                        .lines
                        .iter()
                        .filter(|l| l.kind != RawLineKind::Context)
                        .count();
                    let check = if selected == 0 {
                        "[ ]"
                    } else if selected == total {
                        "[x]"
                    } else {
                        "[-]"
                    };
                    let expanded = self.expanded_hunks.contains(&(path.into(), hunk_index));
                    let glyph = match (theme.tier() == Tier::T0, expanded) {
                        (true, true) => "v",
                        (true, false) => ">",
                        (false, true) => "▾",
                        _ => "▸",
                    };
                    Line::styled(
                        format!(
                            "{check} {glyph} @@ -{},{} +{},{} @@",
                            h.old_start, h.old_count, h.new_start, h.new_count
                        ),
                        theme.dim(),
                    )
                }
                DiffItem::RawLine { .. } => {
                    let lines: Vec<_> = row
                        .iter()
                        .filter_map(|item| {
                            let DiffItem::RawLine {
                                hunk_index,
                                raw_line_index,
                            } = *item
                            else {
                                return None;
                            };
                            let raw = hunks
                                .iter()
                                .find(|h| h.hunk_index == hunk_index)?
                                .lines
                                .get(raw_line_index)?;
                            let added = raw.kind == RawLineKind::Added;
                            let check = if !self.expanded_hunks.contains(&(path.into(), hunk_index))
                            {
                                ""
                            } else if self.line_selected(path, hunk_index, raw_line_index) {
                                "[x] "
                            } else {
                                "[ ] "
                            };
                            Some(DiffLine {
                                eol: vibe_wt::git_client::DiffEol::None,
                                kind: if added {
                                    DiffLineKind::Added
                                } else {
                                    DiffLineKind::Removed
                                },
                                old_line: raw.old_line,
                                new_line: raw.new_line,
                                text: format!(
                                    "{check}{}{}",
                                    if added { "+" } else { "-" },
                                    clean_text(&String::from_utf8_lossy(&raw.raw_bytes))
                                ),
                            })
                        })
                        .collect();
                    if self.diff_mode == CommitDiffMode::SideBySide && width >= 72 {
                        pair(
                            lines.iter().find(|l| l.kind == DiffLineKind::Removed),
                            lines.iter().find(|l| l.kind == DiffLineKind::Added),
                            width,
                            theme,
                        )
                    } else {
                        let Some(l) = lines.first() else {
                            continue;
                        };
                        Line::styled(
                            format!(
                                "{:>4} {:>4} {}",
                                number(l.old_line),
                                number(l.new_line),
                                l.text
                            ),
                            style(l.kind, theme),
                        )
                    }
                }
            };
            if self.focus == CommitFocus::Diff && active.is_some_and(|item| row.contains(item)) {
                line = line.style(theme.row_selection());
            }
            rows.push(line);
        }
        if self.diff.as_ref().is_some_and(|d| d.truncated) {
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

#[cfg(test)]
mod polish_tests {
    use super::super::tests::{fixture, git, render};
    use super::super::{Command, Overlay, Reply, execute};
    use super::*;
    use std::{fs, path::Path};

    #[test]
    fn collapsed_hunks_show_content_and_cursor_tracks_visual_rows() {
        let dir = fixture();
        let root: &Path = dir.path();
        fs::write(root.join("a.txt"), "one\ntwo\nthree\nfour\nfive\nsix\n").unwrap();
        git(root, &["add", "a.txt"]);
        git(root, &["commit", "-qm", "base"]);
        fs::write(root.join("a.txt"), "one\nTWO\nthree\nfour\nFIVE\nsix\n").unwrap();
        let mut state = CommitScreenState::default();
        state.load_sync_for_test(root);
        let Reply::DiffAndHunks {
            diff, raw_hunks, ..
        } = execute(
            root,
            Command::LoadDiffAndHunks {
                rel_path: "a.txt".into(),
                old_path: None,
                reveal_secrets: false,
            },
        )
        .unwrap()
        else {
            panic!()
        };
        state.diff = Some(diff);
        state.diff_path = Some("a.txt".into());
        state.raw_hunks.insert("a.txt".into(), raw_hunks);
        for (mode, expected) in [
            (CommitDiffMode::Unified, 4),
            (CommitDiffMode::SideBySide, 3),
        ] {
            state.diff_mode = mode;
            state.expanded_hunks.clear();
            state.diff_cursor = 1;
            let (rows, jumps) = state.diff_rows(100, &Theme::default(), UiLang::En);
            let text = rows
                .iter()
                .map(|l| l.to_string())
                .collect::<Vec<_>>()
                .join("\n");
            assert!(
                text.contains("-two") && text.contains("+TWO") && text.contains("+FIVE"),
                "{text}"
            );
            assert!(!text.contains("[ ] -two") && !text.contains("[ ] +TWO"));
            assert_eq!(jumps[1] as usize, expected);
            assert_eq!(state.raw_cursor_row(100), expected);
            state.expanded_hunks.insert(("a.txt".into(), 1));
            state.diff_cursor = 2;
            assert_eq!(state.raw_cursor_row(100), expected + 1);
            let text = state
                .diff_rows(100, &Theme::default(), UiLang::En)
                .0
                .iter()
                .map(|l| l.to_string())
                .collect::<Vec<_>>()
                .join("\n");
            assert!(text.contains("[ ] -five"), "{text}");
        }
    }

    #[test]
    fn hook_modal_is_localized_and_preserves_multiline_output_without_wrapper() {
        let mut state = CommitScreenState::default();
        state.overlay = Some(Overlay::HookOutput { title: "pre-commit".into(),
            output: "invalid `commit`: commit hook failed:\nLINE1_FAIL\nLINE2_LINT_TOKEN; supply a valid value matching the documented contract...".into(), scroll: 0 });
        for (lang, title, close) in [
            (UiLang::En, "pre-commit hook failed", "[ Close ]"),
            (UiLang::Ru, "Хук pre-commit не пройден", "[ Закрыть ]"),
        ] {
            let area = Rect::new(0, 0, 160, 36);
            let mut buf = Buffer::empty(area);
            for cell in &mut buf.content {
                cell.set_symbol("Z");
            }
            state.draw(area, &mut buf, &Theme::default(), lang, "Ctrl+S");
            for x in 37..123 {
                assert_eq!(buf[(x, 20)].symbol(), " ");
            }
            let text = render(&state, lang, 160, 36, "Ctrl+S");
            assert!(text.contains(title) && text.contains(close), "{text}");
            assert!(!text.contains("invalid `commit`") && !text.contains("documented contract"));
            assert!(
                text.lines()
                    .any(|l| l.contains("LINE1_FAIL") && !l.contains("LINE2_LINT_TOKEN"))
            );
            assert!(
                text.lines()
                    .any(|l| l.contains("LINE2_LINT_TOKEN") && !l.contains("LINE1_FAIL"))
            );
        }
    }
}

// Legacy shelf previews are full replacements without @@ ranges.
pub(super) fn preview_lines(out: &mut Vec<Line<'static>>, diff: &str, t: &Theme, l: UiLang) {
    let (mut old, mut new) = (1usize, 1usize);
    let mut started = false;
    for line in diff.lines() {
        if let Some(header) = line.strip_prefix("@@ -") {
            let start = |s: &str| s.split(',').next()?.parse::<usize>().ok();
            let mut fields = header.split_whitespace();
            if let (Some(a), Some(b)) = (
                fields.next().and_then(start),
                fields.next().and_then(|s| start(s.strip_prefix('+')?)),
            ) {
                old = a;
                new = b;
            }
            started = true;
            out.push(Line::styled(clean_text(line), t.dim()));
            continue;
        }
        if !started {
            if line.starts_with("--- ")
                || line.starts_with("index ")
                || line.starts_with("diff --git ")
            {
                continue;
            }
            if line.starts_with("+++ ") {
                started = true;
                continue;
            }
        }
        let (prefix, style) = match line {
            "[protected]" => {
                out.push(Line::styled(
                    l.tr("Secret masked", "Секрет скрыт"),
                    t.warning(),
                ));
                continue;
            }
            "[binary]" => {
                out.push(Line::styled(l.tr("Binary file", "Двоичный файл"), t.dim()));
                continue;
            }
            _ if line.starts_with("Binary files ") => {
                out.push(Line::styled(l.tr("Binary file", "Двоичный файл"), t.dim()));
                continue;
            }
            _ if line.starts_with('-') => (format!("{old:>4}     "), t.danger()),
            _ if line.starts_with('+') => (format!("     {new:>4}"), t.success()),
            _ if line.starts_with(' ') => (format!("{old:>4} {new:>4}"), t.text()),
            _ => {
                out.push(Line::styled(clean_text(line), t.dim()));
                continue;
            }
        };
        started = true;
        if !line.starts_with('+') {
            old = old.saturating_add(1);
        }
        if !line.starts_with('-') {
            new = new.saturating_add(1);
        }
        out.push(Line::styled(
            format!("{prefix} {}", clean_text(line)),
            style,
        ));
    }
}
