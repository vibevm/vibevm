specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
pub(super) use super::super::branch_tree::{ellipsize, frame, line};
use super::*;
use crate::commands::tree::tui::{
    theme::Tier,
    ui::{DangerModal, Window},
};
use ratatui_core::{buffer::Buffer, layout::Rect, widgets::Widget};
use ratatui_widgets::clear::Clear;
use slot_engine::{
    SlotKind,
    actions::{ActionContext, draw_action_menu},
    columns::{build_sliding_chain, plan_columns},
};
impl BranchesState {
    pub(crate) fn draw(&self, area: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang) {
        Clear.render(area, buf);
        if area.is_empty() {
            return;
        }
        let mut bar = if area.width < 64 {
            "Tab: switch slot".into()
        } else {
            format!(
                "[{}] {}{} F3: files · F6: place · F2: actions",
                if self.columns_mode { "Columns" } else { "List" },
                if self.filter.is_empty() {
                    String::new()
                } else {
                    format!("Filter: {} ", repos::safe_text(&self.filter))
                },
                if self.dual.marks.ids().is_empty() {
                    String::new()
                } else {
                    format!("{} marks ", self.dual.marks.ids().len())
                }
            )
        };
        let footer = u16::from(area.height >= 5);
        if footer != 0 {
            let legend = if theme.tier() == Tier::T0 {
                "o clean · * dirty/shelved · ~ remote · ! missing"
            } else {
                lang.tr(
                    "○ clean · ✎ dirty/shelved · ☁ remote · ! missing",
                    "○ чисто · ✎ правки/полка · ☁ сервер · ! нет",
                )
            };
            line(area, area.height - 1, buf, theme.dim(), legend);
        }
        let content = Rect::new(
            area.x,
            area.y + 1,
            area.width,
            area.height.saturating_sub(1 + footer),
        );
        let mut plan = plan_columns(
            content,
            if self.columns_mode {
                self.tree_columns
            } else {
                1
            },
            self.dual.focus,
        );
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
                bar = self.columns_bar(width);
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
        line(area, 0, buf, theme.status_bar(), &bar);
    }
    fn draw_slot(&self, index: usize, area: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang) {
        if index == 1 {
            if let Some(viewer) = &self.snapshot_viewer {
                viewer.draw(area, buf, theme, lang);
                return;
            }
            if self.dual.quick_preview {
                self.draw_preview(area, buf, theme);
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
                self.draw_columns(area, buf, theme)
            }
            SlotKind::Branches => self.draw_list(area, buf, theme, lang),
            SlotKind::Places => self.draw_places(area, buf, theme),
            _ => {
                let inner = frame(
                    area,
                    buf,
                    theme,
                    if kind == SlotKind::Files {
                        " Files "
                    } else {
                        " Changes "
                    },
                );
                line(inner, 0, buf, theme.dim(), "F3: inspect selected branch");
            }
        }
    }
    fn draw_list(&self, area: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang) {
        let inner = frame(area, buf, theme, " Branches ");
        let list_height = inner.height.saturating_sub(1) as usize; // Exclude the column header.
        self.last_list_height.set(list_height.max(1));
        if self.inventory.is_none() && self.is_loading() {
            let message = lang.tr("Loading branches…", "Загрузка веток…");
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
                self.last_error.as_deref().unwrap_or("No branches loaded"),
            );
            return;
        };
        let (rows, prefixes) = self.list_rows();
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
            true,
            &prefixes,
        );
    }
    pub(super) fn list_rows(&self) -> (Vec<BranchTreeRow>, Vec<String>) {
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
                    n.where_label,
                    n.shelf_summary
                        .as_ref()
                        .map(|s| format!(" · {s}"))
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
                        glyph_unicode: "🏷",
                        needs_alignment: false,
                    })
                    .collect(),
            );
            rows.extend(model.visible_rows(&self.collapsed, &self.filter, UiLang::En));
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
    fn columns_bar(&self, width: u16) -> String {
        let Some(inv) = &self.inventory else {
            return "Columns".into();
        };
        let chain = self.column_chain();
        let count = self.tree_columns.min((width / 22).max(1) as u8);
        let crumb = chain
            .iter()
            .map(|i| inv.nodes[*i].name.as_str())
            .collect::<Vec<_>>()
            .join(" ▸ ");
        let clamp = if count < self.tree_columns {
            format!(" · Cols {}→{count}", self.tree_columns)
        } else {
            String::new()
        };
        repos::safe_text(&format!(
            "Columns · {}{crumb}{clamp}",
            if chain.len() > count as usize {
                "‹ "
            } else {
                ""
            }
        ))
    }
    fn draw_columns(&self, area: Rect, buf: &mut Buffer, theme: &Theme) {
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
            let inner = frame(
                Rect::new(area.x + column as u16 * width, area.y, width, area.height),
                buf,
                theme,
                "",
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
                line(
                    inner,
                    row as u16,
                    buf,
                    if entry.in_chain {
                        theme.selection()
                    } else {
                        theme.text()
                    },
                    &format!(
                        "{} {}",
                        if entry.in_chain { "▌" } else { " " },
                        repos::safe_text(&inv.nodes[entry.id].name)
                    ),
                );
            }
        }
    }
    fn draw_places(&self, area: Rect, buf: &mut Buffer, theme: &Theme) {
        let inner = frame(area, buf, theme, " Places ");
        let home = self.selected_node().map(|n| &n.home);
        let banner = match home {
            Some(BranchHome::Shelved) => {
                "shelved — no active place (F3: read-only snapshot · F6: open in place)"
            }
            Some(BranchHome::RemoteOnly { .. }) => {
                "remote only — no local place (F3: read-only snapshot)"
            }
            _ => "",
        };
        let mut row = 0;
        if !banner.is_empty() {
            for text in slot_engine::actions::wrap_action_text(banner, inner.width) {
                line(inner, row, buf, theme.dim(), &text);
                row += 1;
            }
        }
        for p in &self.places {
            let id = repos::safe_text(&p.id);
            let label = repos::safe_text(&p.label);
            let branch = p.branch.as_deref().map(repos::safe_text);
            let badge = match home {
                Some(BranchHome::Active { place_id }) if place_id == &p.id => " ★ active",
                Some(BranchHome::Deferred { place_id }) if place_id == &p.id => " ◇ deferred",
                _ => "",
            };
            line(
                inner,
                row,
                buf,
                if badge.is_empty() {
                    theme.text()
                } else {
                    theme.selection()
                },
                &match branch.as_deref() {
                    Some(b) if b == label => format!("{id}  {b}{badge}"),
                    Some(b) => format!("{id}  {label} : {b}{badge}"),
                    None => format!("{id}  {label} : detached{badge}"),
                },
            );
            row += 1;
        }
    }
    fn draw_preview(&self, area: Rect, buf: &mut Buffer, theme: &Theme) {
        let Some(n) = self.selected_node() else {
            return;
        };
        let inner = frame(
            area,
            buf,
            theme,
            &format!(" Quick preview · {} ", repos::safe_text(&n.name)),
        );
        for (row, text) in [
            format!("WHERE: {}", n.where_label),
            format!("Merge target: {}", n.merge_target.as_deref().unwrap_or("—")),
            format!("Ahead/Behind: {}/{}", n.ahead_of_target, n.behind_of_target),
            format!("Shelf: {}", n.shelf_summary.as_deref().unwrap_or("none")),
            format!("Tip OID: {}", n.tip_oid.as_deref().unwrap_or("missing")),
            format!("Needs alignment: {}", n.needs_alignment),
            "Space / Esc: close".into(),
        ]
        .iter()
        .enumerate()
        {
            line(
                inner,
                row as u16,
                buf,
                theme.text(),
                &repos::safe_text(text),
            );
        }
    }
    pub(crate) fn draw_overlay(
        &self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        lang: UiLang,
        chrome_height: u16,
        selector_mode: bool,
    ) {
        let Some(overlay) = &self.overlay else {
            return;
        };
        let y = area.y.max(chrome_height).min(area.bottom());
        let area = Rect::new(area.x, y, area.width, area.bottom() - y);
        match overlay {
            BranchOverlay::Merge(m) => merge_modal::draw_branch_merge_modal(m, area, buf, theme),
            BranchOverlay::Subtree { modal, .. } => modal.draw(area, buf, theme),
            BranchOverlay::Menu(row) => draw_action_menu(
                area,
                buf,
                theme,
                lang,
                "Actions · Branches",
                ActionContext { selector_mode },
                *row,
            ),
            BranchOverlay::DeleteConfirm {
                branch,
                summary,
                state,
            } => DangerModal::new(
                format!("Delete branch {}?", repos::safe_text(branch)),
                summary.iter().map(|s| repos::safe_text(s)).collect(),
                "A backup ref is kept. Ctrl+Z restores the branch.",
                lang,
            )
            .with_buttons("[ Cancel ]", "[ Delete branch ]")
            .render(area, buf, theme, state),
            BranchOverlay::UndoConfirm { summary, state, .. } => DangerModal::new(
                "Undo operation?",
                vec![repos::safe_text(summary)],
                "Review before confirming",
                lang,
            )
            .with_buttons("[ Cancel ]", "[ Undo ]")
            .render(area, buf, theme, state),
            _ => {
                let (title, rows, error) = match overlay {
                    BranchOverlay::Create {
                        from_branch,
                        name,
                        error,
                    } => (
                        "Create branch",
                        vec![format!("From: {from_branch}"), format!("Name: {name}")],
                        error.as_deref(),
                    ),
                    BranchOverlay::Rename {
                        old_name,
                        new_name,
                        error,
                    } => (
                        "Rename branch",
                        vec![format!("From: {old_name}"), format!("Name: {new_name}")],
                        error.as_deref(),
                    ),
                    BranchOverlay::SwitchInPlace {
                        branch,
                        places,
                        selected,
                        error,
                    } => (
                        "Open branch in place",
                        std::iter::once(branch.clone())
                            .chain(places.iter().enumerate().map(|(i, p)| {
                                format!(
                                    "{} {} ({})",
                                    if i == *selected { ">" } else { " " },
                                    p.id,
                                    p.label
                                )
                            }))
                            .collect(),
                        error.as_deref(),
                    ),
                    BranchOverlay::Filter => ("Filter branches", vec![self.filter.clone()], None),
                    BranchOverlay::History(selected) => {
                        let slot = if self.dual.focus == 0 {
                            &self.dual.left
                        } else {
                            &self.dual.right
                        };
                        (
                            "History",
                            slot.history
                                .entries()
                                .iter()
                                .enumerate()
                                .map(|(i, anchor)| {
                                    format!("{} {anchor:?}", if i == *selected { ">" } else { " " })
                                })
                                .collect(),
                            None,
                        )
                    }
                    _ => unreachable!(),
                };
                let inner = Window::centered(
                    area,
                    buf,
                    title,
                    area.width.min(76),
                    area.height.min((rows.len() + 6) as u16),
                    theme,
                );
                for (i, text) in rows
                    .iter()
                    .chain(
                        error
                            .iter()
                            .map(|s| *s)
                            .map(String::from)
                            .collect::<Vec<_>>()
                            .iter(),
                    )
                    .enumerate()
                {
                    line(inner, i as u16, buf, theme.text(), &repos::safe_text(text));
                }
                line(
                    inner,
                    inner.height.saturating_sub(1),
                    buf,
                    theme.dim(),
                    "Enter: accept · Esc: cancel",
                );
            }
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
    assert!(state.list_rows().0.len() > state.last_list_height.get());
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
