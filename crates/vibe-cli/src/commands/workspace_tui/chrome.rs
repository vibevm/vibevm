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
        } else if self.active.block() == ScreenBlock::Projects {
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
            if bar.width >= 80 {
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
        let free = right.saturating_sub(bar.x);
        let coord_width = if self.active == Screen::Tree {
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
        if self.active == Screen::Tree && x < right {
            if let Some(origin) = &self.tree_origin {
                let (screen, key, mods) = match origin {
                    TreeOrigin::Contribute => (Screen::Contribute, '3', M::SHIFT),
                    TreeOrigin::Worktrees { .. } => (Screen::Worktrees, '5', M::ALT),
                };
                let label = format!(
                    "{} [{}] {}",
                    if ascii { "<-" } else { "←" },
                    screen.key_badge(&self.layout_map),
                    screen.label(l, false)
                );
                let width = Span::raw(&label).width() as u16;
                if width < right - x {
                    buf.set_stringn(x, bar.y, label, width as usize, theme.dim());
                    self.mouse.hits.push(
                        Rect::new(x, bar.y, width, 1),
                        HitTarget::Key(KeyCode::Char(key), mods),
                    );
                    x += width + 1;
                }
            }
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
        let tabs = [
            Screen::Projects,
            Screen::Files,
            Screen::Commit,
            Screen::Log,
            Screen::Worktrees,
            Screen::Branches,
            Screen::Tree,
            Screen::Repos,
            Screen::Network,
            Screen::Settings,
        ];
        let label = |s: Screen, compact| match s {
            Screen::Tree => l.tr("Tree", "Дерево"),
            Screen::Repos => l.tr("Repos", "Репо"),
            _ => s.label(l, compact),
        };
        let full_width = tabs
            .iter()
            .map(|s| Span::raw(label(*s, false)).width() + 4)
            .sum::<usize>()
            + 9;
        let compact = full_width > bar.width as usize;
        let narrow = tabs
            .iter()
            .map(|s| Span::raw(label(*s, true)).width() + 4)
            .sum::<usize>()
            + 9
            > bar.width as usize;
        x = bar.x;
        let mut block = ScreenBlock::Projects;
        for screen in tabs {
            if screen.block() != block {
                let (end, _) = buf.set_stringn(
                    x,
                    bar.y + 1,
                    match (narrow, ascii) {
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
            }
            if x >= bar.right() {
                break;
            }
            let active = screen == self.active
                || screen == Screen::Projects && self.active.block() == ScreenBlock::Projects;
            let name = [
                "screen.settings",
                "cycle",
                "screen.files",
                "screen.commit",
                "screen.log",
                "screen.worktrees",
                "screen.branches",
                "screen.tree",
                "screen.repos",
                "screen.network",
            ][screen.digit().to_digit(10).unwrap() as usize];
            let (digit, hit) = binding(name, &screen.digit().to_string());
            let text = if narrow && !active {
                digit
            } else {
                format!("{} {}", digit, label(screen, compact))
            };
            let text = if active && ascii {
                format!("[{text}]")
            } else {
                text
            };
            let mut style = theme.tab_block(block.tab_number(), active);
            let hit = hit.unwrap_or(HitTarget::Key(KeyCode::Null, M::NONE));
            if self.mouse.hovered == Some(hit) {
                style = style.add_modifier(Modifier::UNDERLINED);
            }
            let (end, _) = buf.set_stringn(
                x,
                bar.y + 1,
                text,
                bar.right().saturating_sub(x) as usize,
                style,
            );
            self.mouse
                .hits
                .push(Rect::new(x, bar.y + 1, end - x, 1), hit);
            x = end
                .saturating_add(if narrow { 1 } else { 2 })
                .min(bar.right());
        }
        if bar.height < 3 || self.active.block() != ScreenBlock::Projects {
            return;
        }
        x = bar.x.saturating_add(2).min(bar.right());
        for (i, screen) in [Screen::Projects, Screen::Bookmarks, Screen::Contribute]
            .into_iter()
            .enumerate()
        {
            let (badge, hit) = binding(
                [
                    "screen.projects",
                    "screen.bookmarks",
                    "screen.contributions",
                ][i],
                &screen.key_badge(&self.layout_map),
            );
            let hit = hit.unwrap_or(HitTarget::Key(KeyCode::Null, M::NONE));
            let mut style =
                theme.tab_block(ScreenBlock::Projects.tab_number(), self.active == screen);
            if self.mouse.hovered == Some(hit) {
                style = style.add_modifier(Modifier::UNDERLINED);
            }
            let badge = if theme.tier().uses_ascii_frames() {
                badge.replace("⇧", "Shift+")
            } else {
                badge
            };
            let text = format!("{} {}", badge, screen.label(l, false));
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
