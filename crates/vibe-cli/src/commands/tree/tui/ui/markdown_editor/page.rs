#![deny(unsafe_code)]
use super::super::{
    editor::{SearchBarView, render_search_bar},
    editor_chrome::{
        contribution::*,
        doc_store::{DocOverrides, DocStore},
        height_plan,
        scroll::{self, ScrollState},
        sheet::{self, SheetSpec},
    },
};
use super::{EditorWidthMode, KeyCode, KeyEvent, KeyModifiers, MarkdownEditor, PreviewMode};
use crate::commands::tree::tui::ui::editor_chrome::change_lane::ChangeProvider;
use crate::commands::{
    tree::tui::{
        settings::page_prefs::{PagePrefs, SpecialChars},
        theme::{Theme, Tier},
    },
    workspace_tui::tui_store::TuiStoreLayout,
};
use ratatui_core::{buffer::Buffer, layout::Rect, style::Color};
use std::path::{Path, PathBuf};

#[derive(Default)]
pub(super) struct Page {
    live_changes: Option<std::sync::Arc<dyn ChangeProvider>>,
    pub(super) chrome: super::super::editor_chrome::contribution::ReviewChrome,
    pub review: std::sync::Arc<super::review_overlay::MarkdownReviewOverlay>,
    enabled: bool,
    pub prefs: PagePrefs,
    configured: SpecialChars,
    doc: DocOverrides,
    path: Option<PathBuf>,
    layout: Option<TuiStoreLayout>,
    pub scroll: ScrollState,
    pub left: usize,
    // Source anchor and visual sub-row for each bounded pane.
    pub anchors: [Option<(usize, usize)>; 2],
    pub air: Option<(u16, u16)>,
    pub message: Option<&'static str>,
}
impl Clone for Page {
    fn clone(&self) -> Self {
        Self {
            live_changes: self.live_changes.clone(),
            review: self.review.clone(),
            chrome: self.chrome.clone(),
            enabled: self.enabled,
            prefs: self.prefs,
            configured: self.configured,
            doc: self.doc.clone(),
            path: self.path.clone(),
            layout: self.layout.clone(),
            scroll: ScrollState {
                suppress_scroll_until_key: self.scroll.suppress_scroll_until_key,
            },
            left: self.left,
            anchors: self.anchors,
            air: self.air,
            message: self.message,
        }
    }
}
impl Page {
    pub fn resume(&mut self) {
        self.scroll.key();
        self.message = None;
    }
    fn persist(&mut self) {
        if let (Some(layout), Some(path)) = (&self.layout, &self.path) {
            let mut store = DocStore::load(layout);
            if store
                .set(path, self.doc.clone())
                .and_then(|_| store.save(layout))
                .is_err()
            {
                self.message = Some("Could not save page settings");
            }
        }
    }
}
impl MarkdownEditor {
    pub(crate) fn review_chrome(
        &mut self,
    ) -> &mut super::super::editor_chrome::contribution::ReviewChrome {
        &mut self.page.chrome
    }
    pub(crate) fn requested_blame(&self) -> u16 {
        self.page.chrome.blame
    }
    pub(crate) fn set_review_chrome(
        &mut self,
        c: super::super::editor_chrome::contribution::ReviewChrome,
    ) {
        self.page.chrome = c;
    }
    pub(crate) fn set_live_changes(&mut self, changes: Option<std::sync::Arc<dyn ChangeProvider>>) {
        self.page.live_changes = changes;
    }
    pub(crate) fn is_page_mode(&self) -> bool {
        self.page.enabled
    }
    pub(crate) fn page_contribution(&self) -> &dyn EditorShellContribution {
        self
    }
    /// A borrowed store is a snapshot. Its owner calls flush_page before saving.
    pub(crate) fn set_page(
        &mut self,
        prefs: &PagePrefs,
        doc_path: Option<&Path>,
        store: Option<&DocStore>,
    ) {
        // DocStore::get updates LRU state, so read a private snapshot, not the caller's store.
        let snapshot = store
            .and_then(|s| toml::Value::try_from(s).ok())
            .and_then(|v| v.try_into::<DocStore>().ok());
        self.bind_page(prefs, doc_path, snapshot, None);
    }
    pub(crate) fn set_page_with_layout(
        &mut self,
        prefs: &PagePrefs,
        path: Option<&Path>,
        layout: &TuiStoreLayout,
    ) {
        self.bind_page(
            prefs,
            path,
            Some(DocStore::load(layout)),
            Some(layout.clone()),
        );
    }
    fn bind_page(
        &mut self,
        prefs: &PagePrefs,
        path: Option<&Path>,
        mut store: Option<DocStore>,
        layout: Option<TuiStoreLayout>,
    ) {
        let doc = path
            .and_then(|p| store.as_mut()?.get(p).ok()?.cloned())
            .unwrap_or_default();
        if let Some(width) = doc.column_width {
            self.column_width = width.clamp(40, 160);
        }
        match doc.width_mode.as_deref() {
            Some("fit-to-screen") => self.width_mode = EditorWidthMode::FitToScreen,
            Some("centered-column") => self.width_mode = EditorWidthMode::CenteredColumn,
            _ => {}
        }
        self.page = Page {
            review: self.page.review.clone(),
            chrome: self.page.chrome.clone(),
            enabled: true,
            live_changes: self.page.live_changes.take(),
            doc,
            path: path.map(Path::to_owned),
            layout,
            ..Default::default()
        };
        self.update_page_prefs(prefs);
    }
    pub(crate) fn shell_page(&mut self, lang: crate::commands::tg_i18n::UiLang, air: (u16, u16)) {
        self.lang = lang;
        self.page.air = Some(air);
    }
    pub(super) fn page_glyphs(
        &self,
        t: &Theme,
    ) -> super::super::editor_chrome::glyphs::ChromeGlyphs {
        use crate::commands::tree::tui::settings::page_prefs::AmbiguousWidth;
        let shell = self.page.prefs.shell;
        let mut g = super::super::editor_chrome::glyphs::ChromeGlyphs::for_config(
            t.tier(),
            shell.icons,
            shell.ambiguous_width == AmbiguousWidth::Wide,
        );
        // Grid borders and hard breaks also need the single-cell path.
        g.mono = g.ascii();
        g
    }
    pub(crate) fn page_prefs(&self) -> PagePrefs {
        self.page.prefs
    }
    pub(crate) fn split_sheet(
        &self,
        body: Rect,
        prose: SheetSpec,
    ) -> Option<[sheet::SheetPlan; 2]> {
        (self.mode == PreviewMode::Split).then(|| self.split_pages(body, prose))
    }
    fn split_pages(&self, body: Rect, prose: SheetSpec) -> [sheet::SheetPlan; 2] {
        let mut lanes = LaneSet::numbered(self.line_count());
        lanes.line_number_digits = lanes.line_number_digits.max(self.page.chrome.digits);
        let gutter = sheet::gutter_width(lanes);
        sheet::split(
            body,
            body.width >= 120,
            SheetSpec {
                code: true,
                gutter,
                ..prose
            },
            prose,
        )
    }
    pub(crate) fn shell_rope(&self) -> &ropey::Rope {
        self.doc.rope()
    }
    pub(crate) fn shell_selection(&self) -> Option<String> {
        self.selection()
            .map(|_| self.doc.rope().slice(self.edit_range()).to_string())
    }
    pub(crate) fn shell_char(&self) -> Option<char> {
        self.line_text(self.cursor_row).chars().nth(self.cursor_col)
    }
    pub(crate) fn apply_defaults(&mut self, p: &PagePrefs, width: u16) {
        self.column_width = self.page.doc.column_width.unwrap_or(width);
        self.update_page_prefs(p)
    }
    pub(crate) fn preview_sheet(&mut self, s: super::super::editor_chrome::sheet::SheetSpec) {
        self.page.prefs.sheet_left_offset = s.sheet_left_offset;
        self.page.prefs.sheet_right_offset = s.sheet_right_offset;
        self.column_width = s.text_width;
        self.width_mode = EditorWidthMode::CenteredColumn;
        self.page.prefs.padding_left = s.pad_left;
        self.page.prefs.padding_right = s.pad_right;
    }
    pub(crate) fn change_layout(
        &mut self,
        d: Option<super::super::editor_chrome::ruler::DocLayoutDelta>,
        p: &PagePrefs,
        width: u16,
    ) {
        if let Some(d) = d {
            let o = &mut self.page.doc;
            o.margins = Some(d.margins);
            o.sheet_left_offset = Some(d.sheet_left_offset);
            o.sheet_right_offset = Some(d.sheet_right_offset);
            o.column_width = Some(d.text_width);
            o.width_mode = Some("centered-column".into());
        } else {
            self.page.doc = Default::default();
        }
        self.width_mode = EditorWidthMode::CenteredColumn;
        self.page.persist();
        self.apply_defaults(p, width);
    }
    pub(crate) fn flush_page(&self, store: &mut DocStore) -> std::io::Result<()> {
        if let Some(path) = &self.page.path {
            store.set(path, self.page.doc.clone())?;
        }
        Ok(())
    }
    pub(crate) fn update_page_prefs(&mut self, prefs: &PagePrefs) {
        let mut p = *prefs;
        let d = &self.page.doc;
        self.page.configured = p.special;
        p.special = d
            .special_chars
            .as_deref()
            .and_then(SpecialChars::parse)
            .unwrap_or(p.special);
        p.soft_wrap = d.soft_wrap.unwrap_or(p.soft_wrap);
        if let Some([l, r, t, b]) = d.margins {
            p.padding_left = l;
            p.padding_right = r;
            p.padding_top = t;
            p.padding_bottom = b;
        }
        p.sheet_left_offset = d.sheet_left_offset.unwrap_or(p.sheet_left_offset);
        p.sheet_right_offset = d.sheet_right_offset.unwrap_or(p.sheet_right_offset);
        if p.soft_wrap {
            self.page.left = 0;
        }
        self.page.prefs = p;
    }
    pub(crate) fn save_width(&mut self) {
        if !self.is_page_mode() || self.page.message.is_some() {
            return;
        }
        self.page.doc.column_width = Some(self.column_width);
        self.page.doc.width_mode = Some(
            match self.width_mode {
                EditorWidthMode::CenteredColumn => "centered-column",
                EditorWidthMode::FitToScreen => "fit-to-screen",
            }
            .into(),
        );
        self.page.persist();
    }
    pub(super) fn page_step(&self) -> usize {
        let h = usize::from(self.viewport_height.max(1));
        if self.is_page_mode() {
            scroll::page_step(h)
        } else {
            h
        }
    }
    pub(super) fn page_key(&mut self, key: KeyEvent) -> bool {
        if !self.is_page_mode() {
            return false;
        }
        let p = &mut self.page;
        match (key.code, key.modifiers) {
            (KeyCode::Left | KeyCode::Right, KeyModifiers::NONE)
                if self.mode == PreviewMode::Reading =>
            {
                p.left = if key.code == KeyCode::Left {
                    p.left.saturating_sub(4)
                } else {
                    p.left.saturating_add(4)
                };
                return true;
            }
            (KeyCode::Char('z' | 'Z'), KeyModifiers::ALT)
            | (KeyCode::F(5), KeyModifiers::SHIFT) => {
                p.prefs.soft_wrap = !p.prefs.soft_wrap;
                p.doc.soft_wrap = Some(p.prefs.soft_wrap);
                p.left = 0;
            }
            (KeyCode::Char('8'), KeyModifiers::ALT) | (KeyCode::F(8), KeyModifiers::SHIFT) => {
                use SpecialChars::*;
                p.prefs.special = match p.prefs.special {
                    Off if p.configured == All => All,
                    Off => Important,
                    Important => All,
                    All => Off,
                };
                p.doc.special_chars = Some(p.prefs.special.label().into());
            }
            (KeyCode::F(12), KeyModifiers::NONE) => {
                self.zen_requested = true;
                return true;
            }
            _ => return false,
        }
        p.persist();
        true
    }
    pub(super) fn render_page(
        &mut self,
        area: Rect,
        buf: &mut Buffer,
        t: &Theme,
        map: Option<&vibe_actions::Keymap>,
    ) {
        let p = self.page.prefs;
        let [l, r, top, bottom] = p.padding();
        let plan = height_plan::plan(
            area.height,
            p.shell.ribbon,
            p.shell.ruler,
            top,
            bottom,
            self.search.open,
            !self.zen
                && self.telegram_mode()
                && self
                    .metrics
                    .issue_index_on_line(self.cursor_row + 1)
                    .is_some(),
        );
        let header = if self.zen || self.page.air.is_some() {
            0
        } else {
            (u16::from(plan.tabs) + plan.commands).min(2)
        };
        let footer = if self.zen || self.page.air.is_some() {
            0
        } else {
            u16::from(plan.keybar) + u16::from(plan.status) + u16::from(plan.problem_row)
        };
        let search = u16::from(plan.search);
        for pos in area.positions() {
            buf[pos].reset();
            buf[pos].set_style(t.canvas());
        }
        if header > 0 {
            self.toolbar(Rect::new(area.x, area.y, area.width, header), buf, t);
        }
        let body = Rect::new(
            area.x,
            area.y + header,
            area.width,
            area.height - header - footer - search,
        );
        let prose = SheetSpec {
            blame: self.page.chrome.blame,
            text_width: self.column_width,
            pad_left: l,
            pad_right: r,
            pad_top: self.page.air.map_or(plan.top, |a| a.0),
            pad_bottom: self.page.air.map_or(plan.bottom, |a| a.1),
            fit_to_window: self.width_mode == EditorWidthMode::FitToScreen,
            sheet_left_offset: p.sheet_left_offset,
            sheet_right_offset: p.sheet_right_offset,
            ..Default::default()
        };
        if self.mode == PreviewMode::Split {
            let [a, b] = self.split_pages(body, prose);
            self.page_pane(a, PreviewMode::Source, buf, t, None);
            self.page_pane(b, PreviewMode::Reading, buf, t, Some(body.right()));
        } else {
            let s = sheet::plan_with_panels(
                body,
                prose,
                self.page_contribution().left_lanes(),
                &Default::default(),
            );
            self.page.chrome.slot = s.blame;
            self.page_pane(s, self.mode, buf, t, Some(body.right()));
        }
        if search > 0 {
            let editable = self.mode != PreviewMode::Reading;
            render_search_bar(
                Rect::new(area.x, body.bottom(), area.width, 1),
                buf,
                t,
                self.lang,
                SearchBarView {
                    query: &self.search.query,
                    replace: editable
                        .then_some(self.search.replacement.as_deref())
                        .flatten(),
                    focus_replace: editable && self.search.editing,
                    current: (self.search.total > 0).then_some(self.search.index),
                    total: self.search.total,
                },
            );
        }
        if footer > 0 {
            self.status(
                Rect::new(area.x, area.bottom() - footer, area.width, footer),
                buf,
                t,
                map,
            );
        }
        if matches!(t.tier(), Tier::T0 | Tier::T1) {
            for pos in area.positions() {
                buf[pos].bg = Color::Reset;
            }
        }
        self.draw_overlay(area, buf, t, map);
    }
}
#[path = "page_contribution.rs"]
mod contribution_impl;
