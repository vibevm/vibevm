#![deny(unsafe_code)]
//! Responsive header, drawing cached coordinates without path lookups.
use super::*;
use crate::commands::tree::tui::{theme::Tier, ui::hit_map::HitTarget};
use ratatui_core::{style::Modifier, text::Span};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyModifiers as M};
use screens::ScreenBlock;
impl WorkspaceApp {
    pub(super) fn chrome_height_for(&self, width: u16) -> u16 {
        let h = self.chrome_height();
        if self.active == Screen::Agents && width < 72 {
            h.min(2)
        } else {
            h
        }
    }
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
        let agents = self.active == Screen::Agents && self.roster.pult.stage.page.is_none();
        let compact_agents = agents && bar.width < 72;
        let base = theme.status_bar();
        buf.set_style(bar, base);
        if agents {
            for y in [0, 2] {
                if bar.height > y {
                    buf.set_style(Rect::new(bar.x, bar.y + y, bar.width, 1), theme.base());
                }
            }
        }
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
            ("zen", "F11", l.tr("Full screen", "Весь экран")),
            ("shortcuts", "?", l.tr("Help", "Справка")),
            ("search", "F1", l.tr("Search", "Поиск")),
        ] {
            if compact_agents && name != "search" || name == "zen" && bar.width < 116 {
                continue;
            }
            let (mut text, hit) = binding(name, key);
            if compact_agents || bar.width >= 80 || ascii && name == "shortcuts" {
                text.push(' ');
                text.push_str(title);
            }
            pills.push((text, hit, action));
        }
        if !ascii && !compact_agents {
            pills.push(if running {
                (theme.glyphs().flag_on.to_string(), None, theme.success())
            } else {
                (theme.glyphs().flag_off.to_string(), None, theme.dim())
            });
        }
        if self.offline && !compact_agents {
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
            .filter(|&screen| !compact_agents && screen != self.active)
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
        let end = if self.active == Screen::Settings
            && let Some(s) = &self.settings
        {
            let sep = if ascii { " > " } else { " ▸ " };
            let name = &self.header_coords.get().repo_name;
            let repo = if self.root.starts_with(std::env::temp_dir())
                || name.starts_with(".tmp")
                || name.is_empty()
            {
                "vibevm"
            } else {
                name
            };
            let path = [
                repo,
                l.tr("Settings", "Настройки"),
                s.group(),
                s.page_name(),
            ]
            .into_iter()
            .filter(|v| !v.is_empty())
            .collect::<Vec<_>>()
            .join(sep);
            buf.set_stringn(bar.x, bar.y, path, free as usize, theme.key_desc())
                .0
        } else if agents {
            let name = &self.header_coords.get().repo_name;
            #[cfg(test)]
            let fixture = self.roster.fixture;
            #[cfg(not(test))]
            let fixture = false;
            let project = if fixture
                || self.root.starts_with(std::env::temp_dir())
                || name.starts_with(".tmp")
            {
                "vibevm"
            } else if name.is_empty() {
                self.root
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("vibevm")
            } else {
                name
            };
            let page = if self.roster.pocket_active {
                l.tr("Pocket", "Карман")
            } else if self.roster.inbox_active {
                l.tr("Inbox", "Входящие")
            } else {
                l.tr("Desk", "Пульт")
            };
            let sep = if ascii { " > " } else { " ▸ " };
            let mut x = (bar.x + 1).min(right);
            for (part, ink) in [
                (project, theme.text().add_modifier(Modifier::BOLD)),
                (sep, theme.dim()),
                (l.tr("Agents", "Агенты"), theme.key_desc()),
                (sep, theme.dim()),
                (page, theme.key_desc()),
            ] {
                x = buf.set_stringn(x, bar.y, part, (right - x) as usize, ink).0;
            }
            x
        } else {
            let line = self
                .header_coords
                .get()
                .format_line(ascii, coord_width as usize);
            buf.set_stringn(
                bar.x,
                bar.y,
                line,
                coord_width as usize,
                theme.status_value(),
            )
            .0
        };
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
        let narrow = narrow || compact_agents;
        let compact = compact && !compact_agents;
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
        if agents && (compact_agents || bar.height >= 3) {
            let b = self.roster.badges();
            let n = b.unread_inbox_count.max(b.waiting_count);
            let pocket = self.roster.pult.stage.pocket.search(None, None, "").count();
            let y = bar.y + if compact_agents { 1 } else { 2 };
            let shift = if ascii { "Shift+" } else { "⇧" };
            let labels = [
                l.tr("Desk", "Пульт"),
                l.tr(
                    "Inbox",
                    if compact_agents {
                        "Вход."
                    } else {
                        "Входящие"
                    },
                ),
                l.tr("Tasks", "Задачи"),
                l.tr("Pocket", "Карман"),
                l.tr("History", "История"),
                l.tr("Automations", "Автоматизации"),
            ];
            if !compact_agents {
                x = bar.x.saturating_add(2).min(bar.right());
            }
            for (i, name) in labels.iter().enumerate() {
                if compact_agents && i != if self.roster.pocket_active { 3 } else { 1 } {
                    continue;
                }
                let active = i
                    == if self.roster.pocket_active {
                        3
                    } else {
                        usize::from(self.roster.inbox_active)
                    };
                let text = format!("{shift}{} {name}", i + 1);
                let count = match i {
                    1 => n,
                    3 => pocket,
                    _ => 0,
                };
                let badge = if count > 0 {
                    format!(" {count}")
                } else {
                    String::new()
                };
                if compact_agents {
                    x = x.max(
                        bar.right()
                            .saturating_sub((Span::raw(&text).width() + badge.len() + 2) as u16),
                    );
                }
                if x >= bar.right() {
                    break;
                }
                let style = if compact_agents && !self.roster.pocket_active {
                    theme.danger()
                } else {
                    theme.agents_tab(active)
                };
                let mut end = draw_tab(buf, bar, x, y, &text, 0, ascii, active, style);
                if count > 0 {
                    end = buf
                        .set_stringn(
                            end,
                            y,
                            badge,
                            (bar.right() - end) as usize,
                            if i == 1 { theme.danger() } else { theme.dim() },
                        )
                        .0;
                }
                if i < 2 || i == 3 {
                    self.mouse.hits.push(
                        Rect::new(x, y, end - x, 1),
                        HitTarget::Key(KeyCode::Char(char::from(b'1' + i as u8)), M::SHIFT),
                    );
                }
                x = end.saturating_add(3).min(bar.right());
            }
            return;
        }
        if bar.height < 3 || self.active == Screen::Agents {
            return;
        }
        x = bar.x.saturating_add(2).min(bar.right());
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
            put(&format!("{count}"), style);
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
