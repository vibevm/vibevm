//! Responsive workspace chrome. Status is a projection of already loaded state.
use super::*;
use crate::commands::tree::tui::ui::hit_map::HitTarget;
use ratatui_core::{style::Modifier, text::Span};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyModifiers};
impl WorkspaceApp {
    pub(super) fn draw_chrome(&mut self, bar: Rect, buf: &mut Buffer) {
        if bar.is_empty() {
            return;
        }
        let theme = self.tree.as_ref().map_or(&self.theme, |t| &t.theme);
        let base = theme.status_bar();
        buf.set_style(bar, base);
        let l = self.lang;
        let mut pills = vec![
            ("?", KeyCode::Char('?'), base),
            (
                if bar.width >= 116 {
                    l.tr("F1 Search", "F1 Поиск")
                } else {
                    "F1"
                },
                KeyCode::F(1),
                base,
            ),
        ];
        let running = self.tg.daemon_running();
        pills.push((
            if running { "● TG" } else { "○ TG" },
            KeyCode::Null,
            if running {
                theme.success()
            } else {
                theme.dim()
            },
        ));
        if self.offline {
            pills.push((l.tr("OFFLINE", "АВТОНОМНО"), KeyCode::Null, theme.warning()));
        }
        let mut right = bar.right();
        for (label, key, style) in pills {
            let w = Span::raw(label).width() as u16;
            if right.saturating_sub(bar.x) < w + 1 {
                break;
            }
            right -= w;
            let r = Rect::new(right, bar.y, w, 1);
            let mut style = style;
            if key != KeyCode::Null {
                let hit = HitTarget::Key(key, KeyModifiers::NONE);
                if self.mouse.hovered.as_ref() == Some(&hit) {
                    style = style.add_modifier(Modifier::UNDERLINED);
                }
                self.mouse.hits.push(r, hit);
            }
            buf.set_stringn(right, bar.y, label, w as usize, style);
            right = right.saturating_sub(1);
        }
        let compact = right.saturating_sub(bar.x) < 103;
        let labels = if compact {
            [
                l.tr("Tree", "Дерево"),
                l.tr("Repos", "Репо"),
                l.tr("Net", "Сеть"),
                l.tr("Contrib", "Вклад"),
                l.tr("Prefs", "Настр."),
            ]
        } else {
            [
                l.tr("Project Tree", "Дерево проекта"),
                l.tr("Repositories", "Репозитории"),
                l.tr("Network", "Сеть"),
                l.tr("Contribute", "Контрибьютор"),
                l.tr("Settings", "Настройки"),
            ]
        };
        let mut x = bar.x;
        for (i, screen) in [
            Screen::Tree,
            Screen::Repos,
            Screen::Network,
            Screen::Contribute,
            Screen::Settings,
        ]
        .into_iter()
        .enumerate()
        {
            if x >= right {
                break;
            }
            let suffix = if screen == Screen::Tree && self.tree.is_none() && !compact {
                l.tr(" (no project)", " (нет проекта)")
            } else {
                ""
            };
            let label = format!("[{}] {}{}", i + 1, labels[i], suffix);
            let hit = HitTarget::Key(
                KeyCode::Char(['1', '2', '3', '4', '5'][i]),
                KeyModifiers::NONE,
            );
            let style = if screen == self.active {
                theme.status_value().add_modifier(Modifier::BOLD)
            } else if screen == Screen::Tree && self.tree.is_none() {
                base.add_modifier(Modifier::DIM)
            } else {
                base
            };
            let style = if self.mouse.hovered.as_ref() == Some(&hit) {
                style.add_modifier(Modifier::UNDERLINED)
            } else {
                style
            };
            let (end, _) = buf.set_stringn(x, bar.y, label, (right - x) as usize, style);
            self.mouse.hits.push(Rect::new(x, bar.y, end - x, 1), hit);
            x = end.saturating_add(1);
        }
        if self.active == Screen::Tree && x < right {
            if self.from_contrib {
                let label = l.tr("← [4] Contribute", "← [4] Контрибьютор");
                let width = Span::raw(label).width() as u16;
                if width < right - x {
                    buf.set_stringn(x, bar.y, label, width as usize, theme.dim());
                    self.mouse.hits.push(
                        Rect::new(x, bar.y, width, 1),
                        HitTarget::Key(KeyCode::Char('4'), KeyModifiers::NONE),
                    );
                    x += width + 1;
                }
            }
            let available = Rect::new(bar.x, bar.y, right - bar.x, 1);
            if let Some(r) = self.draw_published_pill(available, x, buf, theme) {
                self.mouse
                    .hits
                    .push(r, HitTarget::Key(KeyCode::Char('g'), KeyModifiers::NONE));
            }
        }
    }
}
