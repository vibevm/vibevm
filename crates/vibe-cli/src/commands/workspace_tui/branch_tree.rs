#![deny(unsafe_code)]
use crate::commands::tree::tui::ui::system::{
    cursor::{CursorState, paint_row_bg},
    panel::Panel,
};
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::{Theme, UiLang};
use crate::commands::tree::tui::theme::Tier;
use ratatui_core::{buffer::Buffer, layout::Rect, style::Style, widgets::Widget};
use ratatui_widgets::{block::Block, borders::BorderType};
use std::collections::HashSet;
const ASCII_BORDER: ratatui_core::symbols::border::Set = ratatui_core::symbols::border::Set {
    top_left: "+",
    top_right: "+",
    bottom_left: "+",
    bottom_right: "+",
    vertical_left: "|",
    vertical_right: "|",
    horizontal_top: "-",
    horizontal_bottom: "-",
};
pub(crate) fn frame(area: Rect, buf: &mut Buffer, theme: &Theme, title: &str) -> Rect {
    let mut block = Block::bordered()
        .border_type(BorderType::Rounded)
        .title(title)
        .style(theme.panel());
    if theme.tier() == Tier::T0 {
        block = block.border_set(ASCII_BORDER);
    }
    let inner = block.inner(area);
    block.render(area, buf);
    inner
}
pub(crate) fn line(area: Rect, row: u16, buf: &mut Buffer, style: Style, text: &str) {
    if area.width > 0 && row < area.height {
        buf.set_style(Rect::new(area.x, area.y + row, area.width, 1), style);
        buf.set_stringn(area.x, area.y + row, text, area.width as usize, style);
    }
}
pub(crate) fn ellipsize(text: &str, width: u16, theme: &Theme) -> String {
    use ratatui_core::text::Line;
    let text = text.replace(char::is_control, " ");
    if Line::raw(&text).width() <= usize::from(width) {
        return text;
    }
    let tail = if theme.tier() == Tier::T0 {
        "..."
    } else {
        "…"
    };
    let tail: String = tail.chars().take(usize::from(width)).collect();
    let available = usize::from(width).saturating_sub(Line::raw(&tail).width());
    let mut prefix = String::new();
    for c in text.chars() {
        if Line::raw(format!("{prefix}{c}")).width() > available {
            break;
        }
        prefix.push(c);
    }
    prefix + &tail
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BranchTreeGroup {
    Head,
    Local,
    Remote,
    Tags,
}
impl BranchTreeGroup {
    fn name(self, lang: UiLang) -> &'static str {
        match self {
            Self::Head => "HEAD",
            Self::Local => lang.tr("Local", "Локальные"),
            Self::Remote => lang.tr("Remote", "Удалённые"),
            Self::Tags => lang.tr("Tags", "Теги"),
        }
    }
    pub(crate) fn key(self) -> String {
        format!("group:{self:?}")
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BranchTreeItem {
    pub id: String,
    pub group: BranchTreeGroup,
    pub label: String,
    pub badge: Option<String>,
    pub delta: Option<String>,
    pub where_label: String,
    pub glyph_ascii: &'static str,
    pub glyph_unicode: &'static str,
    pub needs_alignment: bool,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum BranchTreeRowKind {
    Group(BranchTreeGroup),
    Folder(String),
    Item(BranchTreeItem),
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BranchTreeRow {
    pub key: String,
    pub depth: usize,
    pub collapsible: bool,
    pub collapsed: bool,
    pub count: usize,
    pub kind: BranchTreeRowKind,
}
impl BranchTreeRow {
    pub(crate) fn item(item: BranchTreeItem, depth: usize) -> Self {
        Self {
            key: item.id.clone(),
            depth,
            collapsible: false,
            collapsed: false,
            count: 0,
            kind: BranchTreeRowKind::Item(item),
        }
    }
}
pub(crate) struct BranchTreeModel(Vec<BranchTreeItem>);
impl BranchTreeModel {
    pub(crate) fn from_items(items: Vec<BranchTreeItem>) -> Self {
        Self(items)
    }
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub(crate) fn visible_rows(
        &self,
        collapsed: &HashSet<String>,
        filter: &str,
        lang: UiLang,
    ) -> Vec<BranchTreeRow> {
        use BranchTreeGroup::*;
        let mut rows = Vec::new();
        let query = filter.trim().to_lowercase();
        for group in [Head, Local, Remote, Tags] {
            let group_match = group.name(lang).to_lowercase().contains(&query);
            let mut items: Vec<_> = self
                .0
                .iter()
                .filter(|item| {
                    item.group == group
                        && (group_match || item.label.to_lowercase().contains(&query))
                })
                .collect();
            if items.is_empty() {
                continue;
            }
            let key = group.key();
            let folded = collapsed.contains(&key);
            rows.push(BranchTreeRow {
                key,
                depth: 0,
                collapsible: true,
                collapsed: folded,
                count: items.len(),
                kind: BranchTreeRowKind::Group(group),
            });
            if folded {
                continue;
            }
            // Sort path components together; keep the incoming newest-first tag order.
            if matches!(group, Local | Remote) {
                items.sort_by(|a, b| a.label.split('/').cmp(b.label.split('/')));
            }
            let mut folders = std::collections::HashMap::<String, usize>::new();
            'item: for item in items {
                let mut depth = 1;
                if matches!(group, Local | Remote) {
                    for (end, _) in item.label.match_indices('/') {
                        let path = &item.label[..end];
                        let key = format!("folder:{group:?}:{path}");
                        let index = *folders.entry(key.clone()).or_insert_with(|| {
                            let folded = collapsed.contains(&key);
                            rows.push(BranchTreeRow {
                                key,
                                depth,
                                collapsible: true,
                                collapsed: folded,
                                count: 0,
                                kind: BranchTreeRowKind::Folder(path.to_owned()),
                            });
                            rows.len() - 1
                        });
                        rows[index].count += 1;
                        if rows[index].collapsed {
                            continue 'item;
                        }
                        depth += 1;
                    }
                }
                rows.push(BranchTreeRow::item(item.clone(), depth));
            }
        }
        rows
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct BranchTreeOptions {
    pub show_where: bool,
    pub show_header: bool,
}
impl Default for BranchTreeOptions {
    fn default() -> Self {
        Self {
            show_where: true,
            show_header: true,
        }
    }
}
pub(crate) fn draw_branch_tree(
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
    lang: UiLang,
    title: &str,
    rows: &[BranchTreeRow],
    selected_key: Option<&str>,
    focused: bool,
) {
    draw_branch_tree_with_options(
        area,
        buf,
        theme,
        lang,
        title,
        rows,
        selected_key,
        focused,
        BranchTreeOptions::default(),
    );
}
pub(crate) fn draw_branch_tree_with_options(
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
    lang: UiLang,
    title: &str,
    rows: &[BranchTreeRow],
    selected_key: Option<&str>,
    focused: bool,
    options: BranchTreeOptions,
) {
    if area.is_empty() {
        return;
    }
    let inner = if !options.show_header && !options.show_where {
        Panel::paint(area, title, focused, theme, buf)
    } else {
        frame(area, buf, theme, title)
    };
    rows_with_options(
        inner,
        buf,
        theme,
        lang,
        rows,
        selected_key,
        focused,
        &[],
        options,
    );
}

pub(crate) fn draw_rows(
    inner: Rect,
    buf: &mut Buffer,
    theme: &Theme,
    lang: UiLang,
    rows: &[BranchTreeRow],
    selected_key: Option<&str>,
    focused: bool,
    family_prefixes: &[String],
) {
    rows_with_options(
        inner,
        buf,
        theme,
        lang,
        rows,
        selected_key,
        focused,
        family_prefixes,
        BranchTreeOptions::default(),
    );
}
fn rows_with_options(
    inner: Rect,
    buf: &mut Buffer,
    theme: &Theme,
    lang: UiLang,
    rows: &[BranchTreeRow],
    selected_key: Option<&str>,
    focused: bool,
    family_prefixes: &[String],
    options: BranchTreeOptions,
) {
    let ascii = theme.tier() == Tier::T0;
    let branch_w = if !options.show_where {
        inner.width
    } else if inner.width >= 44 {
        ((u32::from(inner.width) * 45 / 100) as u16).clamp(20, 34)
    } else {
        inner.width / 2
    };
    let where_width = inner.width.saturating_sub(branch_w.saturating_add(1));
    let left = Rect {
        width: branch_w,
        ..inner
    };
    let right = Rect {
        x: inner.right().saturating_sub(where_width),
        width: where_width,
        ..inner
    };
    let offset = u16::from(options.show_header);
    if options.show_header {
        line(inner, 0, buf, theme.dim(), lang.tr("BRANCH", "ВЕТКА"));
        line(right, 0, buf, theme.dim(), lang.tr("WHERE", "ГДЕ"));
    }
    let selected = rows
        .iter()
        .position(|r| Some(r.key.as_str()) == selected_key);
    let height = inner.height.saturating_sub(offset) as usize;
    let start = selected
        .unwrap_or(0)
        .saturating_sub(height.saturating_sub(1));
    for (i, row) in rows.iter().enumerate().skip(start).take(height) {
        let y = (i - start) as u16 + offset;
        let style = if !options.show_header && !options.show_where {
            if selected == Some(i) {
                let row = Rect::new(inner.x.saturating_sub(1), inner.y + y, inner.width + 2, 1);
                paint_row_bg(
                    row,
                    if focused {
                        CursorState::Active
                    } else {
                        CursorState::Inactive
                    },
                    theme,
                    buf,
                );
                if focused {
                    theme.cursor_active()
                } else {
                    theme.cursor_inactive()
                }
            } else {
                theme.panel_body(focused)
            }
        } else if focused && selected == Some(i) {
            theme.selection()
        } else {
            theme.text()
        };
        let prefix = family_prefixes
            .get(i)
            .cloned()
            .unwrap_or_else(|| "  ".repeat(row.depth.min(inner.width as usize)));
        if let BranchTreeRowKind::Item(item) = &row.kind {
            let glyph = if ascii {
                item.glyph_ascii
            } else {
                item.glyph_unicode
            };
            let label = if row.depth > 1 && family_prefixes.get(i).is_none() {
                item.label.rsplit('/').next().unwrap_or_default()
            } else {
                &item.label
            };
            let mut text = format!("{prefix}{glyph} {label}");
            if let Some(badge) = &item.badge {
                text.push(' ');
                text.push_str(badge);
            }
            if item.needs_alignment {
                text.push_str(" [needs alignment]");
            }
            let delta = item
                .delta
                .as_ref()
                .map(|d| format!(" {d}"))
                .unwrap_or_default();
            let w = ratatui_core::text::Line::raw(&delta).width();
            let text = if !delta.is_empty() && branch_w as usize > w + 4 {
                format!("{}{delta}", ellipsize(&text, branch_w - w as u16, theme))
            } else {
                ellipsize(&format!("{text}{delta}"), branch_w, theme)
            };
            line(left, y, buf, style, &text);
            line(
                right,
                y,
                buf,
                style,
                &ellipsize(&item.where_label, where_width, theme),
            );
        } else {
            let name = match &row.kind {
                BranchTreeRowKind::Group(group) => group.name(lang),
                BranchTreeRowKind::Folder(path) => path.rsplit('/').next().unwrap_or_default(),
                _ => continue,
            };
            let marker = match (ascii, row.collapsed) {
                (true, true) => "+",
                (true, false) => "-",
                (false, true) => "▸",
                (false, false) => "▾",
            };
            line(
                inner,
                y,
                buf,
                style,
                &ellipsize(
                    &format!("{prefix}{marker} {name} ({})", row.count),
                    inner.width,
                    theme,
                ),
            );
        }
    }
}

#[cfg(test)]
#[path = "branch_tree_panel_tests.rs"]
mod branch_tree_panel_tests;
