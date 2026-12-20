#![deny(unsafe_code)]
use super::{
    all_commands::{FileMenuModal, MenuView},
    contribution::RibbonItemKind,
    glyphs::ChromeGlyphs,
    height_plan::HeightPlan,
    ribbon::{COLLAPSE, RibbonFocus::*, RibbonHit as Hit, RibbonState},
    ribbon_tabs::{caption, style_name, submenu, tr},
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
            if s.focused() {
                t.key_label_style()
            } else {
                t.key_label_muted_style()
            },
            Some(Hit::Entry),
        );
        self.put(
            a.x + 3,
            y,
            g.divider,
            1,
            t.page_mark().patch(t.ribbon_band()),
            None,
        );
        let mut x = a.x + 4;
        let dirty = if !s.toggles.is_dirty {
            ""
        } else if g.mono {
            " *"
        } else {
            " ●"
        };
        let right = a.right().saturating_sub(4 + dirty.width() as u16).max(a.x);
        self.put(right, y, dirty, dirty.width() as u16, band, None);
        self.put(
            a.right().saturating_sub(2).max(a.x),
            y,
            g.list,
            2,
            band,
            Some(Hit::Collapse),
        );
        let room = right.saturating_sub(x) as usize;
        let all = format!(
            " {} {} ",
            g.all_commands,
            tr(v.lang, "All commands", "Все команды")
        );
        let mut all_w = all.width();
        let mut widths = s
            .tabs
            .iter()
            .map(|tab| 4 + tab.label.width())
            .collect::<Vec<_>>();
        let mut total = widths.iter().sum::<usize>();
        let reserve = v.filename.width().min(12) + 1;
        if total + all_w + reserve > room {
            all_w = g.all_commands.width() + 2;
        }
        total += all_w;
        for w in widths.iter_mut().rev() {
            if total + reserve <= room {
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
                && (w == 3
                    || s.focus == TabStrip
                    || (s.focus == Inactive && v.tips != KeyTipsMode::OnEntry))
            {
                self.put(
                    x + 1,
                    y,
                    &key.letter(v.lang).to_string(),
                    1,
                    if s.focused() {
                        t.key_label_style()
                    } else {
                        t.key_label_muted_style()
                    },
                    None,
                )
            }
            x += w as u16;
        }
        if x + all_w as u16 <= right {
            self.put(x, y, &all, all_w as u16, band, Some(Hit::All));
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
        let tips = matches!(s.focus, TabBody { .. })
            || (s.focus == Inactive && v.tips == KeyTipsMode::Always);
        let mut start = 0;
        let mut groups = Vec::new();
        for group in &tab.groups {
            let mut cells = Vec::new();
            let mut ends = [0u16; 2];
            let first = group
                .commands
                .first()
                .map_or("", |c| c.action.rsplit('/').next().unwrap_or_default());
            let split = match first {
                "paste" if group.commands.len() == 5 => 2,
                "bold" => 4,
                "last.edit.location" => 1,
                "find" if tab.physical() == Some('H') => 1,
                _ => group.commands.len().div_ceil(2),
            };
            for (j, c) in group.commands.iter().enumerate() {
                let gallery = c.kind == RibbonItemKind::Gallery && rows == 2 && a.width >= 105;
                let children = if gallery { submenu(c.action) } else { vec![] };
                for k in 0..if gallery { 6 } else { 1 } {
                    let row = if first == "find" && tab.physical() == Some('H') && j == 2 {
                        0
                    } else if gallery {
                        usize::from(k >= 3)
                    } else {
                        usize::from(rows == 2 && j >= split)
                    };
                    let child = children.get(k);
                    let pressed = s.toggles.pressed(child.unwrap_or(c));
                    let mut text = if gallery {
                        if k == 5 {
                            if g.mono { "..." } else { "…" }.into()
                        } else {
                            style_name(v.lang, k)
                        }
                    } else {
                        caption(v, s, c)
                    };
                    if pressed && g.mono && k != 5 {
                        text = format!("[{text}]");
                    }
                    let width = text.width() as u16
                        + if rows == 2
                            && (105..=124).contains(&a.width)
                            && tab.physical() == Some('H')
                        {
                            2
                        } else {
                            3
                        };
                    cells.push((
                        start + j,
                        c,
                        text,
                        ends[row],
                        row as u16,
                        width,
                        gallery.then_some(k),
                        pressed,
                    ));
                    ends[row] += width;
                }
            }
            let width = ends[0].max(ends[1]).max(if labels {
                group.label.width() as u16
            } else {
                0
            });
            let priority = match (tab.physical(), first) {
                (Some('H' | 'K'), "paste") => 3,
                (Some('H'), "find") | (Some('K'), "last.edit.location") => 2,
                (_, "styles.gallery") => 1,
                _ => 0,
            };
            groups.push((priority, width, group, cells));
            start += group.commands.len();
        }
        let overflow = g.overflow.width() as u16;
        let mut budget = a.width.saturating_sub(1);
        let more = groups.iter().map(|g| g.1 + 1).sum::<u16>() > budget;
        if more {
            budget = budget.saturating_sub(overflow);
            self.put(
                a.right().saturating_sub(overflow).max(a.x),
                y,
                g.overflow,
                overflow,
                body,
                Some(Hit::All),
            );
        }
        let mut order: Vec<_> = (0..groups.len()).collect();
        order.sort_by_key(|&i| groups[i].0);
        let mut show = vec![false; groups.len()];
        for i in order {
            let w = groups[i].1 + 1;
            if w <= budget {
                show[i] = true;
                budget -= w;
            }
        }
        let mut x = a.x + 1;
        for (i, (_, width, group, cells)) in groups.into_iter().enumerate() {
            if !show[i] {
                continue;
            }
            for (idx, c, text, dx, dy, cell, style_idx, pressed) in cells {
                let col = x + dx;
                let row = y + dy;
                let mut style = if c.disabled_reason.is_some() {
                    t.chrome_muted_on(body)
                } else if pressed {
                    t.ribbon_toggled_style()
                } else {
                    body
                };
                if let Some(k @ 1..=4) = style_idx {
                    style = style
                        .patch(t.syntax_style(
                            [
                                SyntaxToken::Heading,
                                SyntaxToken::Keyword,
                                SyntaxToken::Type,
                                SyntaxToken::Function,
                            ][k - 1],
                        ))
                        .add_modifier(Modifier::BOLD);
                }
                if s.focus == (TabBody { item_idx: idx }) && style_idx.is_none_or(|k| k == 5) {
                    style = style.patch(t.ribbon_focused_style());
                }
                let hit = match style_idx {
                    Some(k @ 0..=4) => Hit::Style(k),
                    _ => Hit::Item(idx),
                };
                self.put(col, row, "", cell, style, Some(hit));
                let effect = match c.action.rsplit('/').next() {
                    Some("bold") => Modifier::BOLD,
                    Some("italic") => Modifier::ITALIC,
                    Some("strike") if !g.mono => Modifier::CROSSED_OUT,
                    _ => Modifier::empty(),
                };
                self.put(
                    col + 2,
                    row,
                    &text,
                    cell - 2,
                    style.add_modifier(effect),
                    None,
                );
                if tips && style_idx.is_none_or(|k| k == 5) {
                    self.put(
                        col,
                        row,
                        &c.keytip.letter(v.lang).to_string(),
                        1,
                        if s.focused() {
                            t.key_label_style()
                        } else {
                            t.key_label_muted_style()
                        },
                        None,
                    );
                }
                if matches!(style_idx, Some(1 | 2 | 4)) && !g.mono {
                    self.put(col, row, "·", 1, t.ribbon_group_label_style(), None);
                }
            }
            if labels {
                self.put(
                    x + (width - group.label.width() as u16) / 2,
                    y + rows,
                    &group.label,
                    group.label.width() as u16,
                    t.ribbon_group_label_style(),
                    None,
                );
            }
            x += width;
            for row in 0..rows + u16::from(labels) {
                self.put(x, y + row, g.divider, 1, t.ribbon_group_label_style(), None);
            }
            x += 1;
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
                    match c.action {
                        "action://vibe.editor.shell/width.focus" => [
                            "66",
                            "78",
                            "100",
                            tr(v.lang, "Fit to window", "По ширине окна"),
                        ][i]
                            .into(),
                        "action://vibe.editor.shell/margins.menu" => [
                            tr(v.lang, "Normal 4/4/1/1", "Обычные 4/4/1/1"),
                            tr(v.lang, "Narrow 2/2/1/1", "Узкие 2/2/1/1"),
                            tr(v.lang, "Wide 8/8/1/1", "Широкие 8/8/1/1"),
                            tr(v.lang, "Compact", "Компактный вид"),
                        ][i]
                            .into(),
                        _ => s
                            .catalog
                            .get(c.action)
                            .map(|e| e.label(v.lang).into())
                            .unwrap_or_default(),
                    }
                };
                (c.keytip.letter(v.lang).to_string(), label)
            };
            let mut style = t.editor_text_on(t.ribbon_body());
            if gallery && i > 0 {
                style = style
                    .patch(t.syntax_style(tokens[i - 1]))
                    .add_modifier(Modifier::BOLD)
            }
            let mut label = label;
            if gallery && s.toggles.pressed(&children[i]) {
                style = style.patch(t.ribbon_toggled_style());
                if v.glyphs.mono {
                    label = format!("[{label}]");
                }
            }
            if v.glyphs.mono {
                label = super::glyphs::ascii_chrome(&label);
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
