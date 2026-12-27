#![deny(unsafe_code)]
#![allow(dead_code)]
use super::{Buffer, Rect, Theme, UiLang};
use crate::commands::tree::tui::{
    theme::Role,
    ui::{
        editor_chrome::*,
        system::panel::{ChromePanelSpec, Panel},
    },
};
use ratatui_core::{
    style::Modifier,
    text::{Line, Span},
};
#[cfg(test)]
mod capture;
mod events;
mod footer;
mod live;
mod shortcuts;
mod window;
#[derive(Default)]
pub(super) struct Preview {
    fixture: bool,
    history: bool,
    window: window::Window,
    live: live::Pane,
    selected: bool,
    button: Rect,
    pub inspector: bool,
}
#[derive(Debug, PartialEq)]
pub(super) enum Intent {
    Pocket,
    Quote,
    Elements,
}
impl Preview {
    pub fn click(&mut self, x: u16, y: u16) {
        if self.fixture {
            self.selected = self.button.contains((x, y).into());
            return;
        }
        self.window.tools_focus = self.window.tools.contains((x, y).into());
        if self.window.tools_focus {
            return;
        }
        if let Some((_, key)) = self
            .window
            .controls
            .iter()
            .find(|(rect, _)| rect.contains((x, y).into()))
            .cloned()
        {
            self.handle(&key);
            return;
        }
        self.window.picked = self
            .window
            .hits
            .iter()
            .find(|(rect, _)| rect.contains((x, y).into()))
            .map(|(_, detail)| detail.clone());
        self.selected = self.window.picked.is_some();
    }
    pub fn key(&mut self, key: &str) -> Option<Intent> {
        if !self.fixture {
            return self.handle(key);
        }
        if !self.selected {
            return None;
        }
        match key {
            "P" | "В" => Some(Intent::Pocket),
            "Q" | "Ц" => Some(Intent::Quote),
            "O" | "О" => {
                self.inspector = true;
                Some(Intent::Elements)
            }
            _ => None,
        }
    }
    /// Paint over the stage slot only, preserving the Desk ribbon and roster.
    pub fn draw(&mut self, b: &mut Buffer, t: &Theme, l: UiLang, a: Rect, ascii: bool) {
        if a.width < 10 || a.height < 6 {
            return;
        }
        if !self.fixture {
            return self.draw_live(b, t, l, a, ascii);
        }
        let clean = |s: &str| super::agents_bridge::display_text(s, ascii, l);
        for y in a.y..a.bottom() {
            for x in a.x..a.right() {
                b[(x, y)].reset();
            }
        }
        let r = Panel::paint_chrome(
            a,
            ChromePanelSpec {
                left_title: Line::from(vec![
                    Span::styled(clean(" ◉ "), t.role_fg(Role::Foam)),
                    Span::styled(l.tr("Browser", "Браузер"), t.role_fg_bold(Role::Text)),
                    Span::styled(
                        clean(l.tr(" · profile wt3 · ", " · профиль wt3 · ")),
                        t.dim(),
                    ),
                    Span::styled(
                        format!("{} ", driver_title(l, "ui-polish")),
                        t.role_fg(Role::Iris),
                    ),
                ]),
                right_title: self
                    .inspector
                    .then(|| Line::styled(clean(" DevTools ● "), t.role_fg(Role::Success))),
                bottom_right: None,
                border_style: t.role_fg(Role::Iris),
                bg: t.base(),
                rounded: true,
                focused: true,
                inset_x: 1,
            },
            t,
            b,
        )
        .inner;
        let mut put = |x: u16, y: u16, s: &str, role: Role, bold: bool| {
            if x < r.width && y < r.height {
                let style = if bold {
                    t.role_fg_bold(role)
                } else {
                    t.role_fg(role)
                };
                b.set_stringn(r.x + x, r.y + y, clean(s), usize::from(r.width - x), style);
            }
        };
        put(
            0,
            0,
            l.tr(
                " shop.local — Cart    MDN — flex-wrap   +",
                " shop.local — Корзина   MDN — flex-wrap   +",
            ),
            Role::Text,
            true,
        );
        put(1, 1, "‹ › ↻", Role::Subtext, false);
        put(8, 1, "http://localhost:5173/cart", Role::Text, true);
        put(
            68,
            1,
            l.tr("Ctrl+L address", "Ctrl+L адрес"),
            Role::Muted,
            false,
        );
        put(1, 3, l.tr("Cart", "Корзина"), Role::Text, true);
        put(61, 3, l.tr("3 items", "3 товара"), Role::Subtext, false);
        for (i, (item, price)) in [
            (l.tr("Vibe mug", "Кружка «vibe»"), "590 ₽"),
            (l.tr("Sticker set", "Стикеры, набор"), "250 ₽"),
            (l.tr("T-shirt, L", "Футболка, L"), "1 490 ₽"),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 5 + i as u16 * 3;
            for j in 0..2 {
                put(
                    1,
                    y + j,
                    if ascii {
                        " [====] "
                    } else {
                        " ▒░▒▒░▒ "
                    },
                    Role::Iris,
                    false,
                )
            }
            put(11, y, item, Role::Text, false);
            put(11, y + 1, "- 1 +", Role::Subtext, false);
            put(61, y, price, Role::Text, true)
        }
        put(1, 14, l.tr("Total", "Итого"), Role::Subtext, false);
        put(59, 14, "2 330 ₽", Role::Text, true);
        if self.selected {
            put(38, 15, "┌┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┐", Role::Gold, false);
            put(38, 17, "└┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┘", Role::Gold, false);
            put(38, 16, "┊                        ┊", Role::Gold, false);
            put(2, 18, "button.checkout", Role::Gold, true);
            put(
                19,
                18,
                l.tr(
                    "“Check out” · 24×1 · covered by 6 px",
                    "«Оформить заказ» · 24×1 · перекрыт на 6 px",
                ),
                Role::Subtext,
                false,
            );
            put(
                2,
                19,
                l.tr(
                    "P — to Pocket · Q — quote ui-polish · O — in DevTools",
                    "В — в Карман · Ц — цитировать ui-polish · О — в DevTools",
                ),
                Role::Muted,
                false,
            )
        }
        if self.inspector {
            let y = r.height - 2;
            put(
                1,
                y,
                l.tr("Console 2 errors", "Консоль 2 ошибки"),
                Role::Love,
                false,
            );
            put(
                21,
                y,
                l.tr("Network 41 · 1 × 404", "Сеть 41 · 1 × 404"),
                Role::Gold,
                false,
            );
            put(
                44,
                y,
                l.tr("Elements    Downloads 0", "Элементы    Загрузки 0"),
                Role::Subtext,
                false,
            );
            put(
                1,
                y + 1,
                "× GET /api/promo 404 · × TypeError: price is undefined (cart.ts:88)",
                Role::Subtext,
                false,
            )
        }
        self.button = Rect::default();
        if r.width >= 64 && r.height >= 20 {
            self.button = Rect::new(r.x + 39, r.y + 16, 24, 1);
            b.set_string(
                self.button.x,
                self.button.y,
                l.tr("       Check out        ", "   Оформить заказ       "),
                t.role_fg_bold(Role::Success)
                    .add_modifier(Modifier::REVERSED),
            );
        }
        let line = |n| Rect::new(b.area.x, b.area.bottom() - n, b.area.width, 1);
        let (help, status, keys) = (line(3), line(2), line(1));
        for y in help.y..b.area.bottom() {
            for x in help.x..help.right() {
                b[(x, y)].reset();
                b[(x, y)].set_style(t.base());
            }
        }
        b.set_stringn(help.x,help.y,clean(l.tr("Browser: click to select element · select page text as text · agents see the same via DevTools","Браузер: щелчок — выбрать элемент · текст страницы выделяется как текст · агенты видят то же через DevTools")),help.width as usize,t.role_fg(Role::Subtext));
        let parts = [
            (l.tr("Browser", "Браузер"), Role::Text),
            ("localhost:5173", Role::Subtext),
            (l.tr("profile wt3", "профиль wt3"), Role::Subtext),
            (l.tr("2 errors", "2 ошибки"), Role::Love),
            (l.tr("ui-polish driving", "ui-polish ведёт"), Role::Iris),
        ]
        .map(|(s, role)| StatusSegmentStyled {
            text: s.into(),
            role: Some(role),
            bold: false,
        });
        let mode = ModeToggle {
            left: l.tr("Desk", "Пульт").into(),
            right: l.tr("Agent", "Агент").into(),
            right_active: false,
        };
        draw_agents_status(status, &parts, Some(&mode), t, b);
        footer::keys(b, t, l, keys);
    }
}

fn driver_title(l: UiLang, name: &str) -> String {
    format!("{} {name}", l.tr("driven by", "ведёт"))
}
#[test]
fn localized_driver_title() {
    assert_eq!(driver_title(UiLang::Ru, "agent"), "ведёт agent");
    assert_eq!(driver_title(UiLang::En, "agent"), "driven by agent");
}
