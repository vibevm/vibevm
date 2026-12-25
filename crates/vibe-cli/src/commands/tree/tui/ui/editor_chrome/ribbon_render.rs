#![deny(unsafe_code)]
use super::{
    all_commands::{FileMenuModal, MenuView},
    contribution::RibbonItemKind,
    glyphs::ChromeGlyphs,
    height_plan::HeightPlan,
    ribbon::{RibbonFocus::*, RibbonHit as Hit, RibbonState},
    ribbon_tabs::{caption, style_name, submenu, tr},
};
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{
        settings::page_prefs::KeyTipsMode,
        theme::{Theme, Tier},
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
pub(super) struct Paint<'a, 'b> {
    pub(super) view: &'a RibbonView<'b>,
    buf: &'a mut Buffer,
    pub(super) hits: Vec<(Rect, Hit)>,
}
impl RibbonState {
    pub(super) fn focused_item(&self) -> Option<usize> {
        match self.focus {
            TabBody { item_idx } | Dropdown { item_idx, .. } => Some(item_idx),
            StyleGallery { .. } => Some(self.gallery()),
            _ => None,
        }
    }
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
            FileMenu { idx } => {
                let view = MenuView {
                    area: self.area,
                    theme: self.theme,
                    lang: self.lang,

                    tabs: &state.tabs,
                    catalog: &state.catalog,
                };
                let items = FileMenuModal::draw(&view, idx, paint.buf);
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
    pub(super) fn put(
        &mut self,
        x: u16,
        y: u16,
        text: &str,
        width: u16,
        style: Style,
        hit: Option<Hit>,
    ) {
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
            if s.focused() || t.tier() == Tier::T1 {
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
        } else {
            g.ribbon_icon(" ●", " *")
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
        let mut total = widths.iter().sum::<usize>()
            + usize::from(s.tabs.iter().any(|t| t.physical() == Some('J')));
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
        let name = truncate_tail(name, name_w, if g.ascii() { Tier::T0 } else { t.tier() });
        self.put(
            right.saturating_sub(name.width() as u16).max(a.x),
            y,
            &name,
            name.width() as u16,
            band,
            None,
        );
        for (i, (tab, w)) in s.tabs.iter().zip(widths).enumerate() {
            if tab.physical() == Some('J') {
                self.put(
                    x,
                    y,
                    g.divider,
                    1,
                    t.page_mark().patch(t.ribbon_band()),
                    None,
                );
                x += 1;
            }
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
                    if s.focused() || t.tier() == Tier::T1 {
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
            if s.focus == TabStrip {
                self.put(x, y, tr(v.lang, "Q", "Й"), 1, t.key_label_style(), None);
            }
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
        let focused = s.focused_item();
        // Reserve the keytip cell, but drop the extra leading gutter when icons are wider.
        let gutter = u16::from(
            !(tab.physical() == Some('H') && (g.ascii() || g.undo.is_empty() || rows == 1)),
        );
        let measure = |compact: bool, extras: bool| {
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
                    "paste" if tab.physical() == Some('H') => 2,
                    "paste" => 3,
                    "bold" => 4,
                    "last.edit.location" | "goto.open" => 1,
                    "table.row.above" => 2,
                    "list.bullet" => 4,
                    "find" if tab.physical() == Some('H') => 1,
                    _ => group.commands.len().div_ceil(2),
                };
                let editing = first == "find" && tab.physical() == Some('H');
                for pos in 0..group.commands.len() {
                    let j = if editing { [0, 2, 1][pos] } else { pos };
                    let c = &group.commands[j];
                    // Move optional variants to All Commands before losing a core group.
                    if !extras
                        && focused != Some(start + j)
                        && match c.action.rsplit('/').next() {
                            Some(
                                "copy.with.context"
                                | "paste.plain"
                                | "preview.quote_selection"
                                | "gutter.copy.abs"
                                | "gutter.copy.rel"
                                | "gutter.copy.remote_url",
                            ) => true,
                            Some("underline" | "spoiler") => compact && (rows == 1 || g.mono),
                            Some("task.toggle") => compact && rows == 1,
                            Some("list.task" | "toggle.marks") => compact && rows == 1 && g.mono,
                            _ => false,
                        }
                    {
                        continue;
                    }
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
                        let pressed =
                            c.disabled_reason.is_none() && s.toggles.pressed(child.unwrap_or(c));
                        let arrow = editing && j == 2;
                        if arrow && !g.mono {
                            ends[row] -= 1;
                        }
                        let mut text = if gallery {
                            if k == 5 {
                                g.list.into()
                            } else {
                                style_name(v.lang, k)
                            }
                        } else {
                            let name = c.action.rsplit('/').next().unwrap_or_default();
                            match name {
                                "clear.formatting" if compact && !(g.mono && rows == 2) => {
                                    g.ribbon_icon("⊘", "x").into()
                                }
                                "insert.hr" if compact => g.ribbon_icon("──", "--").into(),
                                "quote" if compact => ">".into(),
                                "undo" if compact && g.undo.is_empty() => "^Z".into(),
                                "redo" if compact && g.redo.is_empty() => "^Y".into(),
                                "duplicate.line" if compact => {
                                    tr(v.lang, "Copy line", "Дубль").into()
                                }
                                "delete.line" if compact => tr(v.lang, "Delete", "Удалить").into(),
                                "move.line.up" if compact => tr(v.lang, "Up", "Вверх").into(),
                                "move.line.down" if compact => tr(v.lang, "Down", "Вниз").into(),
                                "goto.line" if compact => tr(v.lang, "Go to", "К строке").into(),
                                _ => caption(v, s, c),
                            }
                        };
                        if pressed && g.mono && k != 5 {
                            text = format!("[{text}]");
                        }
                        // A focused mono button borrows the preceding spacer for its tip.
                        // Reserve it explicitly at row starts; keep the spacer before Find’s arrow.
                        if g.mono && gutter == 0 && ends[row] == 0 && !(gallery && k < 5) {
                            ends[row] += 1;
                        }
                        let width = text.width() as u16 + if gallery && k < 5 { 1 } else { 2 };
                        cells.push((
                            start + j,
                            c,
                            text,
                            ends[row],
                            row as u16,
                            gallery.then_some(k),
                            pressed,
                        ));
                        ends[row] += width;
                    }
                }
                let width = (ends[0].max(ends[1]) + gutter).max(if labels {
                    group.label.width() as u16 + 2
                } else {
                    0
                });
                let priority = match (tab.physical(), first) {
                    (Some('H' | 'K'), "paste") => 3,
                    (Some('H'), "find") | (Some('K'), "last.edit.location") => 2,
                    (Some('K'), "find") => 1,
                    (Some('L'), "toggle.lock") => 0,
                    (Some('L'), "spacing.menu") => 2,
                    (Some('L'), "layout.save.default") => 3,
                    (Some('L'), _) | (_, "styles.gallery") => 1,
                    _ => 0,
                };
                let active =
                    focused.is_some_and(|i| (start..start + group.commands.len()).contains(&i));
                groups.push((if active { 0 } else { priority + 1 }, width, group, cells));
                start += group.commands.len();
            }
            groups
        };
        let mut full = measure(false, true);
        if full.iter().map(|g| g.1 + 1).sum::<u16>() > a.width {
            full = measure(false, false)
        }
        let compact = full.iter().map(|g| g.1 + 1).sum::<u16>() > a.width
            && matches!(tab.physical(), Some('H' | 'K'));
        let (mut groups, original) = if compact {
            (measure(true, false), Some(full))
        } else {
            (full, None)
        };
        let overflow = g.overflow.width() as u16;
        let mut budget = a.width;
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
            } else if groups[i].0 == 0 {
                // A single oversized group: keep the focused command in the viewport.
                let cells = &mut groups[i].3;
                cells.retain(|c| Some(c.0) == focused && c.5.is_none_or(|k| k == 5));
                for cell in cells {
                    cell.3 = 0;
                }
                show[i] = true;
                budget = 0;
            } else if matches!(tab.physical(), Some('H' | 'K')) {
                break;
            }
        }
        // Spend leftover space on full captions before falling back to symbols.
        if let Some(full) = original {
            for i in (0..groups.len()).rev() {
                if show[i]
                    && full[i].1 <= groups[i].1 + budget
                    && groups[i].1 + 1 <= a.width.saturating_sub(if more { overflow } else { 0 })
                {
                    budget = budget + groups[i].1 - full[i].1;
                    groups[i] = full[i].clone();
                }
            }
        }
        let mut x = a.x;
        for (i, (_, width, group, cells)) in groups.into_iter().enumerate() {
            if !show[i] {
                continue;
            }
            let mut trailing = Vec::new();
            for (idx, c, mut text, dx, dy, style_idx, pressed) in cells {
                let col = x + dx;
                let row = y + dy;
                let mut style = if c.disabled_reason.is_some() {
                    t.chrome_muted_on(body)
                } else if pressed {
                    t.ribbon_toggled_style()
                } else {
                    body
                };
                if let Some(k @ 0..=4) = style_idx
                    && c.disabled_reason.is_none()
                {
                    style = gallery_style(t, style, k);
                    if pressed && t.tier() == Tier::T1 {
                        style = style.add_modifier(Modifier::REVERSED);
                    }
                }
                let mono_focus =
                    g.mono && matches!(s.focus, TabBody { item_idx } if item_idx == idx);
                if focused == Some(idx) && style_idx.is_none_or(|k| k == 5) {
                    style = style.patch(t.ribbon_focused_style());
                    if mono_focus {
                        style = style
                            .remove_modifier(Modifier::REVERSED)
                            .add_modifier(Modifier::BOLD);
                        if !pressed || style_idx == Some(5) {
                            text = format!("[{text}]");
                        }
                    }
                }
                let hit = match style_idx {
                    Some(k @ 0..=4) => Hit::Style(k),
                    _ => Hit::Item(idx),
                };
                let has_tip = style_idx.is_none_or(|k| k == 5);
                let bracketed = mono_focus && has_tip && (!pressed || style_idx == Some(5));
                let left = col + if has_tip { gutter } else { 0 };
                let left = left.saturating_sub(u16::from(bracketed));
                let len = text.width() as u16;
                self.put(left, row, "", len + 1, style, Some(hit));
                if pressed && !g.mono && (gutter > 0 || !has_tip) {
                    trailing.push((left + len + 1, row, style));
                }
                let effect = match c.action.rsplit('/').next() {
                    Some("bold") => Modifier::BOLD,
                    Some("italic") => Modifier::ITALIC,
                    Some("strike") if !g.mono => Modifier::CROSSED_OUT,
                    _ => Modifier::empty(),
                };
                self.put(left + 1, row, &text, len, style.add_modifier(effect), None);
                if tips && has_tip {
                    self.put(
                        left,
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
            }
            for (x, y, style) in trailing {
                self.put(x, y, " ", 1, style, None);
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
}

pub(super) fn gallery_style(t: &Theme, style: Style, k: usize) -> Style {
    let style = style.remove_modifier(Modifier::UNDERLINED);
    if k == 0 {
        return style.fg(t.editor_text_fg()).remove_modifier(Modifier::BOLD);
    }
    style
        .remove_modifier(Modifier::BOLD)
        .patch(Theme::heading_style(t, k as u8))
}
