#![deny(unsafe_code)]
//! Rendering and tree projection use the controller's accepted snapshot only.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::super::changes::plural_files_for;
use super::AmendPreview;
use super::{CheckState, CommitFocus, CommitScreenState, Overlay};
use crate::commands::tree::tui::ui::system::{
    cursor::{CursorState, paint_row_bg},
    empty::EmptyState,
    hint_bar::{HintBar, HintEntry},
    style::SystemStyle,
};
use crate::commands::tree::tui::ui::system::{
    panel::Panel,
    wrap::{display, truncate_tail},
};
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::theme::{Theme, Tier},
};
use ratatui_core::{
    buffer::Buffer,
    layout::{Constraint as C, Direction, Layout, Rect},
    text::Line,
    widgets::Widget,
};
use ratatui_widgets::paragraph::Paragraph;
use vibe_wt::git_client::ChangeKind;
/// Shared immutable tree projection; draw resolves selection and status separately.
pub(super) struct Row {
    pub key: String,
    pub label: String,
    pub depth: usize,
    pub path: Option<String>,
    pub list: Option<String>,
    pub paths: Vec<String>,
    pub category: u8,
}
impl CommitScreenState {
    pub(super) fn line_selected(&self, path: &str, hunk: usize, line: usize) -> bool {
        self.selection
            .hunk_selections()
            .get(path)
            .filter(|s| !s.is_empty())
            .map_or_else(
                || self.selection.is_selected(path),
                |ss| {
                    ss.iter().any(|s| {
                        s.hunk_index == hunk
                            && s.lines.as_ref().is_none_or(|rs| {
                                rs.iter().any(|r| r.start <= line && line <= r.end)
                            })
                    })
                },
            )
    }

    pub(super) fn historical_row(&self) -> bool {
        self.rows()
            .get(self.cursor)
            .is_some_and(|r| r.category == 7)
    }
    pub(crate) fn amend_enabled(&self) -> bool {
        self.amend
    }
    pub(crate) fn amend_preview(&self) -> Option<&AmendPreview> {
        self.amend_preview.as_ref()
    }
    pub(crate) fn hook_output_open(&self) -> Option<&str> {
        match &self.overlay {
            Some(Overlay::HookOutput { output, .. }) => Some(output),
            _ => None,
        }
    }

    pub(super) fn message_height(&self, height: u16) -> u16 {
        if height < 20 {
            return 6.min(height.saturating_sub(8));
        }
        (self.message.line_count().min(u16::MAX as usize - 2) as u16 + 2)
            .clamp(7, (height / 3).max(7))
            .min(height.saturating_sub(8))
    }
    pub(crate) fn draw(
        &self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        lang: UiLang,
        submit_key: &str,
    ) {
        if area.is_empty() {
            return;
        }
        let ascii = theme.tier() == Tier::T0;
        let interactive = self.interactive();
        let conflict = interactive
            .map(|s| {
                let text = super::super::log::rebase_modal::banner_with_subject(
                    s,
                    lang,
                    self.snapshot
                        .as_ref()
                        .and_then(|sn| sn.rebase_step_subject()),
                );
                if ascii {
                    text.replace('·', "|").replace('—', "-")
                } else {
                    text
                }
            })
            .or_else(|| self.conflict_banner(lang, ascii));
        let areas = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                C::Length(1),
                C::Length(u16::from(conflict.is_some())),
                C::Min(0),
                C::Length(if self.focus == CommitFocus::Message && area.width < 105 {
                    2
                } else {
                    1
                }),
            ])
            .split(area);
        Paragraph::new(truncate_tail(
            &display(&self.context_line(area.width, theme, lang), theme.tier()),
            areas[0].width as usize,
            theme.tier(),
        ))
        .style(SystemStyle(theme).heading())
        .render(areas[0], buf);
        if let Some(banner) = conflict {
            Paragraph::new(truncate_tail(
                &banner,
                areas[1].width as usize,
                theme.tier(),
            ))
            .style(if interactive.is_some() {
                theme.danger()
            } else {
                theme.warning()
            })
            .render(areas[1], buf);
        }
        if self.conflict_resolver_open() {
            self.draw_overlay(areas[2].union(areas[3]), buf, theme, lang);
            return;
        }
        let narrow = area.width < 64;
        let rows = std::cell::LazyCell::new(|| self.rows());
        if narrow {
            if self.focus == CommitFocus::Diff {
                self.draw_preview_or_diff(areas[2], buf, theme, lang, true);
            } else {
                self.draw_left(areas[2], buf, theme, lang, submit_key, true, &rows);
            }
        } else {
            let panes = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([
                    C::Length(
                        (area.width * 38 / 100).clamp(32, if self.ctrl_shift_k { 60 } else { 50 }),
                    ),
                    C::Min(0),
                ])
                .split(areas[2]);
            self.draw_left(panes[0], buf, theme, lang, submit_key, false, &rows);
            self.draw_preview_or_diff(panes[1], buf, theme, lang, false);
        }
        let category = if self.focus == CommitFocus::Tree && self.overlay.is_none() {
            rows.get(self.cursor).map(|row| row.category)
        } else {
            None
        };
        if self.overlay.is_some() {
            self.draw_overlay(areas[2].union(areas[3]), buf, theme, lang);
            return;
        }
        let hint = match category {
            Some(8) => lang
                .tr("Enter: resolve · F2: menu", "Enter: решить · F2: меню")
                .into(),
            _ if self.focus != CommitFocus::Message
                && interactive.is_some_and(super::super::log::rebase_modal::halted) =>
            {
                lang.tr(
                    "F2: continue / abort · Tab: next pane · Esc: back",
                    "F2: продолжить / прервать · Tab: следующая панель · Esc: назад",
                )
                .into()
            }
            Some(6) => lang
                .tr(
                    "Enter: unshelve · Del: delete · F2: menu · Tab: diff · Esc: back",
                    "Enter: вернуть · Del: удалить · F2: меню · Tab: различия · Esc: назад",
                )
                .into(),
            Some(10) => lang
                .tr(
                    "Enter: apply · Del: drop · F2: menu · Tab: diff · Esc: back",
                    "Enter: применить · Del: удалить · F2: меню · Tab: различия · Esc: назад",
                )
                .into(),
            _ if self.focus == CommitFocus::Message => format!(
                "{} · {}{}",
                lang.tr("Ctrl+S/Ctrl+Enter: Commit", "Ctrl+S/Ctrl+Enter: Коммит"),
                self.ctrl_z_hint(lang),
                lang.tr(
                    " · Esc, then Ctrl+Shift+K: Commit and Push",
                    " · Esc, затем Ctrl+Shift+K: Коммит и отправка"
                )
            ),
            _ if self.focus == CommitFocus::Diff => lang
                .tr(
                    "Tab: next pane · F2: menu · F8: ⚠ Rollback · Esc: back",
                    "Tab: следующая панель · F2: меню · F8: ⚠ Откат · Esc: назад",
                )
                .into(),
            _ => format!(
                "{} · {} · {}",
                lang.tr("Space: check", "Пробел: отметить"),
                self.ctrl_z_hint(lang),
                lang.tr(
                    "Ctrl+K: message · g: group · F2: menu · F4: files · F8: ⚠ Rollback",
                    "Ctrl+K: сообщение · g: группы · F2: меню · F4: файлы · F8: ⚠ Откат"
                )
            ),
        };
        let hint = self.live_hint(hint, category);
        let mut entries = hint_entries(&hint);
        let a = areas[3];
        entries.push(HintEntry {
            key: "?",
            label: lang.tr("Help", "Справка"),
            priority: 255,
            is_help: true,
        });
        if a.height == 2 && entries.len() > 3 {
            let last = entries.split_off(2);
            HintBar::paint(
                Rect {
                    y: a.y + 1,
                    height: 1,
                    ..a
                },
                &last,
                false,
                theme,
                buf,
            );
        }
        HintBar::paint(a, &entries, false, theme, buf);
    }
    fn draw_left(
        &self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        lang: UiLang,
        submit_key: &str,
        narrow: bool,
        rows: &[Row],
    ) {
        let disabled = self.disabled_reason(lang);
        let btn_lines =
            super::remote_modal::button_lines(self, area.width, theme, lang, submit_key, disabled);
        let areas = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                C::Min(6),
                C::Length(self.message_height(area.height)),
                C::Length(
                    btn_lines
                        .len()
                        .min(area.height.saturating_sub(8) as usize)
                        .max(3) as u16,
                ),
            ])
            .split(area);
        let title = if narrow {
            lang.tr(
                "Changes · Tab: switch slot",
                "Изменения · Tab: сменить слот",
            )
        } else {
            lang.tr("Changes", "Изменения")
        };
        use crate::commands::tree::tui::ui::system::panel::PanelSpec;
        let inner = Panel::paint_spec(
            areas[0],
            PanelSpec {
                title: title,
                focused: self.focus == CommitFocus::Tree && self.overlay.is_none(),
                min_content_width: 30.min(areas[0].width.saturating_sub(2)),
            },
            theme,
            buf,
        )
        .inner;
        if self.snapshot.is_some() && rows.is_empty() {
            let empty = if self.filter.is_empty() {
                lang.tr("No local changes", "Нет локальных изменений")
            } else {
                lang.tr("No files match the filter", "Нет файлов по фильтру")
            };
            EmptyState::paint(inner, empty, None, theme, buf);
        }
        let mut legend = false;
        let start = self
            .cursor
            .saturating_sub(inner.height.saturating_sub(2) as usize);
        for (y, (i, row)) in rows
            .iter()
            .enumerate()
            .skip(start)
            .take(inner.height.saturating_sub(1) as usize)
            .enumerate()
        {
            let states: Vec<_> = row
                .paths
                .iter()
                .map(|p| {
                    self.raw_hunks.get(p).map_or_else(
                        || self.selection.state_for(p, false),
                        |h| self.selection.state_for_raw_hunks(p, h),
                    )
                })
                .collect();
            let check = if row.category == 7 {
                "[x]"
            } else if matches!(row.category, 1 | 5 | 6 | 8..=11) {
                "   "
            } else if states.iter().all(|s| *s == CheckState::Unchecked) {
                "[ ]"
            } else if states.iter().all(|s| *s == CheckState::Checked) {
                "[x]"
            } else {
                "[-]"
            };
            let label = match row.category {
                1 => lang.tr("Conflicts", "Конфликты"),
                2 => lang.tr("Changes", "Изменения"),
                4 => lang.tr("Unversioned files", "Неотслеживаемые"),
                5 => lang.tr("Shelf", "Полка"),
                7 if row.depth == 0 => lang.tr("Last commit", "Последний коммит"),
                _ => &row.label,
            };
            let empty_shelf =
                row.category == 5 && self.snapshot.as_ref().is_none_or(|s| s.shelves.is_empty());
            let mark = if row.path.is_some() || empty_shelf || matches!(row.category, 6 | 10) {
                " "
            } else if self.collapsed.contains(&row.key) {
                if theme.tier() == Tier::T0 {
                    ">"
                } else {
                    theme.glyphs().fold_collapsed
                }
            } else if theme.tier() == Tier::T0 {
                "v"
            } else {
                theme.glyphs().fold_expanded
            };
            let active = row.depth == 0
                && self
                    .snapshot
                    .as_ref()
                    .is_some_and(|s| row.list.as_ref() == Some(&s.lists.active_id));
            let count = if row.category == 5 {
                format!(
                    " ({})",
                    self.snapshot.as_ref().map_or(0, |s| s.shelves.len())
                )
            } else if matches!(row.category, 1 | 4) {
                format!(" ({})", row.paths.len())
            } else if matches!(row.category, 9 | 10) {
                String::new()
            } else if row.path.is_none() {
                format!(" ({})", plural_files_for(row.paths.len(), lang))
            } else {
                String::new()
            };
            let entry = self.snapshot.as_ref().and_then(|s| {
                s.repo
                    .changes
                    .entries
                    .iter()
                    .find(|e| row.path.as_ref() == Some(&e.rel_path))
            });
            let (mut kind, mut color) = entry.map_or(("", theme.text()), |e| match e.kind {
                _ if e.old_path.is_some() => ("R ", theme.text()),
                ChangeKind::Added => ("A ", theme.success()),
                ChangeKind::Deleted => ("D ", theme.danger()),
                ChangeKind::Renamed => ("R ", theme.text()),
                ChangeKind::Untracked => ("? ", theme.dim()),
                _ => ("M ", theme.warning()),
            });
            if row.category == 8 {
                kind = "U ";
                color = theme.danger();
            }
            let name = entry.and_then(|e| e.old_path.as_ref()).map_or_else(
                || clean_text(label),
                |old| {
                    format!(
                        "{} {} {}",
                        clean_text(old.rsplit('/').next().unwrap_or(old)),
                        if theme.tier() == Tier::T0 {
                            "->"
                        } else {
                            "→"
                        },
                        clean_text(label)
                    )
                },
            );
            let prefix = format!("{}{} {} {}", "  ".repeat(row.depth), check, mark, kind);
            let active = if active {
                lang.tr(" · active", " · активный")
            } else {
                ""
            };
            let mut suffix = format!("{active}{count}");
            if row.category == 8
                && self.snapshot.as_ref().is_some_and(|s| {
                    s.repo
                        .conflicts
                        .entries
                        .iter()
                        .any(|e| row.path.as_ref() == Some(&e.rel_path) && e.has_markers)
                })
            {
                suffix.push_str(lang.tr(" · both modified", " · изменён с обеих сторон"));
            }
            if row.category != 8 && entry.is_some_and(|e| e.staged_outside_vwt) {
                suffix = lang.tr(" · partly staged", " · часть в индексе").into();
                if Line::raw(format!("{prefix}{name}{suffix}")).width() > inner.width as usize {
                    suffix = lang.tr(" [P]", " [И]").into();
                    legend = true;
                }
            }
            let state = if i != self.cursor {
                CursorState::None
            } else if self.focus == CommitFocus::Tree && self.overlay.is_none() {
                CursorState::Active
            } else {
                CursorState::Inactive
            };
            let row_area = paint_row_bg(
                Rect::new(inner.x, inner.y + y as u16, inner.width, 1),
                state,
                theme,
                buf,
            );
            let width = row_area.width as usize;
            let base = format!("{prefix}{name}");
            if !count.is_empty() && Line::raw(format!("{base}{suffix}")).width() > width {
                suffix = count;
            }
            let suffix = display(&suffix, theme.tier());
            let label = if Line::raw(suffix.as_ref()).width() + Line::raw(&prefix).width() < width {
                format!(
                    "{}{suffix}",
                    truncate_tail(
                        &base,
                        width - Line::raw(suffix.as_ref()).width(),
                        theme.tier()
                    )
                )
            } else {
                truncate_tail(&base, width, theme.tier())
            };
            let style = match state {
                CursorState::Active => SystemStyle(theme).active(),
                CursorState::Inactive => SystemStyle(theme).inactive(),
                _ => theme.text(),
            };
            buf.set_stringn(row_area.x, row_area.y, label, width, style);
            if !kind.is_empty() && state == CursorState::None {
                let x = row_area.x + Line::raw(&prefix).width() as u16 - 2;
                if x < inner.right() {
                    buf.set_stringn(x, inner.y + y as u16, kind, 1, color);
                }
            }
        }
        if legend && inner.height > 0 {
            Paragraph::new(lang.tr(
                "[P] Partly staged outside vwt",
                "[И] Часть в индексе вне vwt",
            ))
            .style(theme.dim())
            .render(Rect::new(inner.x, inner.bottom() - 1, inner.width, 1), buf);
        }
        let count = self.message.subject_len();
        let title = format!(
            "{} {count}/72{}",
            lang.tr("Commit message", "Сообщение коммита"),
            if count > 72 {
                " !"
            } else if count > 50 {
                " ~"
            } else {
                ""
            }
        );
        let inner = Panel::paint(
            areas[1],
            &title,
            self.focus == CommitFocus::Message && self.overlay.is_none(),
            theme,
            buf,
        );
        self.message
            .draw(inner, buf, theme, self.focus == CommitFocus::Message);
        Paragraph::new(btn_lines)
            .style(if disabled.is_some() {
                theme.dim()
            } else {
                theme.text()
            })
            .render(areas[2], buf);
    }
}
pub(super) fn hint_entries(text: &str) -> Vec<HintEntry<'_>> {
    text.split(" · ")
        .filter_map(|s| s.split_once(": "))
        .enumerate()
        .map(|(i, (key, label))| HintEntry {
            key,
            label,
            priority: i as u8,
            is_help: false,
        })
        .collect()
}
pub(super) fn cells(text: &str, width: u16) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        let mut next = out.clone();
        next.push(ch);
        if Line::raw(&next).width() > width as usize {
            break;
        }
        out = next;
    }
    out
}
pub(super) fn clean_text(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).collect()
}

pub(super) fn status(kind: ChangeKind, l: UiLang) -> &'static str {
    match kind {
        ChangeKind::Staged => l.tr("staged", "в индексе"),
        ChangeKind::Added => l.tr("added", "добавлен"),
        ChangeKind::Deleted => l.tr("deleted", "удалён"),
        ChangeKind::Renamed => l.tr("renamed", "переименован"),
        ChangeKind::Untracked => l.tr("untracked", "неотслеживаемый"),
        _ => l.tr("modified", "изменён"),
    }
}

pub(super) fn ellipsis(text: &str, width: u16, theme: &Theme) -> String {
    truncate_tail(text, width as usize, theme.tier())
}

pub(super) fn resolver_status(
    state: super::conflict_resolver::ChunkResolutionState,
    kind: super::conflict_resolver::ResolverChunkKind,
    theme: &Theme,
    l: UiLang,
) -> (&'static str, &'static str) {
    use super::conflict_resolver::{ChunkResolutionState::*, ResolverChunkKind};
    let mark = if theme.tier() == Tier::T0 { "+" } else { "✓" };
    match state {
        Unresolved if kind == ResolverChunkKind::Conflict => ("!", l.tr("conflict", "конфликт")),
        Unresolved => (
            "",
            l.tr(
                "can be merged automatically (A)",
                "можно слить автоматически (A)",
            ),
        ),
        AutoMerged => ("~", l.tr("merged automatically", "слито автоматически")),
        ResolvedOurs => (mark, l.tr("resolved: ours", "решено: наше")),
        ResolvedTheirs => (mark, l.tr("resolved: theirs", "решено: их")),
        ResolvedBoth => (mark, l.tr("resolved: both", "решено: оба")),
        ResolvedEdited => (mark, l.tr("resolved: edited", "решено: вручную")),
    }
}
