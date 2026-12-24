#![deny(unsafe_code)]
use super::{Buffer, Rect, SourceEditor, Theme};
use crate::commands::tree::tui::ui::editor_chrome::change_lane::ChangeProvider;
use crate::commands::{
    tree::tui::{
        settings::page_prefs::PagePrefs,
        ui::editor_chrome::{
            contribution::*, doc_store::DocStore, height_plan, ribbon_tabs as sheet_tabs, sheet,
        },
    },
    workspace_tui::tui_store::TuiStoreLayout,
};
use std::path::Path;

impl EditorShellContribution for SourceEditor {
    fn outline(&self) -> Vec<OutlineNode> {
        let revision = self.revision();
        let mut cache = self.outline_cache.borrow_mut();
        if let Some((v, nodes)) = &*cache
            && *v == revision
        {
            return nodes.clone();
        }
        let rope = self.document().rope();
        let mut nodes = Vec::new();
        for (row, line) in rope.lines().enumerate() {
            let text = std::borrow::Cow::from(line);
            let text = text.trim();
            let decl = text.strip_prefix("pub ").unwrap_or(text);
            if ![
                "fn ",
                "struct ",
                "enum ",
                "impl ",
                "trait ",
                "mod ",
                "class ",
                "def ",
                "function ",
            ]
            .iter()
            .any(|prefix| decl.starts_with(prefix))
            {
                continue;
            }
            let label = decl
                .split(['(', '{'])
                .next()
                .unwrap_or(decl)
                .trim()
                .to_owned();
            nodes.push(OutlineNode {
                kind: OutlineKind::Symbol,
                key: label.clone(),
                label,
                lines: row..row + 1,
                bytes: rope.line_to_byte(row)..rope.line_to_byte(row + 1),
                children: vec![],
            });
        }
        *cache = Some((revision, nodes.clone()));
        nodes
    }
    fn changes(&self) -> Option<&dyn ChangeProvider> {
        if self.zen {
            None
        } else {
            self.live_changes.as_deref()
        }
    }
    fn left_lanes(&self) -> LaneSet {
        let mut lanes = if self.show_line_numbers && !self.zen {
            LaneSet::numbered(self.document().len_lines())
        } else {
            LaneSet::default()
        };
        if lanes.line_number_digits > 0 {
            lanes.line_number_digits = lanes.line_number_digits.max(self.review_chrome.digits);
        }
        lanes.change = !self.zen && self.live_changes.is_some();
        lanes.checkbox = lanes.change
            && self
                .live_changes
                .as_ref()
                .is_some_and(|p| p.review_state().changelists);
        lanes
    }
    fn right_slot(&self, theme: &Theme) -> u16 {
        if self.zen {
            0
        } else {
            self.margin().width(theme)
        }
    }
    fn prose(&self) -> bool {
        false
    }
    fn wrap_policy(&self) -> WrapPolicy {
        WrapPolicy::Code {
            continuation_indent: 4,
        }
    }
    fn tabs(&self) -> Vec<RibbonTabSpec> {
        let mut tabs = sheet_tabs::source_ribbon_tabs(self.lang);
        if !self.remote_link {
            for group in tabs.iter_mut().flat_map(|t| &mut t.groups) {
                group
                    .commands
                    .retain(|c| !c.action.ends_with("/gutter.copy.remote_url"));
            }
        }
        tabs
    }
    fn review_groups(&self) -> Vec<RibbonGroupSpec> {
        self.changes()
            .map(|p| sheet_tabs::review_groups(self.lang, p.review_state()))
            .unwrap_or_default()
    }
    fn view_groups(&self) -> Vec<RibbonGroupSpec> {
        let mut groups = sheet_tabs::source_view_groups(self.lang);
        for c in groups.iter_mut().flat_map(|g| &mut g.commands) {
            c.pressed = if c.action.ends_with("toggle.minimap") {
                self.minimap_visible()
            } else {
                self.show_line_numbers()
            };
        }
        groups
    }
    fn status_segments(&self) -> Vec<StatusSegment> {
        let tabs = self
            .document()
            .line_text(self.position().line)
            .starts_with('\t');
        [
            self.language_label(),
            if tabs {
                self.lang.tr("Tabs: 4", "Табуляция: 4")
            } else {
                self.lang.tr("spaces: 4", "пробелы: 4")
            }
            .into(),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, label)| StatusSegment {
            label,
            compact: None,
            id: if i == 0 {
                status_id::LANGUAGE
            } else {
                "indent"
            },
            drop_rank: if i == 0 {
                drop_rank::NEVER
            } else {
                drop_rank::ENCODING
            },
            action: (i == 0).then_some("syntax.language"),
        })
        .chain(self.review_chrome.caret.clone())
        .chain(self.review_chrome.segment.clone())
        .collect()
    }
    fn ruler_markers(&self, caret: CaretContext) -> Vec<RulerMarker> {
        let n = self
            .document()
            .line_text(caret.line)
            .chars()
            .take_while(|c| matches!(c, ' ' | '\t'))
            .fold(0u16, |n, c| {
                n.saturating_add(if c == '\t' { 4 - n % 4 } else { 1 })
            });
        (4..=n)
            .step_by(4)
            .map(|column| RulerMarker {
                column,
                kind: RulerMarkerKind::Indent,
                action: None,
            })
            .collect()
    }
}
impl SourceEditor {
    pub(in super::super) fn dock_right(&mut self, open: bool) {
        self.right_docked = open;
    }
    pub(in super::super) fn set_page(
        &mut self,
        prefs: &PagePrefs,
        doc_path: Option<&Path>,
        store: Option<&DocStore>,
    ) {
        self.prefs.page = *prefs;
        self.widget.set_page(prefs, doc_path, store);
        self.sync_syntax_decorations();
    }
    pub(in super::super) fn set_page_in(
        &mut self,
        prefs: &PagePrefs,
        path: &Path,
        layout: &TuiStoreLayout,
    ) {
        self.prefs.page = *prefs;
        self.widget.set_page_in(prefs, path, layout);
        self.sync_syntax_decorations();
    }
    pub(in super::super) fn update_page_prefs(&mut self, prefs: &PagePrefs) {
        self.prefs.page = *prefs;
        self.widget.update_page_prefs(prefs);
    }
    pub(in super::super) fn set_code_width(&mut self, width: u16) -> bool {
        self.widget.set_code_width(width)
    }
    #[cfg(test)]
    pub(in super::super) fn widget(
        &self,
    ) -> &crate::commands::tree::tui::ui::editor::TextEditorWidget {
        &self.widget
    }
    pub(super) fn page_body(
        &mut self,
        body: Rect,
        h: u16,
        slot: u16,
        buf: &mut Buffer,
        theme: &Theme,
    ) -> (Rect, Rect, Option<sheet::SheetPlan>) {
        if !self.widget.page().enabled {
            return (
                body,
                Rect::new(body.right() - slot, body.y, slot, body.height),
                None,
            );
        }
        let p = self.widget.page().prefs;
        let [_, _, top, bottom] = p.padding();
        let air = height_plan::plan(
            h,
            p.shell.ribbon,
            p.shell.ruler,
            top,
            bottom,
            self.overlay.is_some(),
            false,
        );
        let plan = sheet::plan_with_panels(
            body,
            sheet::SheetSpec {
                blame: self.review_chrome.blame,
                code: self.show_line_numbers && !self.zen,
                pad_left: if body.width <= 68 { 2 } else { 4 },
                right_slot: slot,
                text_width: p.code_width,
                sheet_left_offset: p.sheet_left_offset,
                sheet_right_offset: p.sheet_right_offset,
                pad_right: 2,
                fit_to_window: self.widget.page().fit,
                pad_top: self.widget.page().air.map_or(air.top, |a| a.0),
                pad_bottom: self.widget.page().air.map_or(air.bottom, |a| a.1),
                ..Default::default()
            },
            self.left_lanes(),
            &Default::default(),
        );
        // The layout reserves the slot for hit testing, but paper ends before it.
        let paper = plan.paper();
        for y in body.y..body.bottom() {
            for x in body.x..body.right() {
                let cell = &mut buf[(x, y)];
                cell.reset();
                cell.set_style(if paper.contains((x, y).into()) {
                    theme.page()
                } else {
                    theme.canvas()
                });
            }
        }
        self.widget.set_sheet(Some(plan.pad_right), self.zen);
        // The text core draws unpadded numbers. Keep the extra shell cells
        // on the outside of its pane so the text and hit test origins agree.
        let inset = plan.pad_left
            + plan
                .gutter
                .width
                .saturating_sub(self.widget.gutter_width(theme));
        (
            Rect::new(
                plan.page.x + inset,
                plan.text.y,
                plan.page.width - inset,
                plan.text.height,
            ),
            plan.right_slot,
            Some(plan),
        )
    }
    pub(super) fn reveal_cursor(&mut self) {
        if self.widget.page().enabled {
            self.widget.resume_follow();
            return;
        }
        let pos = self.position();
        let height = usize::from(self.last_minimap_rect.height.max(1));
        self.widget.set_scroll_top(
            pos.scroll_top
                .clamp((pos.line + 1).saturating_sub(height), pos.line),
        );
    }
}

use super::{MinimapCapabilities, RightMarginProvider, SourceOverlay, chrome};
impl SourceEditor {
    pub(in super::super) fn render_live(
        &mut self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        label: &dyn Fn(&str, &str) -> String,
    ) {
        self.key_hits.clear();
        let area = area.intersection(buf.area);
        if area.is_empty() {
            return;
        }
        let mut body = if self.zen || self.widget.page().air.is_some() {
            self.draw_prompt(area, buf, theme)
        } else {
            self.draw_chrome(area, buf, theme, label)
        };
        let pane_end = body.right();
        let mut change_plan = None;
        if !self.zen {
            self.capabilities = MinimapCapabilities {
                area_width: area.width,
                supports_braille: !self.right_docked,
                tier: theme.tier(),
            };
            let margin = self.margin();
            let width = margin.width(theme).min(body.width);
            let first_frame = self.last_minimap_rect.height == 0;
            let (pane, minimap, plan) = self.page_body(body, area.height, width, buf, theme);
            change_plan = plan;
            body = pane;
            self.last_minimap_rect = minimap;
            self.widget.set_right_margin(Box::new(margin));
            let resized = self.last_body_rect.height != body.height;
            self.last_body_rect = body;
            if resized && !self.search_hit_lines.is_empty() {
                self.sync_search_markers();
            }
            if first_frame && !self.viewport_restored {
                self.reveal_cursor();
            }
            self.viewport_restored = false;
        } else {
            body = self.page_body(body, area.height, 0, buf, theme).0;
            self.last_minimap_rect = Rect::default();
            self.last_body_rect = body;
        }
        self.widget.draw(body, theme, buf);
        if self.review_chrome.blame > 0 {
            self.review_chrome.slot = change_plan.and_then(|p| p.blame);
            self.review_chrome
                .rows
                .extend(self.widget.first_wrap_rows());
        }
        if let Some(plan) = change_plan
            && let Some(provider) = self.changes()
        {
            // The core right-aligns numbers against the text. Move the digits
            // into the sheet numeral field, preserving their style and the text origin.
            if plan.lanes.change && plan.lanes.line_number_digits > 0 && !plan.merged {
                let gutter = plan.gutter;
                for (y, _) in self.widget.first_wrap_rows() {
                    shift_review_numbers(buf, gutter, y);
                }
            }
            crate::commands::tree::tui::ui::editor_chrome::change_lane::paint_column(
                buf,
                plan,
                self.widget.first_wrap_rows(),
                provider,
                theme,
            );
        }
        self.widget
            .place_overview(&mut self.last_minimap_rect, pane_end, buf, theme);
        self.sync_syntax_viewport();
        if !self.zen && !self.widget.page().enabled {
            chrome::fill_gaps(area, buf, theme);
        }
        if let Some(SourceOverlay::Menu { selected }) = self.overlay {
            self.draw_menu(area, buf, theme, selected, label);
        } else if let Some(SourceOverlay::LanguagePicker { selected }) = self.overlay {
            self.draw_language_picker(area, buf, theme, selected);
        }
    }
}

fn shift_review_numbers(buf: &mut Buffer, gutter: Rect, y: u16) {
    if gutter.width < 4
        || !(gutter.y..gutter.bottom()).contains(&y)
        || gutter.intersection(buf.area) != gutter
    {
        return;
    }
    let end = gutter.right() - 1;
    let mut start = end;
    while start > gutter.x
        && buf[(start - 1, y)]
            .symbol()
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_digit)
    {
        start -= 1;
    }
    if start < gutter.x + 2 {
        return;
    }
    for x in start..end {
        buf[(x - 2, y)] = buf[(x, y)].clone();
        buf[(x, y)].set_symbol(" ");
    }
}

#[test]
fn review_numbers_keep_all_digits_and_both_gaps() {
    let area = Rect::new(0, 0, 12, 1);
    let mut buf = Buffer::empty(area);
    buf.set_string(0, 0, "  1234 let", ratatui_core::style::Style::default());
    shift_review_numbers(&mut buf, Rect::new(0, 0, 7, 1), 0);
    buf[(5, 0)].set_symbol("D");
    assert_eq!(
        (0..10).map(|x| buf[(x, 0)].symbol()).collect::<String>(),
        "1234 D let"
    );
}
