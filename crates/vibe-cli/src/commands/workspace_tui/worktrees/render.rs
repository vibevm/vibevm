specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-WORKTREES");
use super::*;
use crate::commands::tree::tui::theme::{Role, Tier};
use crate::commands::tree::tui::ui::{action_pill, active_selection};
use ratatui_core::{style::Modifier, widgets::Widget};
use ratatui_widgets::{block::Block, borders::BorderType};

pub(super) const ASCII_BORDER: ratatui_core::symbols::border::Set =
    ratatui_core::symbols::border::Set {
        top_left: "+",
        top_right: "+",
        bottom_left: "+",
        bottom_right: "+",
        vertical_left: "|",
        vertical_right: "|",
        horizontal_top: "-",
        horizontal_bottom: "-",
    };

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
impl WorkspaceApp {
    pub(in crate::commands::workspace_tui) fn draw_worktrees(
        &mut self,
        mut a: Rect,
        buf: &mut Buffer,
    ) {
        if self.worktrees.columns_mode {
            self.draw_worktree_columns(a, buf);
            return;
        }
        let selector = self.is_selector();
        let p = self.worktree_prefs;
        let w = &mut self.worktrees;
        let mut l = Layout::default();
        if a.is_empty() {
            w.layout = l;
            return;
        }
        let bar = line(&mut a);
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
        let on = |b| if b { "ON" } else { "OFF" };
        for (hot, text) in [
            (
                'v',
                if p.default_view == View::Auto {
                    format!("Auto({:?})", l.view)
                } else {
                    format!("{:?}", p.default_view)
                },
            ),
            ('h', format!("Family: {}", on(p.family_mode))),
            (
                'c',
                format!(
                    "Color: {}",
                    if p.color_heuristic { "Rainbow" } else { "Mono" }
                ),
            ),
            (
                'w',
                format!(
                    "Area: {}",
                    if p.treemap_metric == TreemapMetric::DiskBytes {
                        "Disk"
                    } else {
                        "Family"
                    }
                ),
            ),
            ('z', format!("Files: {}", on(p.right_pane_visible))),
        ] {
            if x >= bar.right() {
                break;
            }
            let (end, _) = buf.set_stringn(
                x,
                bar.y,
                format!("[{text}]"),
                usize::from(bar.right() - x),
                if (hot == 'z' && w.files_focus) || (hot == 'v' && !w.files_focus) {
                    active_selection(&self.theme)
                } else if (hot == 'h' && !p.family_mode)
                    || (hot == 'z' && !p.right_pane_visible)
                    || (hot == 'c' && !p.color_heuristic)
                {
                    self.theme.status_bar()
                } else {
                    action_pill(&self.theme)
                },
            );
            l.pills.push((Rect::new(x, bar.y, end - x, 1), hot));
            x = end.saturating_add(1);
        }
        if x < bar.right() {
            buf.set_stringn(
                x,
                bar.y,
                actions::format_keybar(selector, self.lang, self.theme.tier() == Tier::T0),
                usize::from(bar.right() - x),
                self.theme.dim(),
            );
        }
        if let Some(msg) = &w.model.warning {
            let r = line(&mut a);
            if !r.is_empty() {
                buf.set_stringn(r.x, r.y, msg, r.width.into(), self.theme.dim());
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
                "Tab: switch slot",
                bar.width as usize,
                self.theme.status_bar(),
            );
        }
        l.right = right;
        l.files_rect = right;
        l.places_rect = a;
        let ascii = self.theme.tier() == Tier::T0;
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
                    "Disk incomplete: descendants. "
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
            let mut style =
                self.theme
                    .worktree_accent(tile.token.slot, tile.token.step, &self.color_policy);
            let current = Some(tile.id) == selected;
            if current && l.view == View::List && r.height == 1 {
                style = if w.files_focus {
                    self.theme.row_selection()
                } else {
                    active_selection(&self.theme)
                };
                buf.set_style(r, style);
            }
            if r.height >= 3 && r.width >= 4 {
                let base = self.theme.color(Role::Base);
                let active = current && !w.files_focus;
                let block = if ascii {
                    Block::bordered().border_set(ASCII_BORDER)
                } else if active {
                    Block::bordered().border_type(BorderType::Double)
                } else {
                    Block::bordered().border_type(BorderType::Rounded)
                }
                .style(style.bg(base));
                let inner = block.inner(r);
                block.render(r, buf);
                if inner.is_empty() {
                    continue;
                }
                let fill = self.theme.worktree_tile_fill(
                    tile.token.slot,
                    tile.token.step,
                    current,
                    &self.color_policy,
                );
                let body = self.theme.text().bg(fill.unwrap_or(base));
                buf.set_style(inner, body);
                let header = if active {
                    active_selection(&self.theme)
                } else if current {
                    self.theme.row_selection()
                } else {
                    body.add_modifier(Modifier::BOLD)
                };
                let node = &w.model.nodes[tile.id];
                let title_name = node
                    .branch
                    .as_deref()
                    .map(repos::safe_text)
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| node.label.clone());
                let marker = if active { ">" } else { " " };
                let title = format!("{marker}{}#{} {title_name}", tile.prefix, node.slot);
                let Rect {
                    x,
                    y,
                    width,
                    height,
                } = inner;
                buf.set_style(Rect::new(x, y, width, 1), header);
                buf.set_stringn(x, y, title, width.into(), header);
                let path = &node.key.path;
                if height >= 2 {
                    let bytes = self.dir_cache.peek(path).and_then(|m| m.disk_bytes);
                    let text = metrics(
                        bytes,
                        l.cluster_total_bytes,
                        node.live_descendant_count,
                        ascii,
                    );
                    buf.set_stringn(x, y + 1, text, width.into(), body);
                }
                if height >= 3 {
                    let detail = if p.family_mode && !node.children.is_empty() {
                        format!(
                            " {} {} children",
                            if ascii { ">" } else { "▸" },
                            node.children.len()
                        )
                    } else {
                        let name = path
                            .file_name()
                            .unwrap_or(path.as_os_str())
                            .to_string_lossy();
                        let primary = if node.primary { " [primary]" } else { "" };
                        format!(" {}{primary}", repos::safe_text(&name))
                    };
                    buf.set_stringn(x, y + 2, detail, width.into(), body);
                }
                continue;
            } else if l.view == View::Treemap {
                buf.set_style(r, style.add_modifier(Modifier::UNDERLINED));
            }
            let text = format!(
                "{}{}{}",
                if current && !w.files_focus { ">" } else { " " },
                tile.prefix,
                w.model.nodes[tile.id].label
            );
            buf.set_stringn(r.x, r.y, text, r.width.into(), style);
        }
        if w.model.nodes.is_empty() && !a.is_empty() {
            buf.set_stringn(
                a.x,
                a.y,
                "No worktrees loaded",
                a.width.into(),
                self.theme.dim(),
            );
        }
        w.layout = l;
        if self.worktrees.dual.quick_preview {
            if let Some(p) = &self.worktrees.preview_cache {
                for (i, line) in p.text.lines().take(right.height as usize).enumerate() {
                    buf.set_stringn(
                        right.x,
                        right.y + i as u16,
                        line,
                        right.width as usize,
                        self.theme.text(),
                    );
                }
            }
        } else if self.embedded_visible() {
            self.embedded_files
                .set_host_focused(self.worktrees.files_focus);
            self.embedded_files.draw(
                right,
                buf,
                &self.theme,
                &self.color_policy,
                &self.dir_cache,
                self.lang,
            );
        }
    }
}
