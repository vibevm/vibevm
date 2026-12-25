#![deny(unsafe_code)]
//! Responsive header, drawing cached coordinates without path lookups.
use super::*;
use crate::commands::tree::tui::{theme::Tier, ui::hit_map::HitTarget};
use ratatui_core::{style::Modifier, text::Span};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyModifiers as M};
use screens::ScreenBlock;
impl WorkspaceApp {
    pub(super) fn chrome_height(&self) -> u16 {
        if self.mode == ShellMode::FullScreen {
            0
        } else if self.active == Screen::Agents || !self.active.subtabs().is_empty() {
            3
        } else {
            2
        }
    }
    pub(super) fn draw_chrome(&mut self, bar: Rect, buf: &mut Buffer) {
        if bar.is_empty() {
            return;
        }
        let theme = self.tree.as_ref().map_or(&self.theme, |t| &t.theme);
        let ascii = theme.tier() == Tier::T0;
        let base = theme.status_bar();
        buf.set_style(bar, base);
        let l = self.lang;
        let action = theme.key_label();
        let running = self.tg.daemon_running();
        let user = &self.user_keymap;
        let defaults = &self.actions.keymap;
        let binding = |name: &str, default: &str| {
            let addr = vibe_actions::ActionAddr::new("core", name).unwrap();
            let hit = user
                .effective_keymap()
                .bindings_for(&addr)
                .first()
                .and_then(|b| shortcuts_view::event(b.chord[0]))
                .and_then(|e| {
                    if let Event::Key(k) = e {
                        Some(HitTarget::Key(k.code, k.modifiers))
                    } else {
                        None
                    }
                });
            (
                actions_catalog::sync::live_label(user, defaults, "core", name, default),
                hit,
            )
        };
        let mut pills = Vec::new();
        for (name, key, title) in [
            ("zen", "F11", l.tr("Full screen", "Полный экран")),
            ("shortcuts", "?", l.tr("Help", "Справка")),
            ("search", "F1", l.tr("Search", "Поиск")),
        ] {
            if name == "zen" && bar.width < 116 {
                continue;
            }
            let (mut text, hit) = binding(name, key);
            if bar.width >= 80 || ascii && name == "shortcuts" {
                text.push(' ');
                text.push_str(title);
            }
            pills.push((text, hit, action));
        }
        if !ascii {
            pills.push(if running {
                (theme.glyphs().flag_on.to_string(), None, theme.success())
            } else {
                (theme.glyphs().flag_off.to_string(), None, theme.dim())
            });
        }
        if self.offline {
            pills.push((l.tr("OFFLINE", "АВТОНОМНО").into(), None, theme.warning()));
        }
        let mut right = bar.right();
        let mut previous_hint = false;
        for (label, hit, mut style) in pills {
            let w = Span::raw(&label).width() as u16;
            let sep = previous_hint && action == style;
            if right.saturating_sub(bar.x) < w + 2 + if sep { 2 } else { 0 } {
                break;
            }
            if sep {
                right -= 2;
                buf.set_string(right, bar.y, if ascii { " | " } else { " · " }, action);
            }
            previous_hint = style == action;
            right -= w;
            if let Some(hit) = hit {
                if self.mouse.hovered == Some(hit) {
                    style = style.add_modifier(Modifier::UNDERLINED);
                }
                self.mouse.hits.push(Rect::new(right, bar.y, w, 1), hit);
            }
            buf.set_stringn(right, bar.y, label, w as usize, style);
            right = right.saturating_sub(1);
        }
        let origin = self
            .return_stack
            .peek()
            .map(|frame| frame.screen)
            .filter(|&screen| screen != self.active)
            .or_else(|| {
                (self.active == Screen::Tree)
                    .then_some(self.tree_origin.as_ref())
                    .flatten()
                    .map(|origin| match origin {
                        TreeOrigin::Contribute => Screen::Contribute,
                        TreeOrigin::Worktrees { .. } => Screen::Worktrees,
                    })
            });
        let free = right.saturating_sub(bar.x);
        let coord_width = if self.active == Screen::Tree || origin.is_some() {
            free / 2
        } else {
            free
        };
        let line = self
            .header_coords
            .get()
            .format_line(ascii, coord_width as usize);
        let (end, _) = buf.set_stringn(
            bar.x,
            bar.y,
            line,
            coord_width as usize,
            theme.status_value(),
        );
        let mut x = end.saturating_add(1);
        if let Some(screen) = origin {
            let label = format!("{} {}", if ascii { "<-" } else { "←" }, screen.numbered(l));
            let width = Span::raw(&label).width() as u16;
            if width < right.saturating_sub(x) {
                buf.set_stringn(x, bar.y, label, width as usize, theme.dim());
                self.mouse.hits.push(
                    Rect::new(x, bar.y, width, 1),
                    if screen == Screen::Worktrees
                        && self.active == Screen::Tree
                        && matches!(self.tree_origin, Some(TreeOrigin::Worktrees { .. }))
                    {
                        HitTarget::Key(KeyCode::Char(screen.digit()), M::ALT)
                    } else {
                        HitTarget::Key(KeyCode::Backspace, M::ALT)
                    },
                );
                x += width + 1;
            }
        }
        if self.active == Screen::Tree && x < right {
            if let Some(row) = &self.header_coords.tree_badge {
                let free = right.saturating_sub(x);
                if free >= 9 {
                    let label = format!("{}{}", if ascii { "| WT " } else { "▎⎇ " }, row.label());
                    let (end, _) = buf.set_stringn(
                        x,
                        bar.y,
                        label,
                        free as usize,
                        theme.worktree_accent(row.slot.unwrap_or_default(), 0, &self.color_policy),
                    );
                    self.mouse.hits.push(
                        Rect::new(x, bar.y, end - x, 1),
                        HitTarget::Key(KeyCode::Char('w'), M::ALT),
                    );
                    x = end.saturating_add(1);
                }
            }
            if let Some(r) =
                self.draw_published_pill(Rect::new(bar.x, bar.y, right - bar.x, 1), x, buf, theme)
            {
                self.mouse
                    .hits
                    .push(r, HitTarget::Key(KeyCode::Char('g'), M::NONE));
            }
        }
        if bar.height < 2 {
            return;
        }
        let tabs = Screen::ORDER
            .into_iter()
            .filter(|s| s.subtabs().first().is_none_or(|first| first == s));
        let label = |s: Screen, compact| match s {
            Screen::Tree => l.tr("Tree", "Дерево"),
            Screen::Repos => l.tr("Repos", "Репо"),
            _ => s.label(l, compact),
        };
        let selected = if self.active == Screen::Agents && self.roster.pult.stage.page.is_some() {
            Screen::Settings
        } else {
            self.active
        };
        let waiting = self.roster.badges().waiting_count;
        let tab_width = |compact: bool| -> usize {
            tabs.clone()
                .map(|screen| {
                    let active = screen.digit() == selected.digit();
                    let name = if screen == Screen::Projects {
                        "cycle".to_owned()
                    } else {
                        format!("screen.{}", actions_catalog::scope_for_screen(screen, None))
                    };
                    let (digit, _) = binding(&name, &screen.digit().to_string());
                    let mut w =
                        Span::raw(digit).width() + 1 + Span::raw(label(screen, compact)).width();
                    if screen == Screen::Agents && waiting > 0 {
                        w += 3 + if waiting.min(99) >= 10 { 2 } else { 1 };
                    }
                    if active && ascii {
                        w += 2;
                    }
                    w
                })
                .sum()
        };
        let avail = usize::from(bar.width);
        let full_tabs = tab_width(false);
        let (compact, tight_sep, narrow) = if full_tabs + 30 <= avail {
            (false, 0u8, false)
        } else if full_tabs + 22 <= avail {
            (false, 1, false)
        } else if full_tabs + 9 <= avail {
            (false, 2, false)
        } else {
            let short_tabs = tab_width(true);
            if short_tabs + 30 <= avail {
                (true, 0, false)
            } else if short_tabs + 22 <= avail {
                (true, 1, false)
            } else if short_tabs + 9 <= avail {
                (true, 2, false)
            } else {
                (true, 2, true)
            }
        };
        x = bar.x;
        let mut block = ScreenBlock::Agents;
        let mut first = true;
        for screen in tabs {
            if !first {
                if screen.block() != block {
                    let pre_gap = if narrow {
                        1
                    } else if tight_sep == 0 {
                        2
                    } else {
                        0
                    };
                    x = x.saturating_add(pre_gap).min(bar.right());
                    let (end, _) = buf.set_stringn(
                        x,
                        bar.y + 1,
                        match (narrow || tight_sep >= 2, ascii) {
                            (true, true) => "|",
                            (true, false) => "│",
                            (false, true) => " | ",
                            (false, false) => " │ ",
                        },
                        bar.right().saturating_sub(x) as usize,
                        theme.panel_border(false),
                    );
                    x = end;
                    block = screen.block();
                } else {
                    x = x
                        .saturating_add(if narrow || tight_sep >= 2 { 1 } else { 2 })
                        .min(bar.right());
                }
            }
            first = false;
            if x >= bar.right() {
                break;
            }
            let active = screen.digit() == selected.digit();
            let name = if screen == Screen::Projects {
                "cycle".to_owned()
            } else {
                format!("screen.{}", actions_catalog::scope_for_screen(screen, None))
            };
            let (digit, hit) = binding(&name, &screen.digit().to_string());
            let text = if narrow && !active {
                digit
            } else {
                format!("{} {}", digit, label(screen, compact))
            };
            let count = if screen == Screen::Agents {
                waiting.min(99)
            } else {
                0
            };
            let mut style = theme.tab_block(block.tab_number(), active);
            let hit = hit.unwrap_or(HitTarget::Key(KeyCode::Null, M::NONE));
            if self.mouse.hovered == Some(hit) {
                style = style.add_modifier(Modifier::UNDERLINED);
            }
            let end = draw_tab(buf, bar, x, bar.y + 1, &text, count, ascii, active, style);
            self.mouse
                .hits
                .push(Rect::new(x, bar.y + 1, end - x, 1), hit);
            x = end;
        }
        if bar.height < 3 {
            return;
        }
        x = bar.x.saturating_add(2).min(bar.right());
        if self.active == Screen::Agents && self.roster.pult.stage.page.is_some() {
            return;
        }
        if self.active == Screen::Agents {
            let b = self.roster.badges();
            let n = b.unread_inbox_count.max(b.waiting_count);
            for (i, name) in [l.tr("Desk", "Пульт"), l.tr("Inbox", "Входящие")]
                .iter()
                .enumerate()
            {
                let active = self.roster.inbox_active == (i == 1);
                let text = format!("{}{} {}", if ascii { "Shift+" } else { "⇧" }, i + 1, name);
                let end = draw_tab(
                    buf,
                    bar,
                    x,
                    bar.y + 2,
                    &text,
                    if i == 1 { n } else { 0 },
                    ascii,
                    active,
                    theme.tab_block(1, active),
                );
                self.mouse.hits.push(
                    Rect::new(x, bar.y + 2, end.saturating_sub(x), 1),
                    HitTarget::Key(KeyCode::Char(if i == 0 { '1' } else { '2' }), M::SHIFT),
                );
                x = (end + 3).min(bar.right());
            }
            if !self.roster.inbox_active && !self.roster.pult.stage.captures() {
                for (hit, label) in [
                    (
                        HitTarget::QuitStop,
                        l.tr("Quit and stop agents…", "Выйти и остановить агентов…"),
                    ),
                    (
                        HitTarget::SessionBatch(false),
                        l.tr("Stop all", "Остановить все"),
                    ),
                    (
                        HitTarget::SessionBatch(true),
                        l.tr("Restart daemon…", "Перезапустить демон…"),
                    ),
                ] {
                    let label = if ascii {
                        label.replace('…', "...")
                    } else {
                        label.to_owned()
                    };
                    if Span::raw(&label).width() > bar.right().saturating_sub(x) as usize {
                        break;
                    }
                    let end = buf
                        .set_stringn(
                            x,
                            bar.y + 2,
                            label,
                            bar.right().saturating_sub(x) as usize,
                            theme.tab_block(1, false),
                        )
                        .0;
                    self.mouse
                        .hits
                        .push(Rect::new(x, bar.y + 2, end.saturating_sub(x), 1), hit);
                    x = (end + 3).min(bar.right());
                }
            }
            return;
        }
        for (i, &screen) in self.active.subtabs().iter().enumerate() {
            let (badge, hit) = binding(
                match screen {
                    Screen::Worktrees => "subtab.worktrees",
                    Screen::Branches => "screen.branches",
                    _ => [
                        "screen.projects",
                        "screen.bookmarks",
                        "screen.contributions",
                    ][i],
                },
                &screen.key_badge(&self.layout_map),
            );
            let hit = hit.unwrap_or(HitTarget::Key(KeyCode::Null, M::NONE));
            let mut style = theme.tab_block(screen.block().tab_number(), self.active == screen);
            if self.mouse.hovered == Some(hit) {
                style = style.add_modifier(Modifier::UNDERLINED);
            }
            let badge = if theme.tier().uses_ascii_frames() {
                badge.replace("⇧", "Shift+")
            } else {
                badge
            };
            let text = format!("{} {}", badge, screen.label(l, false));
            let text = if ascii && self.active == screen {
                format!("[{text}]")
            } else {
                text
            };
            let (end, _) = buf.set_stringn(
                x,
                bar.y + 2,
                text,
                bar.right().saturating_sub(x) as usize,
                style,
            );
            self.mouse
                .hits
                .push(Rect::new(x, bar.y + 2, end - x, 1), hit);
            x = end.saturating_add(3).min(bar.right());
        }
    }
}

fn draw_tab(
    buf: &mut Buffer,
    bar: Rect,
    mut x: u16,
    y: u16,
    label: &str,
    count: usize,
    ascii: bool,
    active: bool,
    style: ratatui_core::style::Style,
) -> u16 {
    let mut put = |text: &str, style| {
        x = buf
            .set_stringn(x, y, text, bar.right().saturating_sub(x) as usize, style)
            .0;
    };
    if ascii && active {
        put("[", style);
    }
    put(label, style);
    if count > 0 {
        put(" ", style);
        if ascii {
            put(&format!("({count})"), style);
        } else {
            put(
                &format!(" {count} "),
                style.add_modifier(Modifier::REVERSED | Modifier::BOLD),
            );
        }
    }
    if ascii && active {
        put("]", style);
    }
    x
}
