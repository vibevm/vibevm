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
#[path = "source_editor_overlay.rs"]
mod overlay;
