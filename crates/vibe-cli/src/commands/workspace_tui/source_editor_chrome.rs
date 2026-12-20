#![deny(unsafe_code)]

use super::*;
use crate::commands::tree::tui::{
    theme::Tier,
    ui::system::{
        hint_bar::McKeyBar,
        modal::{ListRow, MenuItem, Modal, ModalBlock, ModalKind, ModalSpec},
    },
};
use ratatui_core::style::{Color, Style};

use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

fn truncate_left(title: &str, width: usize, tier: Tier) -> String {
    if title.width() <= width {
        return title.to_owned();
    }
    let marker = if tier == Tier::T0 { "..." } else { "…" };
    let mut remaining = width.saturating_sub(marker.width());
    let mut start = title.len();
    for (index, g) in title.grapheme_indices(true).rev() {
        let Some(rest) = remaining.checked_sub(g.width()) else {
            break;
        };
        remaining = rest;
        start = index;
    }
    format!("{marker}{}", &title[start..])
}

fn row(buf: &mut Buffer, area: Rect, y: u16, text: &str, style: Style) {
    for x in area.x..area.right() {
        buf[(x, y)].reset();
        buf[(x, y)].set_style(style);
    }
    buf.set_stringn(area.x, y, text, usize::from(area.width), style);
}

impl SourceEditor {
    pub(super) fn draw_chrome(
        &mut self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        label: &dyn Fn(&str, &str) -> String,
    ) -> Rect {
        let dirty = if self.is_dirty() { "* " } else { "" };
        let plain = if self.plain_only {
            "[PLAIN >10 MiB] "
        } else {
            ""
        };
        let width = usize::from(area.width).saturating_sub(dirty.width() + plain.width());
        let title = truncate_left(&self.title, width, theme.tier());
        row(
            buf,
            area,
            area.y,
            &format!("{dirty}{plain}{title}"),
            theme.panel(),
        );
        let mut body = Rect::new(area.x, area.y + 1, area.width, area.height - 1);
        if body.height > 0 {
            body.height -= 1;
            let l = self.lang;
            let mut slots = [
                (
                    label("save", "F2"),
                    l.tr("Save", "Сохранить"),
                    l.tr("Save", "Сохр."),
                ),
                (
                    label("find", "F7"),
                    l.tr("Find", "Поиск"),
                    l.tr("Find", "Поиск"),
                ),
                (
                    label("menu", "F9"),
                    l.tr("Menu", "Меню"),
                    l.tr("Menu", "Меню"),
                ),
                (
                    label("close", "F10"),
                    l.tr("Close", "Закрыть"),
                    l.tr("Close", "Закрыть"),
                ),
            ];
            if slots[3].0 == "Esc" {
                slots[3].0.clear();
            }
            let bar = Rect::new(area.x, body.bottom(), area.width, 1);
            for hit in McKeyBar::paint(bar, &slots, theme, buf) {
                let code = K::F([2, 7, 9, 10][hit.original_index]);
                self.key_hits.push((
                    Rect::new(hit.x, bar.y, hit.width, 1),
                    KeyEvent::new(code, M::NONE),
                ));
            }
        }
        if body.height > 0 {
            body.height -= 1;
            let doc = self.document();
            let pos = self.position();
            let language = self.syntax_status_label(theme.tier() == Tier::T0);
            let eol = doc.eol().label();
            let sep = if theme.tier() == Tier::T0 { "|" } else { "·" };
            let status = format!(
                "{language} {sep} {} {sep} {eol} {sep} {} {} {sep} {}",
                doc.encoding().encoding.name(),
                doc.len_lines(),
                self.lang.line_unit(doc.len_lines()),
                self.lang.editor_location(pos.line + 1, pos.col + 1)
            );
            let status = truncate_left(&status, area.width.into(), theme.tier());
            row(buf, area, body.bottom(), &status, theme.panel());
        }
        self.draw_prompt(body, buf, theme)
    }
    pub(super) fn draw_prompt(&self, area: Rect, buf: &mut Buffer, theme: &Theme) -> Rect {
        let mut body = area;
        if body.height > 0 {
            match &self.overlay {
                Some(SourceOverlay::Find {
                    query,
                    replace,
                    focus_replace,
                    match_index,
                    match_total,
                    ..
                }) => {
                    body.height -= 1;
                    render_search_bar(
                        Rect::new(area.x, body.bottom(), area.width, 1),
                        buf,
                        theme,
                        self.lang,
                        SearchBarView {
                            query,
                            replace: replace.as_deref(),
                            focus_replace: *focus_replace,
                            current: *match_index,
                            total: *match_total,
                        },
                    );
                }
                Some(SourceOverlay::Goto { input }) => {
                    body.height -= 1;
                    row(
                        buf,
                        area,
                        body.bottom(),
                        &format!(
                            "{} {input}",
                            self.lang.tr("Go to line:", "Перейти к строке:")
                        ),
                        theme.panel(),
                    );
                }
                _ => {}
            }
        }
        body
    }

    pub(super) fn draw_menu(
        &self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        selected: usize,
        label: &dyn Fn(&str, &str) -> String,
    ) {
        let title = self.lang.tr(" Actions ", " Действия ");
        let names = [
            "save",
            "find",
            "replace",
            "goto.line",
            "duplicate.line",
            "back",
            "forward",
            "last.edit.location",
            "toggle.wrap",
            "toggle.zen",
            "toggle.minimap",
        ];
        let rows: Vec<_> = MENU
            .iter()
            .enumerate()
            .map(|(i, &(en, ru, _, _))| {
                let text = self.lang.tr(en, ru);
                if let Some((title, keys)) = text.split_once(" (")
                    && let Some(name) = names.get(i)
                {
                    format!(
                        "{}{title} ({})",
                        if *name == "toggle.zen" && self.zen {
                            "[x] "
                        } else {
                            ""
                        },
                        label(name, keys.trim_end_matches(')'))
                    )
                } else {
                    text.to_string()
                }
            })
            .collect();
        let items = rows
            .iter()
            .enumerate()
            .map(|(i, row)| {
                let (label, key) = row.split_at(row.find(" (").unwrap_or(row.len()));
                MenuItem {
                    group: None,
                    label,
                    key: key.trim(),
                    danger: false,
                    active: i == selected,
                }
            })
            .collect();
        choices(
            area,
            buf,
            theme,
            title,
            ModalKind::Menu,
            ModalBlock::MenuItems(items),
        );
    }

    pub(in super::super) fn draw_choices(
        &self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        selected: usize,
        title: &'static str,
        labels: &[&str],
    ) {
        let rows = labels
            .iter()
            .enumerate()
            .map(|(i, label)| ListRow {
                label,
                active: i == selected,
            })
            .collect();
        choices(
            area,
            buf,
            theme,
            title,
            ModalKind::List,
            ModalBlock::ListRows(rows),
        );
    }
}

fn choices(
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
    title: &str,
    kind: ModalKind,
    block: ModalBlock<'_>,
) {
    Modal::paint(
        area,
        &ModalSpec {
            kind,
            title: title.trim(),
            blocks: vec![block],
            buttons: vec![],
            focused_button: 0,
            max_width: 54,
            max_height: 24,
            hint_entries: vec![],
        },
        theme,
        buf,
    );
}

pub(super) fn fill_gaps(area: Rect, buf: &mut Buffer, theme: &Theme) {
    if let Some(bg) = theme.surface().bg {
        for y in area.y..area.bottom() {
            for x in area.x..area.right() {
                let cell = &mut buf[(x, y)];
                if cell.bg == Color::Reset {
                    cell.set_bg(bg);
                }
            }
        }
    }
}

use super::super::source_editor_syntax::{SOURCE_SYNTAX_ACTIONS, SourceSyntaxActionMeta};
const LANG: &SourceSyntaxActionMeta = &SOURCE_SYNTAX_ACTIONS[0];
const MENU: [(&str, &str, K, M); 12] = [
    (
        "Save (F2 / Ctrl+S)",
        "Сохранить (F2 / Ctrl+S)",
        K::Char('s'),
        M::CONTROL,
    ),
    (
        "Find (F7 / Ctrl+F)",
        "Поиск (F7 / Ctrl+F)",
        K::Char('f'),
        M::CONTROL,
    ),
    (
        "Replace (Ctrl+R)",
        "Замена (Ctrl+R)",
        K::Char('r'),
        M::CONTROL,
    ),
    (
        "Go to line (Ctrl+G)",
        "Перейти к строке (Ctrl+G)",
        K::Char('g'),
        M::CONTROL,
    ),
    (
        "Duplicate line (Ctrl+D)",
        "Дублировать строку (Ctrl+D)",
        K::Char('d'),
        M::CONTROL,
    ),
    ("Back (Alt+Left)", "Назад (Alt+Left)", K::Left, M::ALT),
    (
        "Forward (Alt+Right)",
        "Вперёд (Alt+Right)",
        K::Right,
        M::ALT,
    ),
    (
        "Last edit location (Alt+E)",
        "Место последней правки (Alt+E)",
        K::Char('e'),
        M::ALT,
    ),
    (
        "Toggle wrap (Alt+Z)",
        "Перенос строк (Alt+Z)",
        K::Char('z'),
        M::ALT,
    ),
    (
        "Toggle Editor Zen (F12)",
        "Режим дзен (F12)",
        K::F(12),
        M::NONE,
    ),
    (
        "Minimap (Alt+V)",
        "Мини-карта (Alt+V)",
        K::Char('v'),
        M::ALT,
    ),
    (LANG.name_en, LANG.name_ru, K::Null, M::NONE),
];
impl SourceEditor {
    pub(super) fn refresh_matches(&mut self, preview: bool) {
        let Some(SourceOverlay::Find {
            query,
            origin_pos,
            origin_char,
            match_index,
            match_total,
            ..
        }) = &mut self.overlay
        else {
            return;
        };
        let rope = self.widget.document().rope();
        let opts = SearchOptions::default();
        if preview {
            self.last_match = None;
        }
        if query.is_empty() {
            *match_total = 0;
            *match_index = None;
            self.last_match = None;
            let pos = *origin_pos;
            if preview {
                self.restore_position(pos);
            }
            self.clear_search_markers();
            return;
        }
        if self.plain_only {
            let hit = search::find_next(rope, query, 0, opts).ok().flatten();
            *match_total = usize::from(hit.is_some());
            *match_index = self.last_match.filter(|_| hit.is_some()).map(|_| 1);
            return;
        }
        if preview {
            self.last_match = search::find_next(rope, query, *origin_char, opts)
                .ok()
                .flatten()
                .map(|hit| hit.start);
        }
        let hits = search::find_all(rope, query, opts).unwrap_or_default();
        self.search_ranges = Arc::new(hits.iter().map(|hit| hit.start..hit.end).collect());
        self.active_search_range = self
            .search_ranges
            .iter()
            .find(|r| Some(r.start) == self.last_match)
            .cloned();
        self.search_hit_lines.clear();
        self.search_hit_lines
            .extend(hits.iter().map(|hit| rope.char_to_line(hit.start)));
        self.search_hit_lines.dedup();
        self.active_search_line = self.last_match.map(|at| rope.char_to_line(at));
        *match_total = hits.len();
        *match_index = self
            .last_match
            .and_then(|at| hits.iter().position(|hit| hit.start == at))
            .map(|i| i + 1);
        if preview {
            let origin = *origin_pos;
            if let Some(at) = self.last_match {
                self.jump(at);
            } else {
                self.restore_position(origin);
            }
        }
        self.sync_search_markers();
    }
    fn find(&mut self, query: &str, replacement: Option<&str>, all: bool, backward: bool) -> bool {
        let opts = SearchOptions::default();
        let rope = self.document().rope();
        if all {
            if let Some(text) = replacement
                && let Ok((result, count)) = search::replace_all(rope, query, text, opts)
                && count > 0
            {
                self.replace(0..self.document().len_chars(), &result);
            }
            return false;
        }
        let cursor = self.widget.selections().primary().head;
        let start = cursor + usize::from(replacement.is_none() && self.last_match == Some(cursor));
        let hit = if backward {
            search::find_prev(rope, query, cursor, opts)
        } else {
            search::find_next(rope, query, start, opts)
        };
        if let Ok(Some(hit)) = hit {
            if let Some(text) = replacement
                && hit.start == cursor
            {
                self.replace(hit, text);
            } else {
                self.last_match = Some(hit.start);
                self.jump(hit.start);
                return true;
            }
        }
        false
    }
    pub(super) fn overlay_key(
        &mut self,
        mut overlay: SourceOverlay,
        key: KeyEvent,
    ) -> SourceEditorOutcome {
        if key.code == K::Esc {
            if let SourceOverlay::Find {
                origin_pos,
                checkpoint_recorded,
                mutated,
                ..
            } = overlay
            {
                if !mutated {
                    self.restore_position(origin_pos);
                }
                if !checkpoint_recorded {
                    self.pending_nav_checkpoint = None;
                }
                self.last_match = None;
                self.clear_search_markers();
            }
            return Keep;
        }
        let mut preview = false;
        let revision = self.revision();
        match &mut overlay {
            SourceOverlay::LanguagePicker { selected } => {
                self.language_key(*selected, key.code);
                return Keep;
            }
            SourceOverlay::Menu { selected } => match key.code {
                K::F(9) => return Keep,
                K::Up => *selected = (*selected + MENU.len() - 1) % MENU.len(),
                K::Down => *selected = (*selected + 1) % MENU.len(),
                K::Enter => {
                    let (_, _, code, mods) = MENU[*selected];
                    if code == K::F(12) {
                        return ToggleZen;
                    }
                    if code == K::Null {
                        self.overlay = Some(SourceOverlay::LanguagePicker { selected: 0 });
                        return Keep;
                    }
                    return self.handle_key(KeyEvent::new(code, mods));
                }
                _ => {}
            },
            SourceOverlay::Goto { input } => match key.code {
                K::Char(c) if c.is_ascii_digit() => input.push(c),
                K::Backspace => {
                    input.pop();
                }
                K::Enter => {
                    if let Ok(n) = input.parse::<usize>() {
                        self.pending_nav_checkpoint = Some(self.position());
                        self.restore_position(EditorPosition {
                            line: n.saturating_sub(1),
                            col: 0,
                            ..self.position()
                        });
                        self.reveal_cursor();
                        return Keep;
                    }
                }
                _ => {}
            },
            SourceOverlay::Find {
                query,
                replace,
                focus_replace,
                origin_pos,
                checkpoint_recorded,
                ..
            } => match (key.code, key.modifiers) {
                (K::Tab, _) if replace.is_some() => *focus_replace = !*focus_replace,
                (K::F(2), _) | (K::Char('s'), M::CONTROL) => {
                    self.overlay = Some(overlay);
                    return Save;
                }
                (K::F(10), _) => {
                    self.clear_search_markers();
                    return self.close();
                }
                (K::Enter | K::F(3) | K::Up, _) => {
                    let backward = key.code == K::Up
                        || (key.code == K::F(3) && key.modifiers.contains(M::SHIFT));
                    let replacement = if key.code == K::Enter {
                        replace.as_deref()
                    } else {
                        None
                    };
                    if self.find(query, replacement, false, backward) && !*checkpoint_recorded {
                        self.pending_nav_checkpoint = Some(*origin_pos);
                        *checkpoint_recorded = true;
                    }
                }
                (K::Char('a'), M::ALT) if replace.is_some() => {
                    self.find(query, replace.as_deref(), true, false);
                }
                (code @ (K::Char(_) | K::Backspace), M::NONE | M::SHIFT) => {
                    let field = if *focus_replace {
                        replace.as_mut().unwrap_or(query)
                    } else {
                        preview = true;
                        query
                    };
                    match code {
                        K::Char(c) => field.push(c),
                        K::Backspace => {
                            field.pop();
                        }
                        _ => {}
                    }
                }
                _ => {}
            },
        }
        if let SourceOverlay::Find { mutated, .. } = &mut overlay {
            *mutated |= self.revision() != revision;
        }
        self.overlay = Some(overlay);
        self.refresh_matches(preview);
        Keep
    }
}
