//! The picker decorates the already composited desktop; it never replaces pane snapshots.
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier},
};
use vibe_mux::wm::grid::GridPolicy;
use vibe_tui_kit::theme::{UiLang, UiTier, UiTokens, mix_color, palette::*};

const RU: &str = "абвгдежзиклмнопрстуфхцчшщэ";
const EN: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";

pub struct SlotPicker<'a> {
    /// Visible slot rectangles in stable grid order, including empty slots.
    pub slots: &'a [Rect],
    pub russian: bool,
}
impl SlotPicker<'_> {
    pub fn choose<T: Copy + Eq>(&self, grid: &mut GridPolicy<T>, window: T, key: char) -> bool {
        let Some(from) = grid.windows.iter().position(|w| *w == Some(window)) else {
            return false;
        };
        let Some(to) = EN
            .chars()
            .position(|c| c == key.to_ascii_uppercase())
            .or_else(|| {
                RU.chars()
                    .position(|c| Some(c) == key.to_lowercase().next())
            })
        else {
            return false;
        };
        if to >= self.slots.len() || grid.windows.len() != self.slots.len() {
            return false;
        }
        grid.windows.swap(from, to);
        true
    }
    pub fn overlay(&self, frame: &mut Buffer, tier: UiTier) {
        let mut p = Paint(
            frame,
            tier,
            if self.russian { UiLang::Ru } else { UiLang::En },
        );
        let letters = if self.russian { RU } else { EN };
        for (r, letter) in self.slots.iter().zip(letters.chars()) {
            let x = r.x + r.width / 2;
            let y = r.y + r.height / 2;
            let w = r.width.min(7);
            let h = r.height.min(3);
            p.fill(Rect::new(x - w / 2, y - h / 2, w, h), ACC);
            if w * h > 0 {
                p.bold(x, y, &letter.to_string(), BG, ACC);
            }
        }
        let y = p.0.area.height.saturating_sub(1);
        p.fill(Rect::new(0, y, p.0.area.width, 1), BAR);
        p.text(
            2,
            y,
            if self.russian {
                "В слот: буква — переместить · занятый слот — поменять местами · Esc — отмена"
            } else {
                "To slot: letter — move · occupied slot — swap · Esc — cancel"
            },
            DIM,
            BAR,
        );
    }
}

/// Shared clipped drawing primitives for the grid workflows.
pub(super) struct Paint<'a>(pub &'a mut Buffer, pub UiTier, pub UiLang);
use super::grids_gallery::{Layout, clip, color};
use vibe_mux::wm::grid::{GridSlot, GridSpec};
impl Paint<'_> {
    pub fn rulers(&mut self, r: Rect, w: u16, h: u16) {
        self.wallpaper(r);
        for (i, x) in (r.x..r.right()).step_by(w as usize).enumerate() {
            if x + 1 < r.right() {
                self.text(x + w / 2, 2, &(i + 1).to_string(), FAINT, PANEL);
            }
            for (j, y) in (r.y..r.bottom()).step_by(h as usize).enumerate() {
                if i == 0 && y + 1 < r.bottom() {
                    self.text(0, y + h / 2, &(j + 1).to_string(), FAINT, PANEL);
                }
                self.put(x, y, '+', mix_color(BG, ACCD, 0.8), BG, false);
            }
        }
    }
    pub fn empty_hint(&mut self, r: Rect, h: u16) {
        let lang = self.2;
        let y = r.bottom() - 1 - h + h / 2;
        let text = lang.tr("empty — desktop background", "пусто — фон стола");
        let len = text.chars().count() as u16;
        let mut start = r.x + 1;
        let mut best = (0, 0);
        for x in start..r.right() {
            if !self
                .0
                .cell((x, y))
                .is_some_and(|c| c.bg == BG && matches!(c.symbol(), " " | "·"))
                || x + 1 == r.right()
            {
                if x - start > best.1 {
                    best = (start, x - start);
                }
                start = x + 1;
            }
        }
        if best.1 >= len {
            self.text(
                best.0 + (best.1 - len) / 2,
                y,
                text,
                mix_color(BG, ACCD, 0.9),
                BG,
            );
        }
    }
    fn overlay_char(&mut self, x: u16, y: u16, ch: char, fg: Color, blank_only: bool) {
        if let Some(c) = self.0.cell((x, y))
            && (!blank_only || matches!(c.symbol(), " " | "·"))
        {
            self.put(x, y, ch, fg, c.bg, false);
        }
    }
    pub fn guides(&mut self, r: Rect, s: Rect) {
        for y in r.y..r.bottom() {
            self.overlay_char(s.x, y, '┆', ACC, true);
        }
        for x in r.x..r.right() {
            self.overlay_char(x, s.y, '╌', ACC, true);
        }
    }
    pub fn slot(&mut self, r: Rect, l: &Layout, i: usize, sel: bool) {
        let lang = self.2;
        let s = &l.spec.slots[i];
        let c = color(s, i);
        let bg = mix_color(PANEL, c, if sel { 0.3 } else { 0.2 });
        let (x, y, u, z) = (r.x, r.y, r.right() - 1, r.bottom() - 1);
        if sel {
            for a in x + 1..=u + 1 {
                self.overlay_char(a, z + 1, '▀', SHADOW_FG, false);
            }
            for b in y + 1..=z {
                self.overlay_char(u + 1, b, '▌', SHADOW_FG, false);
            }
        }
        self.outline(r, if sel { TXT } else { c }, bg, sel);
        if r.width >= 7 && r.height > 2 {
            self.number(x + 2, y + 1, 4, i, c);
        }
        if r.width > 8 && r.height > 2 {
            self.bold(
                x + 7,
                y + 1,
                &clip(&l.labels[i], r.width as usize - 8),
                TXT,
                bg,
            );
        }
        if r.height > 3 && r.width > 3 {
            let mut info = format!("{}×{}", s.col_span, s.row_span);
            if let Some(j) = l.under(i) {
                info += &format!(" · {} {}", lang.tr("over slot", "поверх слота"), j + 1);
            } else if r.width >= 40 {
                info = l.size(s);
            }
            self.text(
                x + 2,
                z - 1,
                &clip(&info, r.width as usize - 3),
                mix_color(TXT, bg, 0.3),
                bg,
            );
        }
        if sel {
            for a in [x, x + r.width / 2, u] {
                for b in [y, y + r.height / 2, z] {
                    if a == x || a == u || b == y || b == z {
                        self.put(a, b, '◈', TXT, bg, false);
                    }
                }
            }
        }
    }
    pub fn draft(&mut self, r: Rect, s: &GridSlot, draw: bool) {
        let lang = self.2;
        let (x, y, u, z) = (r.x, r.y, r.right() - 1, r.bottom() - 1);
        let size = format!("{}×{}", s.col_span, s.row_span);
        let bg = mix_color(BG, TEAL, if draw { 0.18 } else { 0.25 });
        let hint = if draw {
            self.fill(r, bg);
            for a in x..=u {
                for b in [y, z] {
                    self.put(a, b, '╌', TEAL, bg, false);
                }
            }
            for b in y..=z {
                for a in [x, u] {
                    self.put(a, b, '┆', TEAL, bg, false);
                }
            }
            if r.height > 6 && r.width >= 20 {
                self.text(
                    x + 2,
                    y + 4,
                    lang.tr("release mouse", "отпустите кнопку"),
                    DIM,
                    bg,
                );
            }
            if r.height > 3 && r.width > 3 {
                self.put(u - 1, z - 1, '↘', TXT, bg, true);
            }
            format!(" {} · {size} ", lang.tr("New slot", "Новый слот"))
        } else {
            self.outline(r, TEAL, bg, true);
            format!(" {size} · Shift+→ {} ", lang.tr("more", "ещё"))
        };
        if r.height > 3 && r.width > 4 {
            self.bold(
                x + 2,
                y + 2,
                if hint.chars().count() + 3 <= r.width as usize {
                    &hint
                } else {
                    &size
                },
                BG,
                TEAL,
            );
        }
    }
    pub fn editor_bars(&mut self, g: &GridSpec, draw: bool) {
        let lang = self.2;
        let w = self.0.area.width;
        let y = self.0.area.height.saturating_sub(2);
        self.fill(self.0.area, PANEL);
        self.fill(Rect::new(0, 0, w, 1), BAR);
        self.text(2, 0, lang.tr("Grids", "Сетки"), DIM, BAR);
        self.text(8, 0, "▸", FAINT, BAR);
        let title = format!("«{}»", clip(&g.name, 18));
        self.bold(10, 0, &title, TXT, BAR);
        let pencil_x = (10 + title.chars().count() as u16 + 1).clamp(24, 30);
        self.text(pencil_x, 0, "✎", DIM, BAR);
        self.text(32, 0, lang.tr("Columns", "Колонки"), DIM, BAR);
        self.bold(40, 0, &format!(" ‹ {} › ", g.cols), TXT, CARD2);
        self.text(50, 0, lang.tr("Rows", "Строки"), DIM, BAR);
        self.bold(57, 0, &format!(" ‹ {} › ", g.rows), TXT, CARD2);
        self.text(67, 0, "↶  ↷", DIM, BAR);
        self.text(
            75,
            0,
            lang.tr(" ◧ Preview on desktop ", " ◧ Примерить на столе "),
            TXT,
            CARD2,
        );
        self.text(100, 0, lang.tr(" Cancel ", " Отмена "), DIM, CARD2);
        self.bold(110, 0, lang.tr(" ✓ Done ", " ✓ Готово "), BG, ACC);
        self.fill(Rect::new(0, y, w, 1), BAR);
        let mut x = 2;
        for (name, k) in [
            (lang.tr("▭ Draw", "▭ Рисовать"), "R"),
            (lang.tr("✥ Move", "✥ Двигать"), "M"),
            (lang.tr("◫ Split", "◫ Разрезать"), "S"),
            (lang.tr("⊞ Fill", "⊞ Заполнить"), "F"),
            (lang.tr("⇆ Flip", "⇆ Отразить"), "X"),
            (lang.tr("▲ Bring forward", "▲ Наверх"), "]"),
            (lang.tr("⌫ Delete", "⌫ Удалить"), "Del"),
        ] {
            let on = draw && k == "R";
            x = self.write(
                x,
                y,
                &format!(" {name} "),
                if on { TXT } else { DIM },
                if on { SEL } else { BAR },
                on,
            );
            x = self.badge(x, y, k) + 1;
        }
        if draw {
            self.footer(
                PANEL,
                &[
                    (lang.tr("drag", "тянуть"), lang.tr("new slot", "новый слот")),
                    (lang.tr("edge", "край"), lang.tr("resize", "размер")),
                    (
                        lang.tr("Alt+drag", "Alt+тянуть"),
                        lang.tr("no snapping", "без привязки"),
                    ),
                    (lang.tr("double-click", "2×клик"), lang.tr("rename", "имя")),
                    ("Ctrl+Z", lang.tr("undo", "отменить")),
                ],
            );
        } else {
            self.footer(
                PANEL,
                &[
                    (lang.tr("arrows", "стрелки"), lang.tr("cell", "клетка")),
                    (
                        lang.tr("Shift+arrows", "Shift+стрелки"),
                        lang.tr("extend", "растянуть"),
                    ),
                    ("Enter", lang.tr("place", "поставить")),
                    ("Tab", lang.tr("next slot", "след. слот")),
                    ("[ ]", lang.tr("layer", "слой")),
                    ("Esc", lang.tr("exit", "выйти")),
                ],
            );
        }
    }

    pub fn put(&mut self, x: u16, y: u16, ch: char, fg: Color, bg: Color, bold: bool) {
        if let Some(cell) = self.0.cell_mut((x, y)) {
            cell.reset();
            cell.set_char(if ch.is_control() { ' ' } else { ch });
            if self.1 == UiTier::T3 {
                cell.set_fg(fg).set_bg(bg);
            }
            if bold {
                cell.modifier.insert(Modifier::BOLD);
            }
        }
    }
    pub fn text(&mut self, x: u16, y: u16, s: &str, fg: Color, bg: Color) -> u16 {
        self.write(x, y, s, fg, bg, false)
    }
    pub fn bold(&mut self, x: u16, y: u16, s: &str, fg: Color, bg: Color) -> u16 {
        self.write(x, y, s, fg, bg, true)
    }
    pub fn write(&mut self, mut x: u16, y: u16, s: &str, fg: Color, bg: Color, bold: bool) -> u16 {
        for ch in s.chars() {
            if x >= self.0.area.right() {
                break;
            }
            self.put(x, y, ch, fg, bg, bold);
            x += 1;
        }
        x
    }
    pub fn fill(&mut self, r: Rect, bg: Color) {
        let r = r.intersection(self.0.area);
        for y in r.y..r.bottom() {
            for x in r.x..r.right() {
                self.put(x, y, ' ', TXT, bg, false);
            }
        }
    }
    pub fn wallpaper(&mut self, r: Rect) {
        self.fill(r, BG);
        for y in r.y..r.bottom() {
            for x in r.x..r.right() {
                if (x % 11 + 2 * (y % 11)) % 11 == 0 {
                    self.put(x, y, '·', mix_color(BG, ACCD, 0.45), BG, false);
                }
            }
        }
    }
    pub fn outline(&mut self, r: Rect, fg: Color, bg: Color, heavy: bool) {
        self.fill(r, bg);
        let [a, b, c, d, h, v] = if heavy {
            ['┏', '┓', '┗', '┛', '━', '┃']
        } else {
            ['╭', '╮', '╰', '╯', '─', '│']
        };
        let (l, t, u, z) = (r.x, r.y, r.right() - 1, r.bottom() - 1);
        for x in l + 1..u {
            for y in [t, z] {
                self.put(x, y, h, fg, bg, false)
            }
        }
        for y in t + 1..z {
            for x in [l, u] {
                self.put(x, y, v, fg, bg, false)
            }
        }
        for (x, y, ch) in [(l, t, a), (u, t, b), (l, z, c), (u, z, d)] {
            self.put(x, y, ch, fg, bg, false)
        }
    }
    pub fn badge(&mut self, x: u16, y: u16, key: &str) -> u16 {
        let style = UiTokens::for_tier(self.1).key_tip;
        self.bold(
            x,
            y,
            &format!(" {key} "),
            style.fg.unwrap_or(BG),
            style.bg.unwrap_or(ACC),
        )
    }
    pub fn footer(&mut self, bg: Color, items: &[(&str, &str)]) {
        let y = self.0.area.height.saturating_sub(1);
        self.fill(Rect::new(0, y, self.0.area.width, 1), bg);
        let mut x = 2;
        for (k, label) in items {
            x = self.badge(x, y, k) + 1;
            x = self.text(x, y, label, DIM, bg) + 2;
        }
    }
    pub fn number(&mut self, x: u16, y: u16, w: u16, i: usize, color: Color) {
        self.fill(Rect::new(x, y, w, 1), color);
        self.bold(x + 1, y, &(i + 1).to_string(), BG, color);
    }
}
