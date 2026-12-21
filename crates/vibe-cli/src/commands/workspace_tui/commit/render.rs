#![deny(unsafe_code)]
//! Rendering and tree projection use the controller's accepted snapshot only.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
mod left;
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
    pub pair: super::DiffPair,
    pub key: String,
    pub label: String,
    pub depth: usize,
    pub path: Option<String>,
    pub list: Option<String>,
    pub paths: Vec<String>,
    pub category: u8,
}
impl CommitScreenState {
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
        let narrow = area.width <= 64;
        let rows = std::cell::LazyCell::new(|| self.rows());
        if narrow || self.zoom && self.focus == CommitFocus::Diff {
            if self.focus == CommitFocus::Diff {
                self.draw_preview_or_diff(areas[2], buf, theme, lang, narrow);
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
        if self.focus == CommitFocus::Diff
            && let Some(n) = &self.notice
        {
            Paragraph::new(clean_text(&self.status_notice(n, lang)))
                .style(theme.text())
                .render(areas[3], buf);
            return;
        }
        let hint = match category {
            _ if self.focus != CommitFocus::Message
                && interactive.is_some_and(super::super::log::rebase_modal::halted) =>
            {
                lang.tr(
                    "F2: continue / abort · Tab: next pane · Esc: back",
                    "F2: продолжить / прервать · Tab: следующая панель · Esc: назад",
                )
                .into()
            }
            Some(2 | 3) if !self.staging() => lang
                .tr("s: set active · F2: menu", "s: сделать активным · F2: меню")
                .into(),
            Some(5 | 6 | 9 | 10) if self.staging() => {
                lang.tr("Shelf: read only", "Полка: только просмотр").into()
            }
            Some(0 | 2..=4) if self.staging() => lang
                .tr(
                    "Space: stage/unstage · Alt+I: mode · Enter: diff",
                    "Пробел: в индекс/из индекса · Alt+I: режим · Enter: дифф",
                )
                .into(),
            Some(1 | 8 | 11) => lang
                .tr("Enter: resolve · F2: menu", "Enter: решить · F2: меню")
                .into(),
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
            _ if self.staging() => lang
                .tr(
                    "Tab: next pane · F2: menu",
                    "Tab: следующая панель · F2: меню",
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
        let hint = if self.preview_focused() {
            self.preview_hint(lang, theme)
        } else if self.focus == CommitFocus::Diff && self.preview.is_none() {
            self.diff_hint(lang)
        } else {
            self.live_hint(hint, category)
        };
        let hint = if self.staging() && !matches!(category, Some(0 | 2..=4)) {
            format!(
                "{} · {hint}",
                self.live_hint(lang.tr("Alt+I: mode", "Alt+I: режим").into(), category)
            )
        } else if area.width >= 80
            && !self.staging()
            && !self.preview_focused()
            && matches!(category, Some(0 | 2 | 3) | None)
            && matches!(self.focus, CommitFocus::Tree | CommitFocus::Diff)
        {
            format!(
                "{}: {} · {hint}",
                self.shortcut("move", "F6"),
                lang.tr("move", "в список")
            )
        } else {
            hint
        };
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
            l.tr("can be merged automatically", "можно слить автоматически"),
        ),
        AutoMerged => ("~", l.tr("merged automatically", "решено автоматически")),
        ResolvedOurs => (mark, l.tr("resolved: ours", "решено: наше")),
        ResolvedTheirs => (mark, l.tr("resolved: theirs", "решено: их")),
        ResolvedBoth => (mark, l.tr("resolved: both", "решено: оба")),
        ResolvedEdited => (mark, l.tr("resolved: edited", "решено: вручную")),
    }
}
