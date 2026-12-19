#![deny(unsafe_code)]
use crate::commands::tree::tui::ui::system::{
    cursor::{CursorState, paint_row_bg},
    panel::Panel,
    table::*,
    wrap,
};
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::{Theme, UiLang};
use crate::commands::tree::tui::theme::Tier;
use ratatui_core::{buffer::Buffer, layout::Rect, style::Style};
use std::collections::HashSet;
pub(crate) fn frame(area: Rect, buf: &mut Buffer, theme: &Theme, title: &str) -> Rect {
    Panel::paint(area, title.trim(), false, theme, buf)
}
pub(crate) fn line(area: Rect, row: u16, buf: &mut Buffer, style: Style, text: &str) {
    if area.width > 0 && row < area.height {
        buf.set_style(Rect::new(area.x, area.y + row, area.width, 1), style);
        buf.set_stringn(area.x, area.y + row, text, area.width as usize, style);
    }
}
pub(crate) fn ellipsize(text: &str, width: u16, theme: &Theme) -> String {
    wrap::truncate_tail(
        &text.replace(char::is_control, " "),
        width.into(),
        theme.tier(),
    )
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
    let inner = Panel::paint(area, title.trim(), focused, theme, buf);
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
    if inner.is_empty() {
        return;
    }
    let delta_width = rows
        .iter()
        .filter_map(|row| match &row.kind {
            BranchTreeRowKind::Item(i) => i.delta.as_ref().map(String::len),
            _ => None,
        })
        .max()
        .unwrap_or(0);
    let mut cols = vec![TableCol {
        id: "branch",
        title: lang.tr("BRANCH", "ВЕТКА").into(),
        min: 16,
        weight: 1,
        align: TableAlign::Left,
        truncate: TruncateMode::Head,
        drop_rank: None,
    }];
    if delta_width > 0 {
        cols.push(TableCol {
            id: "delta",
            title: "+/-".into(),
            min: delta_width as u16,
            weight: 0,
            align: TableAlign::Right,
            truncate: TruncateMode::Tail,
            drop_rank: Some(2),
        });
    }
    if options.show_where {
        cols.push(TableCol {
            id: "where",
            title: lang.tr("WHERE", "ГДЕ").into(),
            min: 14,
            weight: 2,
            align: TableAlign::Left,
            truncate: TruncateMode::Tail,
            drop_rank: Some(1),
        });
    }
    let geom = TableGeometry::plan(inner.width, &cols);
    let Some(first) = geom.columns.first() else {
        return;
    };
    let offset = u16::from(options.show_header);
    if options.show_header {
        paint_table_header(inner, &geom, &cols, theme, buf);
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
        let full = Rect::new(inner.x, inner.y + y, inner.width, 1);
        let marked = selected == Some(i);
        let state = match (marked, focused) {
            (false, _) => CursorState::None,
            (true, true) => CursorState::Active,
            _ => CursorState::Inactive,
        };
        let gutter =
            if inner.width >= 16 && inner.x > buf.area.x && inner.right() < buf.area.right() {
                1
            } else {
                0
            };
        let painted = paint_row_bg(
            Rect::new(
                full.x.saturating_sub(gutter),
                full.y,
                full.width + 2 * gutter,
                1,
            ),
            state,
            theme,
            buf,
        );
        let cell = painted.intersection(full);
        let style = match state {
            CursorState::Active => theme.cursor_active(),
            CursorState::Inactive => theme.cursor_inactive(),
            CursorState::None => theme.panel_body(focused),
        };
        let prefix = family_prefixes
            .get(i)
            .cloned()
            .unwrap_or_else(|| "  ".repeat(row.depth.min(inner.width.into())));
        if let BranchTreeRowKind::Item(item) = &row.kind {
            let glyph = if ascii {
                item.glyph_ascii
            } else {
                item.glyph_unicode
            };
            let label = if row.depth > 1 && family_prefixes.get(i).is_none() {
                item.label.rsplit("/").next().unwrap_or_default()
            } else {
                &item.label
            };
            let width = usize::from(first.width.saturating_sub(cell.x - full.x));
            let prefix = wrap::truncate_head(&prefix, width.saturating_sub(11), theme.tier());
            let lead = format!("{prefix}{glyph} ");
            let room = width.saturating_sub(ratatui_core::text::Line::raw(&lead).width());
            let badge = if item.needs_alignment {
                lang.tr("[needs alignment]", "[нужно выровнять]")
            } else {
                item.badge.as_deref().unwrap_or_default()
            };
            let badge_width = ratatui_core::text::Line::raw(badge).width() + 1;
            let show = !badge.is_empty() && room >= badge_width + 9;
            let name = wrap::truncate_head(
                &label.replace(char::is_control, " "),
                if show { room - badge_width } else { room },
                theme.tier(),
            );
            let title = format!("{lead}{name}");
            let mut values = vec![title.as_str()];
            if delta_width > 0 {
                values.push(item.delta.as_deref().unwrap_or_default());
            }
            values.push(&item.where_label);
            paint_table_row(cell, &geom, &cols, &values, theme, buf);
            if show {
                let x = cell.x + ratatui_core::text::Line::raw(&title).width() as u16 + 1;
                buf.set_string(
                    x,
                    cell.y,
                    badge,
                    if marked { style } else { theme.ref_badge() },
                );
            }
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
            let count = format!("({})", row.count);
            let room = usize::from(cell.width).saturating_sub(count.len() + 2);
            line(
                cell,
                0,
                buf,
                style,
                &wrap::truncate_tail(&format!("{prefix}{marker} {name}"), room, theme.tier()),
            );
            if room > 0 {
                buf.set_string(cell.right() - count.len() as u16, cell.y, count, style);
            }
        }
    }
}

#[cfg(test)]
#[path = "branch_tree_panel_tests.rs"]
mod branch_tree_panel_tests;
