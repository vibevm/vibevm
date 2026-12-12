//! Responsive workspace chrome. Status is a projection of already loaded state.
use super::*;
use crate::commands::tree::tui::ui::hit_map::HitTarget;
use crate::commands::tree::tui::ui::{action_pill, active_selection};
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
        let action = action_pill(theme);
        let mut pills = vec![
            ("FULL", KeyCode::F(11), action),
            ("?", KeyCode::Char('?'), action),
            (
                if bar.width >= 116 {
                    l.tr("F1 Search", "F1 Поиск")
                } else {
                    "F1"
                },
                KeyCode::F(1),
                action,
            ),
        ];
        let running = self.tg.daemon_running();
        pills.push((
            if running {
                theme.glyphs().flag_on
            } else {
                theme.glyphs().flag_off
            },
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
            if right.saturating_sub(bar.x)
                < w + 1
                    + Screen::ORDER
                        .iter()
                        .map(|s| Span::raw(s.label(l, true)).width() as u16 + 5)
                        .sum::<u16>()
            {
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
        let size = |compact| {
            Screen::ORDER
                .iter()
                .map(|s| Span::raw(s.label(l, compact)).width() as u16 + 5)
                .sum::<u16>()
        };
        let compact = right - bar.x < size(false) + 16;
        let narrow = right - bar.x < size(true);
        let mut x = bar.x;
        for screen in Screen::ORDER {
            if narrow && screen != self.active {
                continue;
            }
            if x >= right {
                break;
            }
            let suffix = if screen == Screen::Tree && self.tree.is_none() && !compact {
                l.tr(" (no project)", " (нет проекта)")
            } else {
                ""
            };
            let label = format!(
                "[{}] {}{}",
                screen.digit(),
                screen.label(l, compact),
                suffix
            );
            let label = if screen == self.active && !compact {
                format!(" {label} ")
            } else {
                label
            };
            let hit = HitTarget::Key(KeyCode::Char(screen.digit()), KeyModifiers::NONE);
            let style = if screen == self.active {
                active_selection(theme)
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
            if let Some(origin) = &self.tree_origin {
                let screen = match origin {
                    TreeOrigin::Contribute => Screen::Contribute,
                    TreeOrigin::Worktrees { .. } => Screen::Worktrees,
                };
                let label = format!(
                    "{} [{}] {}",
                    if theme.glyphs().tree_horizontal.is_ascii() {
                        "<-"
                    } else {
                        "←"
                    },
                    screen.digit(),
                    screen.label(l, false)
                );
                let width = Span::raw(&label).width() as u16;
                if width < right - x {
                    buf.set_stringn(x, bar.y, label, width as usize, theme.dim());
                    self.mouse.hits.push(
                        Rect::new(x, bar.y, width, 1),
                        HitTarget::Key(
                            KeyCode::Char(screen.digit()),
                            if screen == Screen::Worktrees {
                                KeyModifiers::ALT
                            } else {
                                KeyModifiers::NONE
                            },
                        ),
                    );
                    x += width + 1;
                }
            }
            if let Some(row) = self.checkouts.containing(&self.root) {
                let prefix = if theme.glyphs().tree_horizontal.is_ascii() {
                    "| WT "
                } else {
                    "▎⎇ "
                };
                let free = right.saturating_sub(x);
                if free >= 9 {
                    let (end, _) = buf.set_stringn(
                        x,
                        bar.y,
                        format!("{prefix}{}", row.label()),
                        usize::from(free),
                        self.checkouts.accent(row, theme),
                    );
                    self.mouse.hits.push(
                        Rect::new(x, bar.y, end - x, 1),
                        HitTarget::Key(KeyCode::Char('w'), KeyModifiers::ALT),
                    );
                    x = end.saturating_add(1);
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
