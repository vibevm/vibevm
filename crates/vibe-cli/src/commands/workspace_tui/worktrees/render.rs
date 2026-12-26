#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-WORKTREES");
use super::*;
use crate::commands::tree::tui::theme::{Role, Tier};
use crate::commands::tree::tui::ui::system::{
    cursor::{CursorState, paint_row_bg},
    hint_bar::McKeyBar,
    panel::Panel,
    screen_frame::ScreenFrame,
    wrap,
};
use ratatui_core::{style::Style, text::Line};
fn cursor(current: bool, files: bool) -> CursorState {
    match (current, files) {
        (false, _) => CursorState::None,
        (true, true) => CursorState::Inactive,
        _ => CursorState::Active,
    }
}
fn metrics(bytes: Option<u64>, total: Option<u64>, descendants: usize, ascii: bool) -> String {
    let fam = 1 + descendants;
    let Some(b) = bytes else {
        return format!(" fam {fam}");
    };
    let mut text = match b {
        0..1024 => format!(" {b} B"),
        1024..1048576 => format!(" {:.1} KiB", b as f64 / 1024.),
        1048576..1073741824 => format!(" {:.1} MiB", b as f64 / 1048576.),
        _ => format!(" {:.1} GiB", b as f64 / 1073741824.),
    };
    if let Some(tot) = total.filter(|&t| t > 0) {
        let pct = ((u128::from(b) * 100) / u128::from(tot)).min(100);
        text.push_str(&format!(" ({pct}%)"));
    }
    if descendants > 0 {
        let sep = if ascii { " | " } else { " · " };
        text.push_str(&format!("{sep}fam {fam}"));
    }
    text
}

fn line(a: &mut Rect) -> Rect {
    let r = Rect::new(a.x, a.y, a.width, a.height.min(1));
    a.y += r.height;
    a.height -= r.height;
    r
}
fn coordinate(node: &inventory::Node) -> String {
    let coord = if node.place_label.is_empty() {
        node.label.clone()
    } else {
        node.display_coordinate()
    };
    repos::safe_text(coord.trim_end_matches(" [locked]"))
}
// Keep the same slot number on framed and compact tiles, even when clipped.
fn tile_label(id: u64, name: &str, width: u16, tier: Tier) -> String {
    let width = usize::from(width);
    if Line::raw(name).width() <= width {
        return name.to_owned();
    }
    let ordinal = format!("#{id}");
    let room = width.saturating_sub(ordinal.len() + 1);
    if room <= if tier == Tier::T0 { 3 } else { 1 } {
        return ordinal;
    }
    format!("{ordinal} {}", wrap::truncate_head(name, room, tier))
}
impl WorkspaceApp {
    pub(in crate::commands::workspace_tui) fn draw_worktrees(
        &mut self,
        mut a: Rect,
        buf: &mut Buffer,
    ) {
        if a.is_empty() {
            self.worktrees.layout = Layout::default();
            return;
        }
        let lang = self.lang;
        super::super::projects::breadcrumb(
            a,
            buf,
            &self.theme,
            lang.tr("Worktrees", "Рабочие деревья"),
        );
        let mut frame = ScreenFrame::plan(a);
        if a.height <= 24
            && let Some(row) = frame.air_row.take()
        {
            frame.body.y = row.y;
            frame.body.height += 1;
        }
        let bar = frame.context;
        if bar.is_empty() {
            self.worktrees.layout = Layout::default();
            return;
        }
        a = frame.body;
        if self.worktrees.columns_mode {
            self.draw_worktree_columns(bar, a, frame.hints, buf);
            self.draw_worktree_keys(frame.hints, buf);
            return;
        }
        let p = self.worktree_prefs;
        self.update_sidebar();
        let w = &mut self.worktrees;
        if a.height >= 22 && !p.right_pane_visible && p.default_view == View::List {
            a.height -= 2;
            let y = a.bottom();
            buf.set_stringn(
                a.x,
                y,
                lang.tr(
                    "V: view · G: group · H: family · C: colors · Z: files · X: cleanup",
                    "V: вид · G: группы · H: семья · C: цвета · Z: файлы · X: очистка",
                ),
                a.width.into(),
                self.theme.dim(),
            );
            if let Some(node) = w.cursor().and_then(|i| w.model.nodes.get(i)) {
                let (state, _, agent, age) = w.sidebar.info(node, lang, &self.theme);
                let mode = if w.sidebar.cleanup {
                    lang.tr("Cleanup", "Очистка")
                } else {
                    lang.tr("Worktree", "Рабочее дерево")
                };
                let text = format!("{mode} · {} · {state} · {agent} · {age}", coordinate(node));
                buf.set_stringn(
                    a.x,
                    y + 1,
                    text,
                    a.width.into(),
                    self.theme.role_fg(Role::Text),
                );
            }
        }
        let mut l = Layout::default();
        buf.set_style(bar, self.theme.status_bar());
        let width = if p.right_pane_visible && a.width >= 2 {
            ((u32::from(a.width) * u32::from(p.split_percent)) / 100).max(1) as u16
        } else {
            a.width
        };
        l.view = match p.default_view {
            View::Auto if w.model.nodes.len() > usize::from(p.auto_threshold) && width >= 20 => {
                View::Bricks
            }
            View::Auto => View::List,
            View::Bricks if width < 20 => View::List,
            v => v,
        };
        let mut x = bar.x;
        let name = match l.view {
            View::Bricks => lang.tr("Bricks", "Плитки"),
            View::Treemap => lang.tr("Treemap", "Карта"),
            _ if p.family_mode => lang.tr("Tree", "Дерево"),
            _ => lang.tr("List", "Список"),
        };
        let ascii = self.theme.tier() == Tier::T0;
        let arrow = if ascii { " v" } else { " ▾" };
        let on = |enabled| {
            if enabled {
                lang.tr("on", "вкл")
            } else {
                lang.tr("off", "выкл")
            }
        };
        let auto = if p.default_view == View::Auto {
            lang.tr("Auto: ", "Авто: ")
        } else {
            ""
        };
        for (hot, label, value) in [
            ('v', lang.tr("View", "Вид"), format!("{auto}{name}{arrow}")),
            (
                'g',
                lang.tr("Group by", "Группировка"),
                format!("{}{arrow}", w.sidebar.group_label(lang)),
            ),
            ('h', lang.tr("Family", "Семья"), on(p.family_mode).into()),
            (
                'c',
                lang.tr("Colors", "Цвета"),
                on(p.color_heuristic).into(),
            ),
            (
                'z',
                lang.tr("Files", "Файлы"),
                if p.right_pane_visible {
                    lang.tr("shown", "видны")
                } else {
                    lang.tr("hidden", "скрыты")
                }
                .into(),
            ),
            (
                'w',
                lang.tr("Tile size", "Размер плиток"),
                if p.treemap_metric == TreemapMetric::DiskBytes {
                    lang.tr("Disk", "Диск")
                } else {
                    lang.tr("Family", "Семья")
                }
                .into(),
            ),
        ] {
            if hot == 'w' && l.view != View::Treemap {
                continue;
            }
            let text = format!("{label}: {value}");
            if x >= bar.right() || Line::raw(&text).width() > usize::from(bar.right() - x) {
                continue;
            }
            if x > bar.x {
                buf.set_string(
                    x - 2,
                    bar.y,
                    if ascii { "|" } else { "·" },
                    self.theme.dim(),
                );
            }
            let (end, _) = buf.set_stringn(
                x,
                bar.y,
                text,
                usize::from(bar.right() - x),
                self.theme
                    .role_fg(if hot == 'v' { Role::Rose } else { Role::Foam }),
            );
            l.pills.push((Rect::new(x, bar.y, end - x, 1), hot));
            x = end.saturating_add(3);
        }
        if let Some(msg) = &w.model.warning {
            let r = line(&mut a);
            if !r.is_empty() {
                buf.set_stringn(
                    r.x,
                    r.y,
                    format!("! {msg}"),
                    r.width.into(),
                    self.theme.status_warn(),
                );
            }
        }
        let full = a;
        let mut right = Rect::new(a.x + width, a.y, a.width - width, a.height);
        a.width = width;
        if w.places_slot_index() == Some(1) {
            right.x = full.x;
            a.x = right.right();
        }
        if p.right_pane_visible && full.width < 64 {
            if w.is_files_focused() {
                right = full;
                a = Rect::default();
            } else {
                a = full;
                right = Rect::default();
            }
            l.pills.clear();
            buf.set_stringn(
                bar.x,
                bar.y,
                " ".repeat(bar.width as usize),
                bar.width as usize,
                self.theme.status_bar(),
            );
            buf.set_stringn(
                bar.x,
                bar.y,
                lang.tr("Tab: switch slot", "Tab: сменить слот"),
                bar.width as usize,
                self.theme.status_bar(),
            );
        }
        l.right = right;
        l.files_rect = right;
        l.places_rect = a;
        let mut info = Rect::default();
        if l.view == View::Treemap {
            treemap::reveal(w, p);
            if !w.zoom.is_empty() {
                let r = line(&mut a);
                let mut x = r.x;
                for (key, token, _) in &w.zoom {
                    if x >= r.right() || r.is_empty() {
                        break;
                    }
                    if let Some(i) = w.model.resolve(key) {
                        let label = &w.model.nodes[i].label;
                        (x, _) = buf.set_stringn(
                            x,
                            r.y,
                            format!("{} {} ", label, if ascii { ">" } else { "›" }),
                            usize::from(r.right() - x),
                            self.theme
                                .worktree_accent(token.slot, token.step, &self.color_policy),
                        );
                    }
                }
            }
            info = line(&mut a);
        }
        if l.view == View::List && a.width >= 10 && a.height >= 4 {
            a = Panel::paint(
                a,
                lang.tr("Place", "Место"),
                !w.files_focus,
                &self.theme,
                buf,
            );
        }
        l.area = a;
        match l.view {
            View::Bricks => bricks::layout(w, &mut l, p, &self.dir_cache),
            View::Treemap => treemap::layout(w, &mut l, p, &self.dir_cache),
            _ => list::layout(w, &mut l, p, ascii),
        }
        if !info.is_empty() {
            let pos = w
                .cursor()
                .and_then(|i| l.order.iter().position(|v| *v == i))
                .unwrap_or(0);
            let text = format!(
                "{}{}",
                if l.fallback {
                    lang.tr("Disk incomplete: descendants. ", "Нет размера: потомки. ")
                } else {
                    ""
                },
                if l.order.len() > l.page_size {
                    format!(
                        "PgUp/PgDn {}/{}",
                        pos / l.page_size + 1,
                        l.order.len().div_ceil(l.page_size)
                    )
                } else {
                    String::new()
                }
            );
            buf.set_stringn(info.x, info.y, text, info.width.into(), self.theme.dim());
        }
        let selected = w.cursor();
        for tile in &l.tiles {
            let r = tile.rect;
            if r.is_empty() {
                continue;
            }
            let current = Some(tile.id) == selected;
            let active = current && !w.files_focus;
            let node = &w.model.nodes[tile.id];
            let tier = self.theme.tier();
            let title_name = w.sidebar.title(node, coordinate(node), lang);

            let state = cursor(current, w.files_focus);
            if l.view == View::List {
                list::draw_row(w, tile, &title_name, current, &self.theme, lang, buf);
                continue;
            }
            let (word, _, provider, _) = w.sidebar.info(node, lang, &self.theme);
            let title_name = format!("{word} {provider} {title_name}");
            let mark = |mut area: Rect, buf: &mut Buffer| {
                if provider != "—" && area.width >= 6 {
                    let style = signals::style(
                        self.theme.role_fg(Role::Iris),
                        w.sidebar.creating.contains(&node.key.path),
                    );
                    buf.set_string(area.x, area.y, signals::glyph(provider), style);
                    area.x += 2;
                    area.width -= 2;
                }
                area
            };
            if r.height >= 3 && r.width >= 10 {
                let base = self.theme.color(Role::Base);
                let inner = Panel::paint(r, "", active, &self.theme, buf);
                let fill = self.theme.worktree_tile_fill(
                    tile.token.slot,
                    tile.token.step,
                    current,
                    &self.color_policy,
                );
                let body = self.theme.text().bg(fill.unwrap_or(base));
                buf.set_style(inner, body);
                let Rect {
                    x,
                    y,
                    width,
                    height,
                } = inner;
                let header = paint_row_bg(Rect::new(x, y, width, 1), state, &self.theme, buf);
                let header = mark(header, buf);
                let title = format!("#{} {title_name}", node.slot);
                let title = tile_label(node.slot, &title, header.width, tier);
                buf.set_stringn(
                    header.x,
                    y,
                    title,
                    header.width.into(),
                    if current {
                        Style::new()
                    } else {
                        self.theme.panel_title(false)
                    },
                );
                let path = &node.key.path;
                if height >= 2 {
                    let bytes = self.dir_cache.peek(path).and_then(|m| m.disk_bytes);
                    let text = metrics(
                        bytes,
                        l.cluster_total_bytes,
                        node.live_descendant_count,
                        ascii,
                    );
                    buf.set_stringn(
                        x,
                        y + 1,
                        text.replace("fam", lang.tr("fam", "семья")),
                        width.into(),
                        body,
                    );
                }
                if height >= 3 {
                    let detail = if p.family_mode && !node.children.is_empty() {
                        format!(
                            " {} {} {}",
                            if ascii { ">" } else { "▸" },
                            node.children.len(),
                            lang.tr("children", "потомков")
                        )
                    } else {
                        let name = path
                            .file_name()
                            .unwrap_or(path.as_os_str())
                            .to_string_lossy();
                        let primary = if node.primary {
                            if Line::raw(name.as_ref()).width()
                                + 1
                                + Line::raw(lang.tr(" [primary]", " [основное]")).width()
                                > usize::from(width)
                            {
                                lang.tr(" [pri]", " [осн.]")
                            } else {
                                lang.tr(" [primary]", " [основное]")
                            }
                        } else {
                            ""
                        };
                        format!(" {}{primary}", repos::safe_text(&name))
                    };
                    let detail = wrap::truncate_tail(&detail, width.into(), tier);
                    buf.set_stringn(x, y + 2, detail, width.into(), body);
                }
                continue;
            }
            let a = paint_row_bg(Rect { height: 1, ..r }, state, &self.theme, buf);
            let a = mark(a, buf);
            let width = a.width.saturating_sub(1);
            let text = tile_label(
                node.slot,
                &format!("#{} {title_name}", node.slot),
                width,
                tier,
            );
            buf.set_stringn(
                a.x,
                a.y,
                text,
                width.into(),
                if current {
                    Style::new()
                } else {
                    self.theme.ref_badge()
                },
            );
        }
        if w.model.nodes.is_empty() && !a.is_empty() {
            buf.set_stringn(
                a.x,
                a.y,
                lang.tr("No worktrees loaded", "Нет рабочих деревьев"),
                a.width.into(),
                self.theme.dim(),
            );
        }
        w.layout = l;
        if self.worktrees.dual.quick_preview {
            if let Some(p) = &self.worktrees.preview_cache {
                p.draw_quick(right, buf, &self.theme, self.lang);
            }
        } else if self.embedded_visible() {
            self.embedded_files
                .set_host_focused(self.worktrees.files_focus);
            self.embedded_files.draw_with_owner(
                right,
                buf,
                &self.theme,
                &self.color_policy,
                &self.dir_cache,
                self.lang,
                Some(frame.hints),
            );
        }
        self.draw_worktree_keys(frame.hints, buf);
    }
    fn draw_worktree_keys(&mut self, row: Rect, buf: &mut Buffer) {
        if self.embedded_focused() && !self.worktrees.dual.quick_preview {
            return;
        }
        let l = self.lang;
        let names = [
            "search", "menu", "relink", "agent", "copy", "move", "create", "remove", "menu", "quit",
        ];
        let labels = match l {
            UiLang::En => [
                "Search", "Menu", "Relink", "Agent", "Copy", "Move", "New", "Remove", "PullDn",
                "Quit",
            ],
            UiLang::Ru => [
                "Поиск",
                "Меню",
                "Связать",
                "Агент",
                "Копировать",
                "Перенести",
                "Новое",
                "Удалить",
                "Верх",
                "Выход",
            ],
        };
        let compact = match l {
            UiLang::En => [
                "Find", "Menu", "Link", "Agent", "Copy", "Move", "New", "Del", "Pull", "Quit",
            ],
            UiLang::Ru => [
                "Поиск",
                "Меню",
                "Связь",
                "Агент",
                "Коп.",
                "Пер.",
                "Новое",
                "Уд.",
                "Верх",
                "Выход",
            ],
        };
        let mut slots = vec![];
        for (i, name) in names.into_iter().enumerate() {
            let default = format!("F{}", i + 1);
            let key = if self.is_selector() && matches!(i, 3..=5 | 7) {
                String::new()
            } else if matches!(i, 0 | 9) {
                actions_catalog::sync::live_label(
                    &self.user_keymap,
                    &self.actions.keymap,
                    "core",
                    name,
                    &default,
                )
            } else {
                self.worktrees.shortcut(name, &default)
            };
            slots.push((key, labels[i], compact[i]));
        }
        if slots[8].0 == slots[1].0 {
            slots[8].0.clear();
        }
        self.worktrees.layout.key_hits = McKeyBar::paint(row, &slots, &self.theme, buf)
            .into_iter()
            .map(|h| {
                (
                    Rect::new(h.x, row.y, h.width, 1),
                    h.original_index as u8 + 1,
                )
            })
            .collect();
    }
}
