#![deny(unsafe_code)]
use super::{
    all_commands::{FileMenuModal, MenuView},
    contribution::{RibbonCommandSpec, RibbonItemKind},
    glyphs::ChromeGlyphs,
    height_plan::HeightPlan,
    ribbon::{COLLAPSE, RibbonFocus::*, RibbonHit as Hit, RibbonState},
    ribbon_tabs::tr,
};
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{
        settings::page_prefs::KeyTipsMode,
        theme::{SyntaxToken, Theme},
        ui::system::wrap::truncate_tail,
    },
};
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::{Modifier, Style},
};
use unicode_width::UnicodeWidthStr;

pub(crate) struct RibbonView<'a> {
    pub area: Rect,
    pub plan: &'a HeightPlan,
    pub theme: &'a Theme,
    pub glyphs: &'a ChromeGlyphs,
    pub lang: UiLang,
    pub filename: &'a str,
    pub tips: KeyTipsMode,
    pub macos_option_no: bool,
}
struct Paint<'a, 'b> {
    view: &'a RibbonView<'b>,
    buf: &'a mut Buffer,
    hits: Vec<(Rect, Hit)>,
}
impl RibbonView<'_> {
    /// Paint after the document. An overlay borrows cells, never rows from the planner.
    pub fn draw(&self, state: &mut RibbonState, buf: &mut Buffer) {
        state.hits.clear();
        if self.area.is_empty() || (!self.plan.tabs && !state.focused()) {
            return;
        }
        let mut paint = Paint {
            view: self,
            buf,
            hits: vec![],
        };
        paint.strip(state);
        let rows = if self.plan.commands == 0 && state.focused() {
            2
        } else {
            self.plan.commands
        };
        state.rows = usize::from(rows.max(1));
        let labels = self.plan.labels || (rows == 2 && self.plan.commands == 0);
        if rows > 0 {
            paint.body(state, rows, labels)
        }
        match state.focus {
            AllCommands | FileMenu { .. } => {
                let view = MenuView {
                    area: self.area,
                    theme: self.theme,
                    lang: self.lang,
                    mac: self.macos_option_no,
                    tabs: &state.tabs,
                    catalog: &state.catalog,
                };
                let items = if let FileMenu { idx } = state.focus {
                    FileMenuModal::draw(&view, idx, paint.buf)
                } else {
                    state.all.draw(&view, paint.buf)
                };
                paint.hits = items.into_iter().map(|(i, r)| (r, Hit::Sub(i))).collect();
            }
            StyleGallery { idx } | Dropdown { sub_idx: idx, .. } => {
                paint.popup(state, idx, rows + 1 + u16::from(labels))
            }
            _ => {}
        }
        state.hits = paint.hits;
    }
}
impl Paint<'_, '_> {
    fn put(&mut self, x: u16, y: u16, text: &str, width: u16, style: Style, hit: Option<Hit>) {
        let area = self.view.area;
        let w = width.min(area.right().saturating_sub(x));
        if w == 0 || y >= area.bottom() {
            return;
        }
        for col in x..x + w {
            self.buf[(col, y)].reset();
        }
        self.buf
            .set_stringn(x, y, " ".repeat(w.into()), w.into(), style);
        self.buf.set_stringn(x, y, text, w.into(), style);
        if let Some(h) = hit {
            self.hits.push((Rect::new(x, y, w, 1), h))
        }
    }
    fn strip(&mut self, s: &RibbonState) {
        let v = self.view;
        let a = v.area;
        let t = v.theme;
        let g = v.glyphs;
        let band = t.editor_text_on(t.ribbon_band());
        let y = a.y;
        self.put(a.x, y, "", a.width, band, None);
        self.put(
            a.x,
            y,
            if s.focused() { "Esc" } else { "F9" },
            3,
            t.key_label_style(),
            Some(Hit::Entry),
        );
        let mut right = a.right();
        for (text, hit) in [(g.list, Hit::Collapse), (g.all_commands, Hit::All)] {
            let w = text.width() as u16 + 1;
            right = right.saturating_sub(w).max(a.x);
            self.put(right, y, text, w, band, Some(hit));
        }
        let mut x = a.x + 4;
        let right = right.saturating_sub(2).max(a.x);
        let room = right.saturating_sub(x) as usize;
        let mut widths = s
            .tabs
            .iter()
            .map(|tab| 4 + tab.label.width())
            .collect::<Vec<_>>();
        let mut total = widths.iter().sum::<usize>();
        for w in widths.iter_mut().rev() {
            if total + v.filename.width() + 1 <= room {
                break;
            }
            total -= *w - 3;
            *w = 3;
        }
        let name_w = room.saturating_sub(total + 1);
        let name = if v.filename.width() > name_w {
            v.filename.rsplit(['/', '\\']).next().unwrap_or_default()
        } else {
            v.filename
        };
        let name = truncate_tail(name, name_w, t.tier());
        self.put(
            right.saturating_sub(name.width() as u16).max(a.x),
            y,
            &name,
            name.width() as u16,
            band,
            None,
        );
        for (i, (tab, w)) in s.tabs.iter().zip(widths).enumerate() {
            if x + w as u16 > right {
                break;
            }
            let active = i == s.active_tab;
            let style = if active && s.focus == TabStrip {
                t.ribbon_active_tab_style().patch(t.ribbon_focused_style())
            } else if active {
                t.ribbon_active_tab_style()
            } else {
                band
            };
            let bracket = active && g.mono;
            let label = if w == 3 {
                String::new()
            } else {
                format!(" {}", tab.label)
            };
            let text = if bracket {
                format!("[ {label}]")
            } else {
                format!("  {label} ")
            };
            self.put(x, y, &text, w as u16, style, Some(Hit::Tab(i)));
            if let Some(key) = tab.keytip
                && (s.focus == TabStrip || (s.focus == Inactive && v.tips != KeyTipsMode::OnEntry))
            {
                self.put(
                    x + 1,
                    y,
                    &key.letter(v.lang).to_string(),
                    1,
                    t.key_label_style(),
                    None,
                )
            }
            x += w as u16;
        }
    }
    fn body(&mut self, s: &RibbonState, rows: u16, labels: bool) {
        let v = self.view;
        let a = v.area;
        let t = v.theme;
        let g = v.glyphs;
        let body = t.editor_text_on(t.ribbon_body());
        let y = a.y + 1;
        for row in 0..rows + u16::from(labels) {
            self.put(a.x, y + row, "", a.width, body, None)
        }
        let tab = s.tab();
        let tips = s.focused() || v.tips == KeyTipsMode::Always;
        let prefix = if tips { 2 } else { 0 };
        let mut x = a.x;
        let mut start = 0;
        for (i, group) in tab.groups.iter().enumerate() {
            let captions: Vec<_> = group.commands.iter().map(|c| self.caption(s, c)).collect();
            // A column shares the widest caption of its rows, plus a trailing space.
            let cells: Vec<_> = captions
                .chunks(s.rows)
                .map(|column| {
                    prefix + column.iter().map(|t| t.width() as u16).max().unwrap_or(0) + 1
                })
                .collect();
            let width = cells.iter().sum::<u16>().max(if labels {
                group.label.width() as u16
            } else {
                0
            });
            let more = i + 1 < tab.groups.len();
            let overflow = g.overflow.width() as u16;
            if width + if more { 1 + overflow } else { 0 } > a.right().saturating_sub(x) {
                self.put(
                    a.right().saturating_sub(overflow).max(a.x),
                    y,
                    g.overflow,
                    overflow,
                    body,
                    Some(Hit::All),
                );
                break;
            }
            let mut col = x;
            for (j, (c, text)) in group.commands.iter().zip(captions).enumerate() {
                let idx = start + j;
                let cell = cells[j / s.rows];
                let row = y + (j % s.rows) as u16;
                let style = if s.focus == (TabBody { item_idx: idx }) {
                    t.ribbon_focused_style()
                } else if c.disabled_reason.is_some() {
                    t.chrome_muted_on(body)
                } else if c.pressed {
                    t.ribbon_toggled_style()
                } else {
                    body
                };
                self.put(col, row, "", cell, style, Some(Hit::Item(idx)));
                let effect = match c.action.rsplit("/").next() {
                    Some("bold") => Modifier::BOLD,
                    Some("italic") => Modifier::ITALIC,
                    Some("strike") if !g.mono => Modifier::CROSSED_OUT,
                    _ => Modifier::empty(),
                };
                self.put(
                    col + prefix,
                    row,
                    &text,
                    text.width() as u16,
                    style.add_modifier(effect),
                    None,
                );
                if tips {
                    self.put(
                        col,
                        row,
                        &c.keytip.letter(v.lang).to_string(),
                        1,
                        t.key_label_style(),
                        None,
                    )
                }
                if (j + 1) % s.rows == 0 {
                    col += cell;
                }
            }
            if labels {
                self.put(
                    x,
                    y + rows,
                    &group.label,
                    width,
                    t.ribbon_group_label_style(),
                    None,
                )
            }
            start += group.commands.len();
            x += width;
            for row in 0..rows + u16::from(labels) {
                self.put(x, y + row, g.divider, 1, t.ribbon_group_label_style(), None)
            }
            x += 1;
        }
    }
    fn caption(&self, s: &RibbonState, c: &RibbonCommandSpec) -> String {
        let v = self.view;
        let g = v.glyphs;
        let Some(entry) = s.catalog.get(c.action) else {
            return String::new();
        };
        let icon = match entry.addr.name() {
            "bold" => tr(v.lang, "B", "Ж"),
            "italic" => tr(v.lang, "I", "К"),
            "strike" if g.mono => super::ribbon_tabs::strike_label(v.lang),
            "strike" => tr(v.lang, "S", "З"),
            "underline" => tr(v.lang, "U", "Ч"),
            "spoiler" => "‖",
            "code" => "‹›",
            "list.bullet" => "•",
            "list.numbered" => "№",
            "list.task" => g.unchecked,
            "task.toggle" => g.checked,
            "insert.hr" => "──",
            "outdent" => g.outdent,
            "indent" => g.indent,
            "undo" => g.undo,
            "redo" => g.redo,
            "toggle.marks" => "¶",
            "find" if c.kind == RibbonItemKind::SplitButton => {
                return format!("{} {}", g.find, tr(v.lang, "Find", "Найти"))
                    .trim_start()
                    .to_owned();
            }
            "goto" if c.keytip.physical == 'G' && entry.addr.group() == "vibe.markdown.editor" => {
                g.list
            }
            "toggle.lock" => {
                if c.pressed {
                    g.locked
                } else {
                    g.unlocked
                }
            }
            "width.focus" => "−/+",
            _ => "",
        };
        let label = if icon.is_empty() {
            super::ribbon_tabs::short_label(v.lang, entry.addr.name())
                .unwrap_or_else(|| entry.label(v.lang))
        } else {
            icon
        };
        let menu = matches!(c.kind, RibbonItemKind::Gallery | RibbonItemKind::Menu);
        let bracket = g.mono && c.pressed && entry.addr.name() != "toggle.lock";
        if bracket {
            format!("[{label}]")
        } else if menu {
            format!("{label} {}", g.list)
        } else {
            label.to_owned()
        }
    }
    fn popup(&mut self, s: &RibbonState, idx: usize, offset: u16) {
        let v = self.view;
        let a = v.area;
        let t = v.theme;
        let mode = matches!(
            s.focus,
            Dropdown {
                item_idx: COLLAPSE,
                ..
            }
        );
        let gallery = matches!(s.focus, StyleGallery { .. });
        let children = s.children();
        let count = if mode { 4 } else { children.len() };
        let width = 28.min(a.width);
        let x = if mode { a.right() - width } else { a.x };
        let y = a.y + offset.min(a.height.saturating_sub(count as u16));
        let tokens = [
            SyntaxToken::Heading,
            SyntaxToken::Keyword,
            SyntaxToken::Type,
            SyntaxToken::Function,
            SyntaxToken::Constant,
            SyntaxToken::String,
        ];
        for i in 0..count {
            let (key, label) = if mode {
                let (en, ru) = [
                    ("Full", "Полная"),
                    ("Compact", "Компактная"),
                    ("Tabs", "Вкладки"),
                    ("Hidden", "Скрытая"),
                ][i];
                ((i + 1).to_string(), tr(v.lang, en, ru).to_owned())
            } else {
                let c = &children[i];
                let label = if gallery && i > 0 {
                    format!("{} {i}", tr(v.lang, "Heading", "Заголовок"))
                } else if gallery {
                    tr(v.lang, "Normal", "Обычный").into()
                } else {
                    s.catalog
                        .get(c.action)
                        .map(|e| e.label(v.lang).into())
                        .unwrap_or_default()
                };
                (c.keytip.letter(v.lang).to_string(), label)
            };
            let mut style = t.editor_text_on(t.ribbon_body());
            if gallery && i > 0 {
                style = style
                    .patch(t.syntax_style(tokens[i - 1]))
                    .add_modifier(Modifier::BOLD)
            }
            if idx == i {
                style = style.patch(t.ribbon_focused_style())
            }
            self.put(
                x,
                y + i as u16,
                &format!("  {label}"),
                width,
                style,
                Some(Hit::Sub(i)),
            );
            self.put(x, y + i as u16, &key, 1, t.key_label_style(), None);
        }
    }
}
