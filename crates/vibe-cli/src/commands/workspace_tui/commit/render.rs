//! Rendering and tree projection use the controller's accepted snapshot only.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::super::changes::plural_files_for;
use super::AmendPreview;
use super::{CheckState, CommitFocus, CommitScreenState, Overlay};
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
use ratatui_widgets::{
    block::Block,
    paragraph::{Paragraph, Wrap},
};
use vibe_wt::git_client::ChangeKind;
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
        (self.message.lines.len().min(u16::MAX as usize) as u16 + 2)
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
        let conflict = self.conflict_banner(lang, theme.tier() == Tier::T0);
        let areas = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                C::Length(1),
                C::Length(u16::from(conflict.is_some())),
                C::Min(0),
                C::Length(1),
            ])
            .split(area);
        Paragraph::new(cells(
            &self.context_line(area.width, theme, lang),
            areas[0].width,
        ))
        .style(theme.title())
        .render(areas[0], buf);
        if let Some(banner) = conflict {
            Paragraph::new(banner)
                .style(theme.warning())
                .render(areas[1], buf);
        }
        if self.conflict_resolver_open() {
            self.draw_overlay(areas[2].union(areas[3]), buf, theme, lang);
            return;
        }
        let narrow = area.width < 64;
        if narrow {
            if self.focus == CommitFocus::Diff {
                self.draw_preview_or_diff(areas[2], buf, theme, lang, true);
            } else {
                self.draw_left(areas[2], buf, theme, lang, submit_key, true);
            }
        } else {
            let panes = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([C::Length((area.width * 38 / 100).clamp(32, 50)), C::Min(0)])
                .split(areas[2]);
            self.draw_left(panes[0], buf, theme, lang, submit_key, false);
            self.draw_preview_or_diff(panes[1], buf, theme, lang, false);
        }
        let category = if self.focus == CommitFocus::Tree && self.overlay.is_none() {
            self.rows().get(self.cursor).map(|row| row.category)
        } else {
            None
        };
        let hint = if category == Some(6) {
            lang.tr(
                "Enter: unshelve · Del: delete · F2: menu · Tab: diff · Esc: back",
                "Enter: вернуть · Del: удалить · F2: меню · Tab: diff · Esc: назад",
            )
            .into()
        } else if category == Some(10) {
            lang.tr(
                "Enter: apply · Del: drop · F2: menu · Tab: diff · Esc: back",
                "Enter: применить · Del: удалить · F2: меню · Tab: diff · Esc: назад",
            )
            .into()
        } else if matches!(self.overlay, Some(Overlay::HookOutput { .. })) {
            lang.tr(
                "Up/Down: scroll · Esc: close",
                "↑/↓: прокрутка · Esc: закрыть",
            )
            .into()
        } else if matches!(self.overlay, Some(Overlay::DangerConfirm(_))) {
            lang.tr(
                "Left/Right: choose · Enter: confirm · Esc: cancel",
                "←/→: выбор · Enter: подтвердить · Esc: отмена",
            )
            .into()
        } else if matches!(self.overlay, Some(Overlay::History(_))) {
            lang.tr(
                "Up/Down: select · Enter: insert · Esc: close",
                "↑/↓: выбрать · Enter: вставить · Esc: закрыть",
            )
            .into()
        } else if self.focus == CommitFocus::Message {
            format!(
                "{} · {submit_key}: {} · Tab: {} · Esc: {}",
                self.ctrl_z_hint(lang),
                lang.tr("Commit", "Коммит"),
                lang.tr("next pane", "следующая панель"),
                lang.tr("tree", "дерево")
            )
        } else {
            format!(
                "{} · {}",
                self.ctrl_z_hint(lang),
                lang.tr(
                    "F8: Rollback · Space: check · Ctrl+K: message · g: group · F2: menu · F4: files",
                    "F8: Откат · Пробел: отметить · Ctrl+K: сообщение · g: группы · F2: меню · F4: файлы"
                )
            )
        };
        Paragraph::new(hint)
            .style(theme.dim())
            .render(areas[3], buf);
        if self.overlay.is_some() {
            self.draw_overlay(areas[2], buf, theme, lang);
        }
    }
    fn draw_left(
        &self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        lang: UiLang,
        submit_key: &str,
        narrow: bool,
    ) {
        let areas = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                C::Min(6),
                C::Length(self.message_height(area.height)),
                C::Length(4),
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
        let block =
            Block::bordered()
                .title(title)
                .border_style(if self.focus == CommitFocus::Tree {
                    theme.accent()
                } else {
                    theme.border()
                });
        let inner = block.inner(areas[0]);
        block.render(areas[0], buf);
        let rows = self.rows();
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
            } else if matches!(row.category, 5 | 6 | 9 | 10) {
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
                _ if e.old_path.is_some() => ("R ", theme.accent()),
                ChangeKind::Added => ("A ", theme.success()),
                ChangeKind::Deleted => ("D ", theme.danger()),
                ChangeKind::Renamed => ("R ", theme.accent()),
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
                suffix.push_str(lang.tr(" · markers", " · маркеры"));
            }
            if row.category != 8 && entry.is_some_and(|e| e.staged_outside_vwt) {
                suffix = lang.tr(" · partly staged", " · часть в индексе").into();
                if Line::raw(format!("{prefix}{name}{suffix}")).width() > inner.width as usize {
                    suffix = lang.tr(" [P]", " [И]").into();
                    legend = true;
                }
            }
            let label = if entry.is_some_and(|e| e.staged_outside_vwt) && row.category != 8 {
                let available = inner
                    .width
                    .saturating_sub(Line::raw(&suffix).width() as u16);
                format!(
                    "{}{suffix}",
                    ellipsis(&format!("{prefix}{name}"), available, theme)
                )
            } else {
                ellipsis(&format!("{prefix}{name}{suffix}"), inner.width, theme)
            };
            buf.set_stringn(
                inner.x,
                inner.y + y as u16,
                cells(&label, inner.width),
                inner.width as usize,
                if i == self.cursor {
                    theme.row_selection()
                } else {
                    theme.text()
                },
            );
            if !kind.is_empty() {
                let x = inner.x + Line::raw(&prefix).width() as u16 - 2;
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
        let block = Block::bordered()
            .title(format!(
                "{} {count}/72{}",
                lang.tr("Commit message", "Сообщение коммита"),
                if count > 72 {
                    " !"
                } else if count > 50 {
                    " ~"
                } else {
                    ""
                }
            ))
            .border_style(if self.focus == CommitFocus::Message {
                theme.accent()
            } else {
                theme.border()
            });
        let inner = block.inner(areas[1]);
        block.render(areas[1], buf);
        let offset = self
            .message
            .row
            .saturating_sub(inner.height.saturating_sub(1) as usize);
        let mut lines = self.message.lines.clone();
        if self.focus == CommitFocus::Message {
            let byte = lines[self.message.row]
                .char_indices()
                .nth(self.message.col)
                .map_or(lines[self.message.row].len(), |(i, _)| i);
            lines[self.message.row].insert(byte, '|');
        }
        Paragraph::new(
            lines
                .into_iter()
                .skip(offset)
                .map(|s| Line::raw(clean_text(&s)))
                .collect::<Vec<_>>(),
        )
        .render(inner, buf);
        let reason = self
            .notice
            .as_deref()
            .or_else(|| self.disabled_reason(lang))
            .unwrap_or("");
        Paragraph::new(format!(
            "[{}] {} (Alt+M)\n[ {} ({submit_key}) ]\n{}",
            if self.amend_enabled() { "x" } else { " " },
            lang.tr("Amend", "Дополнить последний"),
            if self.amend_enabled() {
                lang.tr("Amend", "Дополнить")
            } else {
                lang.tr("Commit", "Коммит")
            },
            clean_text(&self.status_notice(reason, lang))
        ))
        .style(theme.accent())
        .wrap(Wrap { trim: false })
        .render(areas[2], buf);
    }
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
    if Line::raw(text).width() <= width as usize {
        return text.into();
    }
    let dots = if theme.tier() == Tier::T0 {
        "..."
    } else {
        "…"
    };
    let limit = width.saturating_sub(Line::raw(dots).width() as u16);
    let mut prefix = cells(text, limit);
    prefix.push_str(&" ".repeat(limit as usize - Line::raw(&prefix).width()));
    prefix + dots
}

pub(super) fn resolver_hint(
    layout: super::conflict_resolver::ResolverLayout,
    width: u16,
    l: UiLang,
) -> &'static str {
    use super::conflict_resolver::ResolverLayout::*;
    let full = match layout {
        ThreeColumn => l.tr("n/p: next/prev · a: ours · b: theirs · 3: both · A: auto · e: edit · ←/→: scroll · Ctrl+S: save · Esc: close", "n/p: след/пред · a: наше · b: их · 3: оба · A: авто · e: правка · ←/→: прокрутка · Ctrl+S: сохранить · Esc: закрыть"),
        TwoColumn => l.tr("s: side · n/p: next/prev · a: ours · b: theirs · 3: both · A: auto · e: edit · Ctrl+S: save · Esc: close", "s: сторона · n/p: след/пред · a: наше · b: их · 3: оба · A: авто · e: правка · Ctrl+S: сохранить · Esc: закрыть"),
        OneColumn => l.tr("1/2/3: pane n/p a: ours b: theirs e:edit Ctrl+S Esc: close", "1/2/3: панель n/p a: наше b: их e Ctrl+S Esc: закрыть"),
    };
    let medium = l.tr(
        "s: side · n/p · a: ours · b: theirs · 3: both · A: auto · e: edit · Ctrl+S · Esc: close",
        "s: сторона · n/p · a: наше · b: их · 3: оба · A: авто · e: правка · Ctrl+S · Esc: закрыть",
    );
    let compact = if layout == OneColumn {
        l.tr("1/2/3 · n/p · Esc: close", "1/2/3 · n/p · Esc: закрыть")
    } else {
        l.tr(
            "s: side · n/p · a: ours · b: theirs · 3: both · Esc: close",
            "s: сторона · n/p · a: наше · b: их · 3: оба · Esc: закрыть",
        )
    };
    [full, medium, compact]
        .into_iter()
        .find(|s| Line::raw(*s).width() <= width as usize)
        .unwrap_or(l.tr("Esc: close", "Esc: закрыть"))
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
        Unresolved => ("!", l.tr("pending auto", "ждёт авто")),
        AutoMerged => ("~", l.tr("merged automatically", "слито автоматически")),
        ResolvedOurs => (mark, l.tr("resolved: ours", "решено: наше")),
        ResolvedTheirs => (mark, l.tr("resolved: theirs", "решено: их")),
        ResolvedBoth => (mark, l.tr("resolved: both", "решено: оба")),
        ResolvedEdited => (mark, l.tr("resolved: edited", "решено: вручную")),
    }
}
pub(super) fn whole_description(
    kind: vibe_wt::git_client::ConflictFileKind,
    l: UiLang,
) -> Option<&'static str> {
    use vibe_wt::git_client::{ConflictFileKind, ConflictSide};
    Some(match kind {
        ConflictFileKind::ModifyDelete {
            kept_side: ConflictSide::Ours,
        } => l.tr(
            "Modify/delete: theirs deleted the file",
            "Изменение/удаление: их сторона удалила файл",
        ),
        ConflictFileKind::ModifyDelete {
            kept_side: ConflictSide::Theirs,
        } => l.tr(
            "Modify/delete: ours deleted the file",
            "Изменение/удаление: наша сторона удалила файл",
        ),
        ConflictFileKind::Binary => l.tr(
            "Binary conflict: choose a whole file",
            "Двоичный конфликт: выберите файл целиком",
        ),
        ConflictFileKind::Special => l.tr(
            "Special conflict (symlink or submodule): choose a side",
            "Особый конфликт (ссылка или подмодуль): выберите сторону",
        ),
        _ => return None,
    })
}
