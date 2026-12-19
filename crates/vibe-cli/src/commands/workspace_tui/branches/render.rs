#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
pub(super) use super::super::branch_tree::{ellipsize, line};
use super::*;
use crate::commands::tree::tui::{
    theme::Tier,
    ui::system::{
        cursor::{CursorState, paint_row_bg},
        panel::Panel,
        screen_frame::{ScreenFrame, paint_context_bar},
        style::SystemStyle,
        wrap,
    },
};
use ratatui_core::{buffer::Buffer, layout::Rect};

use slot_engine::{
    SlotKind,
    columns::{build_sliding_chain, plan_columns},
};
impl BranchesState {
    pub(crate) fn draw(&self, area: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang) {
        self.lang.set(lang);
        if area.is_empty() {
            return;
        }
        for p in area.intersection(buf.area).positions() {
            buf[p].reset();
            buf[p].set_style(SystemStyle(theme).base());
        }
        let layout = ScreenFrame::plan(area);
        // The full-height host can also pass a bare 24-row viewport.
        let mut content = layout.body;
        if area.height <= 24
            && let Some(air) = layout.air_row
        {
            content = air.union(content);
        }
        let mut bar = lang.tr("List", "Список").to_owned();
        let mut meta = vec![];
        if !self.filter.is_empty() {
            meta.push(format!(
                "{}: {}",
                lang.tr("Filter", "Фильтр"),
                repos::safe_text(&self.filter)
            ));
        }
        let count = self.dual.marks.ids().len();
        if count > 0 {
            meta.push(format!("{}: {count}", lang.tr("Marks", "Отметки")));
        }
        if !self.columns_mode && meta.is_empty() {
            let legend = if theme.tier() == Tier::T0 {
                lang.tr(
                    "o clean | * dirty/shelved | ~ remote | ! missing",
                    "o чисто | * правки/полка | ~ сервер | ! нет",
                )
            } else {
                lang.tr(
                    "○ clean · ✎ dirty/shelved · ☁ remote · ! missing",
                    "○ чисто · ✎ правки/полка · ☁ сервер · ! нет",
                )
            };
            if area.width >= 60 {
                meta.push(legend.into());
            }
        }
        self.hints(layout.hints, buf, theme, lang);
        let mut plan = plan_columns(
            content,
            if self.columns_mode {
                self.tree_columns
            } else {
                1
            },
            self.dual.focus,
        );
        if !self.columns_mode && content.width >= 100 && plan.dual_pane {
            let width = (u32::from(content.width) * 65 / 100) as u16;
            plan.left_columns[0].width = width;
            plan.right_rect = Some(Rect::new(
                content.x + width,
                content.y,
                content.width - width,
                content.height,
            ));
        }
        // Geometry follows physical slots; the provider identity follows swaps.
        if self.dual.left.kind != SlotKind::Branches
            && self.dual.right.kind == SlotKind::Branches
            && plan.dual_pane
            && let Some(left) = plan.right_rect
        {
            let right_width = left.x - content.x;
            plan.right_rect = Some(Rect::new(
                content.x + left.width,
                content.y,
                right_width,
                content.height,
            ));
            plan.left_columns = vec![Rect::new(content.x, content.y, left.width, content.height)];
        }
        if let (Some(first), Some(last)) = (plan.left_columns.first(), plan.left_columns.last()) {
            if self.columns_mode && area.width >= 64 {
                let width = if self.branch_slot() == 0 {
                    last.right() - first.x
                } else {
                    plan.right_rect.map_or(0, |r| r.width)
                };
                bar = self.columns_bar(width, lang, theme);
            }
            self.draw_slot(
                0,
                Rect::new(first.x, first.y, last.right() - first.x, first.height),
                buf,
                theme,
                lang,
            );
        }
        if let Some(right) = plan.right_rect {
            self.draw_slot(1, right, buf, theme, lang);
        }
        paint_context_bar(layout.context, &bar, &meta.join(" · "), None, theme, buf);
    }
    fn draw_slot(&self, index: usize, area: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang) {
        if index == 1 {
            if let Some(viewer) = &self.snapshot_viewer {
                viewer.draw_with_keys(area, buf, theme, lang, &self.keys, index == self.dual.focus);
                return;
            }
            if self.dual.quick_preview {
                self.draw_preview(area, buf, theme, lang);
                return;
            }
        }
        let kind = if index == 0 {
            self.dual.left.kind
        } else {
            self.dual.right.kind
        };
        match kind {
            SlotKind::Branches if self.columns_mode && self.inventory.is_some() => {
                self.draw_columns(area, buf, theme, lang)
            }
            SlotKind::Branches => self.draw_list(area, buf, theme, lang),
            SlotKind::Places => self.draw_places(area, buf, theme, lang, index == self.dual.focus),
            _ => {
                let inner = Panel::paint(
                    area,
                    if kind == SlotKind::Files {
                        lang.tr("Files", "Файлы")
                    } else {
                        lang.tr("Changes", "Изменения")
                    },
                    index == self.dual.focus,
                    theme,
                    buf,
                );
                line(
                    inner,
                    0,
                    buf,
                    theme.dim(),
                    lang.tr("Inspect selected branch", "Просмотр выбранной ветки"),
                );
            }
        }
    }
    fn draw_list(&self, area: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang) {
        let focused = self.dual.focus == self.branch_slot();
        let inner = Panel::paint(area, lang.tr("Branches", "Ветки"), focused, theme, buf);
        let list_height = inner.height.saturating_sub(1) as usize; // Exclude the column header.
        self.last_list_height.set(list_height.max(1));
        if self.inventory.is_none() && self.is_loading() {
            let message = wrap::display(
                lang.tr("Loading branches…", "Загрузка веток…"),
                theme.tier(),
            );
            let message = message.as_ref();
            let width = ratatui_core::text::Line::raw(message).width() as u16;
            let dx = inner.width.saturating_sub(width) / 2;
            let row = if inner.height <= 1 {
                0
            } else {
                inner.height / 2
            };
            let centered = Rect::new(inner.x + dx, inner.y, inner.width - dx, inner.height);
            line(centered, row, buf, theme.dim(), message);
            return;
        }
        let Some(_) = &self.inventory else {
            line(
                inner,
                0,
                buf,
                theme.dim(),
                self.last_error
                    .as_deref()
                    .unwrap_or(lang.tr("No branches loaded", "Ветки не загружены")),
            );
            return;
        };
        let (rows, prefixes) = self.list_rows(lang);
        let prefixes: Vec<_> = prefixes
            .into_iter()
            .map(|p| super::tree_label(p, theme))
            .collect();
        draw_rows(
            inner,
            buf,
            theme,
            lang,
            &rows,
            self.selected_ref.as_deref(),
            focused,
            &prefixes,
        );
    }
    pub(super) fn list_rows(&self, lang: UiLang) -> (Vec<BranchTreeRow>, Vec<String>) {
        let Some(inv) = &self.inventory else {
            return Default::default();
        };
        let (mut rows, prefixes): (Vec<_>, Vec<_>) = self
            .visible_rows()
            .into_iter()
            .map(|(i, depth, prefix)| {
                let n = &inv.nodes[i];
                let (glyph_ascii, glyph_unicode) = match n.status_glyph {
                    vibe_wt::BranchStatusGlyph::Clean => ("o", "○"),
                    vibe_wt::BranchStatusGlyph::Dirty => ("*", "✎"),
                    vibe_wt::BranchStatusGlyph::RemoteOnly => ("~", "☁"),
                    _ => ("!", "!"),
                };
                let delta = (!n.is_default && (n.ahead_of_target > 0 || n.behind_of_target > 0))
                    .then(|| format!("[+{}/-{}]", n.ahead_of_target, n.behind_of_target));
                let where_label = format!(
                    "{}{}",
                    localized_place(&n.where_label, lang),
                    n.shelf_summary
                        .as_ref()
                        .map(|s| format!(" · {}", localized_shelf(s, lang)))
                        .unwrap_or_default()
                );
                let item = BranchTreeItem {
                    id: n.full_ref.clone(),
                    group: if n.is_remote {
                        BranchTreeGroup::Remote
                    } else {
                        BranchTreeGroup::Local
                    },
                    label: n.name.clone(),
                    badge: None,
                    delta,
                    where_label,
                    glyph_ascii,
                    glyph_unicode,
                    needs_alignment: n.needs_alignment,
                };
                (BranchTreeRow::item(item, depth), prefix)
            })
            .unzip();
        if !self.columns_mode && !self.tags.is_empty() {
            let model = BranchTreeModel::from_items(
                self.tags
                    .iter()
                    .map(|tag| BranchTreeItem {
                        id: tag.full_ref.clone(),
                        group: BranchTreeGroup::Tags,
                        label: tag.name.clone(),
                        badge: tag.annotated.then(|| "[a]".into()),
                        delta: None,
                        where_label: tag.target_oid.chars().take(7).collect(),
                        glyph_ascii: "t",
                        glyph_unicode: "◇",
                        needs_alignment: false,
                    })
                    .collect(),
            );
            rows.extend(model.visible_rows(&self.collapsed, &self.filter, lang));
        }
        (rows, prefixes)
    }
    fn column_chain(&self) -> Vec<usize> {
        let Some(inv) = &self.inventory else {
            return vec![];
        };
        let mut chain = vec![];
        let mut cursor = inv
            .nodes
            .iter()
            .position(|n| Some(&n.full_ref) == self.selected_ref.as_ref());
        while let Some(i) = cursor {
            chain.push(i);
            cursor = inv.nodes[i].parent_index;
        }
        chain.reverse();
        chain
    }
    fn columns_bar(&self, width: u16, lang: UiLang, theme: &Theme) -> String {
        let Some(inv) = &self.inventory else {
            return lang.tr("Columns", "Колонки").into();
        };
        let chain = self.column_chain();
        let count = self.tree_columns.min((width / 22).max(1) as u8);
        let crumb = chain
            .iter()
            .map(|i| inv.nodes[*i].name.as_str())
            .collect::<Vec<_>>()
            .join(" ▸ ");
        let clamp = if count < self.tree_columns {
            format!(
                " · {} {}→{count}",
                lang.tr("Cols", "Кол."),
                self.tree_columns
            )
        } else {
            String::new()
        };
        repos::safe_text(&format!(
            "{} · {}{crumb}{clamp}",
            lang.tr("Columns", "Колонки"),
            if chain.len() > count as usize {
                if theme.tier() == Tier::T0 {
                    "< "
                } else {
                    "‹ "
                }
            } else {
                ""
            }
        ))
    }
    fn draw_columns(&self, area: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang) {
        let Some(inv) = &self.inventory else {
            return;
        };
        let chain = self.column_chain();
        let count = self.tree_columns.min((area.width / 22).max(1) as u8);
        let cols = build_sliding_chain(
            &chain,
            |depth| {
                if depth == 0 {
                    inv.roots.clone()
                } else {
                    inv.nodes[chain[depth - 1]].children.clone()
                }
            },
            count as usize,
        );
        for (column, col) in cols.iter().enumerate() {
            let width = area.width / u16::from(count);
            let focused = self.dual.focus == self.branch_slot()
                && col
                    .entries
                    .iter()
                    .any(|e| Some(&inv.nodes[e.id].full_ref) == self.selected_ref.as_ref());
            let inner = Panel::paint(
                Rect::new(area.x + column as u16 * width, area.y, width, area.height),
                lang.tr("Branches", "Ветки"),
                focused,
                theme,
                buf,
            );
            let selected = col.entries.iter().position(|e| e.in_chain).unwrap_or(0);
            self.last_list_height.set(usize::from(inner.height).max(1));
            let start = selected.saturating_sub(inner.height.saturating_sub(1) as usize);
            for (row, entry) in col
                .entries
                .iter()
                .skip(start)
                .take(inner.height as usize)
                .enumerate()
            {
                let state = if !entry.in_chain {
                    CursorState::None
                } else if focused {
                    CursorState::Active
                } else {
                    CursorState::Inactive
                };
                let a = paint_row_bg(
                    Rect::new(inner.x, inner.y + row as u16, inner.width, 1),
                    state,
                    theme,
                    buf,
                );
                let name = wrap::truncate_head(
                    &repos::safe_text(&inv.nodes[entry.id].name),
                    a.width.into(),
                    theme.tier(),
                );
                if !a.is_empty() {
                    buf.set_string(a.x, a.y, name, ratatui_core::style::Style::new());
                }
            }
        }
    }
    fn draw_places(
        &self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        lang: UiLang,
        focused: bool,
    ) {
        let inner = Panel::paint(area, lang.tr("Places", "Места"), focused, theme, buf);
        let home = self.selected_node().map(|n| &n.home);
        let banner = self.place_banner(home, lang, theme);
        let mut row = 0;
        if !banner.is_empty() {
            for text in slot_engine::actions::wrap_action_text(&banner, inner.width) {
                line(inner, row, buf, theme.dim(), &text);
                row += 1;
            }
        }
        for p in &self.places {
            let id = repos::safe_text(&p.id);
            let label = repos::safe_text(&p.label);
            let branch = p.branch.as_deref().map(repos::safe_text);
            let badge = match home {
                Some(BranchHome::Active { place_id }) if place_id == &p.id => {
                    if theme.tier() == Tier::T0 {
                        lang.tr(" * active", " * активная")
                    } else {
                        lang.tr(" ★ active", " ★ активная")
                    }
                }
                Some(BranchHome::Deferred { place_id }) if place_id == &p.id => {
                    if theme.tier() == Tier::T0 {
                        lang.tr(" o deferred", " o отложена")
                    } else {
                        lang.tr(" ◇ deferred", " ◇ отложена")
                    }
                }
                _ => "",
            };
            if row >= inner.height {
                break;
            }
            let name = match branch.as_deref() {
                Some(b) if b == label => format!("{id}  {b}"),
                Some(b) => format!("{id}  {label} : {b}"),
                None => format!("{id}  {label} : {}", lang.tr("detached", "без ветки")),
            };
            let cursor = match (badge.is_empty(), focused) {
                (true, _) => CursorState::None,
                (false, true) => CursorState::Active,
                _ => CursorState::Inactive,
            };
            let cell = paint_row_bg(
                Rect::new(inner.x, inner.y + row, inner.width, 1),
                cursor,
                theme,
                buf,
            );
            let badge_w = ratatui_core::text::Line::raw(badge).width();
            let name = wrap::truncate_tail(
                &name,
                usize::from(cell.width).saturating_sub(badge_w),
                theme.tier(),
            );
            let x = cell.x + ratatui_core::text::Line::raw(&name).width() as u16;
            if !cell.is_empty() {
                buf.set_string(cell.x, cell.y, name, ratatui_core::style::Style::new());
            }
            if x < cell.right() && !badge.is_empty() {
                buf.set_stringn(
                    x,
                    cell.y,
                    badge,
                    usize::from(cell.right() - x),
                    if focused {
                        theme.cursor_active()
                    } else {
                        theme.ref_badge()
                    },
                );
            }
            row += 1;
        }
    }
    fn draw_preview(&self, area: Rect, buf: &mut Buffer, theme: &Theme, l: UiLang) {
        let Some(n) = self.selected_node() else {
            return;
        };
        let focused = self.dual.focus == 1;
        let inner = Panel::paint(
            area,
            &format!(
                "{} · {}",
                l.tr("Quick preview", "Просмотр"),
                repos::safe_text(&n.name)
            ),
            focused,
            theme,
            buf,
        );
        for (row, (key, value)) in [
            (l.tr("Where", "Где"), localized_place(&n.where_label, l)),
            (
                l.tr("Merge target", "Цель слияния"),
                n.merge_target.as_deref().unwrap_or("-").to_owned(),
            ),
            (
                l.tr("Ahead/Behind", "Впереди/позади"),
                format!("{}/{}", n.ahead_of_target, n.behind_of_target),
            ),
            (
                l.tr("Shelf", "Полка"),
                localized_shelf(n.shelf_summary.as_deref().unwrap_or(l.tr("none", "нет")), l),
            ),
            (
                l.tr("Tip OID", "Коммит"),
                n.tip_oid
                    .as_deref()
                    .unwrap_or(l.tr("missing", "нет"))
                    .to_owned(),
            ),
            (
                l.tr("Needs alignment", "Нужно выровнять"),
                if n.needs_alignment {
                    l.tr("yes", "да")
                } else {
                    l.tr("no", "нет")
                }
                .to_owned(),
            ),
        ]
        .iter()
        .enumerate()
        {
            line(
                inner,
                row as u16,
                buf,
                theme.panel_body(focused),
                &wrap::display(&repos::safe_text(&format!("{key}: {value}")), theme.tier()),
            );
        }
    }
}

#[test]
fn reload_preserves_scrolled_list_and_selection() {
    let dir = tempfile::tempdir().unwrap();
    let git = |args: &[&str]| {
        let status = std::process::Command::new("git")
            .current_dir(dir.path())
            .args(["-c", "user.name=Test"])
            .args(["-c", "user.email=test@example.invalid"])
            .args(args)
            .status()
            .unwrap();
        assert!(status.success());
    };
    git(&["init", "-q", "-b", "main"]);
    git(&["commit", "--no-gpg-sign", "--allow-empty", "-qm", "init"]);
    for i in 0..10 {
        git(&["branch", &format!("branch-{i}")]);
    }
    let mut state = BranchesState::new(dir.path().into());
    assert!(state.refresh_from_repo(dir.path()));
    state.move_selection(100);
    let selected = state.selected_ref.clone().unwrap();
    let area = Rect::new(0, 0, 80, 7);
    let mut before = Buffer::empty(area);
    state.draw_list(area, &mut before, &Theme::default(), UiLang::En);
    assert!(state.list_rows(UiLang::En).0.len() > state.last_list_height.get());
    state.start_refresh(dir.path());
    assert!(state.is_loading() && state.inventory.is_some());
    let mut during = Buffer::empty(area);
    state.draw_list(area, &mut during, &Theme::default(), UiLang::En);
    assert_eq!(state.selected_ref.as_ref(), Some(&selected));
    assert_eq!(before, during);
}

#[cfg(test)]
#[path = "tests_w2_loading.rs"]
mod tests_w2_loading;
