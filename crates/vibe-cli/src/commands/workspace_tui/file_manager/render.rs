specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL");
use super::*;
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{
        theme::{Role, Theme, worktree_color::WorktreeColorPolicy},
        ui::{DangerModal, active_selection, hit_map::HitTarget},
    },
};
use ratatui_core::{buffer::Buffer, layout::Rect, widgets::Widget};
use ratatui_widgets::paragraph::Paragraph;
fn safe(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).collect()
}
impl FileManagerWidget {
    pub fn draw(
        &mut self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        policy: &WorktreeColorPolicy,
        cache: &DirMetaCache,
        lang: UiLang,
    ) {
        self.hits.clear();
        if area.is_empty() {
            return;
        }
        if let Modal::Viewer(v) = &self.modal {
            Paragraph::new(v.text.as_str())
                .scroll((v.scroll, 0))
                .render(area, buf);
            return;
        }
        let count = if self.mode == FileManagerMode::DualPane {
            2
        } else {
            1
        };
        let width = area.width / count;
        let height = area.height.saturating_sub(2) as usize;
        let g = theme.glyphs();
        for i in 0..count {
            let x = area.x + i * width;
            let w = if i + 1 == count {
                area.right() - x
            } else {
                width
            };
            let pane = &self.panes[i as usize];
            let focused = self.host_focused && self.focus == i as usize;
            buf.set_stringn(
                x,
                area.y,
                safe(&pane.root.display().to_string()),
                w as usize,
                if focused { theme.accent() } else { theme.dim() },
            );
            let start = (pane.cursor + 1).saturating_sub(height);
            for (y, (idx, (path, dir))) in pane
                .visible()
                .enumerate()
                .skip(start)
                .take(height)
                .enumerate()
            {
                let rect = Rect::new(x, area.y + 1 + y as u16, w, 1);
                self.hits.push(
                    rect,
                    HitTarget::Row {
                        pane: i as u8,
                        index: idx,
                    },
                );
                let mut style = theme.text();
                let mut prefix = String::new();
                let mut branch = String::new();
                if let Some(row) = cache.peek(path) {
                    if row.git_common_dir.is_some() {
                        prefix.push_str(g.wt_stripe);
                        style = theme.worktree_accent(
                            row.rainbow_slot.unwrap_or(0),
                            u8::from(row.parent_family_id.is_some()),
                            policy,
                        );
                        if let Some(b) = &row.worktree_branch {
                            branch = format!(" [{}]", safe(b));
                        }
                    }
                    if row.vibe_coord.is_some() {
                        prefix.push_str(g.vibe_folder);
                        if branch.is_empty() {
                            style = theme.badge(Role::VibeOrange)
                        }
                    }
                }
                let name = safe(&path.file_name().unwrap_or_default().to_string_lossy());
                let mark = if pane.marks.contains(path) { '*' } else { ' ' };
                if pane.cursor == idx && self.focus == i as usize {
                    style = if focused {
                        active_selection(theme)
                    } else {
                        theme.row_selection()
                    };
                    buf.set_style(rect, style);
                }
                let cursor = if pane.cursor == idx && focused {
                    '>'
                } else {
                    ' '
                };
                buf.set_stringn(
                    x,
                    rect.y,
                    format!(
                        "{cursor}{mark}{prefix}{name}{}{branch}",
                        if *dir { "/" } else { "" }
                    ),
                    w as usize,
                    style,
                );
            }
        }
        let footer = match &self.modal {
            Modal::Filter => format!("Filter: {}", self.panes[self.focus].filter),
            Modal::Name { kind, text } => format!(
                "{}: {text}",
                if *kind == 7 {
                    "Directory name"
                } else {
                    "Rename to"
                }
            ),
            Modal::Loading(_) => "Reading preview…".into(),
            _ if self.op.is_some() => "Working…".into(),
            _ if !self.status.is_empty() => {
                if g.wt_stripe.is_ascii() {
                    self.status.replace("CoW ✓", "CoW OK")
                } else {
                    self.status.clone()
                }
            }
            _ if self.panes[self.focus].truncated => "Listing limited to 4096 entries".into(),
            _ => "F3 View  F4 Edit  F5 Copy  F6 Move  F7 Mkdir  F8 Delete".into(),
        };
        buf.set_stringn(
            area.x,
            area.bottom() - 1,
            safe(&footer),
            area.width as usize,
            theme.status_bar(),
        );
        if let Modal::Danger(paths, state) = &self.modal {
            DangerModal::new(
                "Delete selected entries?",
                paths
                    .iter()
                    .take(6)
                    .map(|p| safe(&p.display().to_string()))
                    .collect(),
                format!("{} selected; cannot undo", paths.len()),
                lang,
            )
            .render(area, buf, theme, state)
        }
    }
}
