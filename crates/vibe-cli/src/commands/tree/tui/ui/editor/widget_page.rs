#![deny(unsafe_code)]
use super::{LineLayoutCache, TextEditorWidget, WrapMode, wrap::VisualCell};
use crate::commands::{
    tree::tui::{
        settings::page_prefs::{AmbiguousWidth, PagePrefs, SpecialChars},
        theme::Theme,
        ui::editor_chrome::{
            doc_store::{DocOverrides, DocStore},
            glyphs::ChromeGlyphs,
            marks::{Mark, MarkGlyph},
            scroll,
        },
    },
    workspace_tui::tui_store::TuiStoreLayout,
};
use ratatui_core::{buffer::Buffer, layout::Rect, style::Style};
use std::path::{Path, PathBuf};

#[derive(Default)]
pub(crate) struct WidgetPage {
    pub enabled: bool,
    pub prefs: PagePrefs,
    pub special: SpecialChars,
    pub air: Option<(u16, u16)>,
    pub fit: bool,
    pub sheet: Option<u16>,
    zen: bool,
    pub(super) scroll: scroll::ScrollState,
    pub(super) width: u16,
    pub(super) goal: Option<u16>,
    pub(super) version: u64,
    pub(super) geometry: LineLayoutCache,
    path: Option<PathBuf>,
    layout: Option<TuiStoreLayout>,
    overrides: DocOverrides,
}
impl Default for LineLayoutCache {
    fn default() -> Self {
        Self::new(128)
    }
}
impl TextEditorWidget {
    pub(crate) fn set_page(
        &mut self,
        prefs: &PagePrefs,
        doc_path: Option<&Path>,
        store: Option<&DocStore>,
    ) {
        // DocStore::get updates LRU state. Take a private snapshot for a borrowed store.
        let snapshot =
            store.and_then(|s| toml::Value::try_from(s).ok()?.try_into::<DocStore>().ok());
        let layout = doc_path.and_then(|_| TuiStoreLayout::discover());
        self.bind_page(prefs, doc_path, snapshot, layout);
    }
    pub(crate) fn set_page_in(&mut self, prefs: &PagePrefs, path: &Path, layout: &TuiStoreLayout) {
        self.bind_page(prefs, Some(path), None, Some(layout.clone()));
    }
    fn bind_page(
        &mut self,
        prefs: &PagePrefs,
        path: Option<&Path>,
        store: Option<DocStore>,
        layout: Option<TuiStoreLayout>,
    ) {
        let overrides = path
            .and_then(|p| {
                store
                    .or_else(|| layout.as_ref().map(DocStore::load))?
                    .get(p)
                    .ok()?
                    .cloned()
            })
            .unwrap_or_default();
        self.page = WidgetPage {
            enabled: true,
            path: path.map(Path::to_owned),
            layout,
            overrides,
            ..Default::default()
        };
        self.update_page_prefs(prefs);
    }
    pub(crate) fn update_page_prefs(&mut self, prefs: &PagePrefs) {
        if !self.page.enabled {
            return;
        }
        let mut p = *prefs;
        let o = &self.page.overrides;
        p.code_width = o.column_width.unwrap_or(p.code_width);
        p.sheet_left_offset = o.sheet_left_offset.unwrap_or(p.sheet_left_offset);
        p.sheet_right_offset = o.sheet_right_offset.unwrap_or(p.sheet_right_offset);
        if let Some(m) = o.margins {
            [
                p.padding_left,
                p.padding_right,
                p.padding_top,
                p.padding_bottom,
            ] = m;
        }
        self.page.fit = o.width_mode.as_deref() == Some("fit-to-screen");
        self.page.special = o
            .special_chars
            .as_deref()
            .and_then(SpecialChars::parse)
            .unwrap_or(p.special);
        let wrap = o.soft_wrap.unwrap_or(p.soft_wrap);
        self.page.prefs = p;
        self.set_wrap_mode(if wrap { WrapMode::Word } else { WrapMode::None });
    }
    pub(crate) fn shell_air(&mut self, air: (u16, u16)) {
        self.page.air = Some(air)
    }
    pub(crate) fn preview_sheet(&mut self, s: super::super::editor_chrome::sheet::SheetSpec) {
        self.page.prefs.sheet_left_offset = s.sheet_left_offset;
        self.page.prefs.sheet_right_offset = s.sheet_right_offset;
        self.page.prefs.code_width = s.text_width;
        self.page.fit = s.fit_to_window;
    }
    pub(crate) fn change_layout(
        &mut self,
        d: Option<super::super::editor_chrome::ruler::DocLayoutDelta>,
        p: &PagePrefs,
        fit: bool,
    ) {
        if let Some(d) = d {
            let o = &mut self.page.overrides;
            o.margins = Some(d.margins);
            o.sheet_left_offset = Some(d.sheet_left_offset);
            o.sheet_right_offset = Some(d.sheet_right_offset);
            o.column_width = Some(d.text_width);
            o.width_mode = Some(
                if fit {
                    "fit-to-screen"
                } else {
                    "centered-column"
                }
                .into(),
            );
        } else {
            self.page.overrides = Default::default();
        }
        if let (Some(path), Some(layout)) = (&self.page.path, &self.page.layout) {
            let mut store = DocStore::load(layout);
            let _ = store
                .set(path, self.page.overrides.clone())
                .and_then(|_| store.save(layout));
        }
        self.update_page_prefs(p);
    }
    fn persist(&mut self) {
        if let (Some(path), Some(layout)) = (&self.page.path, &self.page.layout) {
            let mut store = DocStore::load(layout);
            let mut o = store.get(path).ok().flatten().cloned().unwrap_or_default();
            o.soft_wrap = self.page.overrides.soft_wrap;
            o.special_chars = self.page.overrides.special_chars.clone();
            o.column_width = self.page.overrides.column_width;
            let _ = store.set(path, o).and_then(|_| store.save(layout));
        }
    }
    pub(crate) fn set_code_width(&mut self, width: u16) -> bool {
        if !self.page.enabled || self.page.prefs.size_lock {
            return false;
        }
        self.page.prefs.code_width = width;
        self.page.overrides.column_width = Some(width);
        self.persist();
        true
    }
    pub(crate) fn page(&self) -> &WidgetPage {
        &self.page
    }
    pub(crate) fn wrap_mode(&self) -> WrapMode {
        self.wrap_mode
    }
    pub(crate) fn scroll_left(&self) -> u16 {
        self.scroll_left
    }
    /// The widget reserves its overview next to the paper. Keep that layout
    /// for wrapping, but move the finished thumb and markers to the pane edge.
    pub(crate) fn place_overview(
        &self,
        slot: &mut Rect,
        edge: u16,
        buf: &mut Buffer,
        theme: &Theme,
    ) {
        if !self.page.enabled || slot.width != 1 || slot.right() > edge {
            return;
        }
        let shell = self.page.prefs.shell;
        let g = ChromeGlyphs::for_config(
            theme.tier(),
            shell.icons,
            shell.ambiguous_width == AmbiguousWidth::Wide,
        );
        for y in slot.y..slot.bottom() {
            let mut cell = buf[(slot.x, y)].clone();
            buf[(slot.x, y)].reset();
            buf[(slot.x, y)].set_style(theme.canvas());
            if matches!(cell.symbol(), "█" | "#") {
                cell.set_symbol(g.scrollbar()).set_style(theme.page_mark());
            }
            if g.wide_ambiguous && cell.symbol() == "†" {
                cell.set_symbol("\"");
            }
            buf[(edge - 1, y)] = cell;
        }
        slot.x = edge - 1;
    }
    pub(crate) fn set_sheet(&mut self, pad: Option<u16>, zen: bool) {
        self.page.zen = zen;
        self.page.sheet = pad;
    }
    pub(crate) fn gutter_width(&self, theme: &Theme) -> u16 {
        if !self.show_gutter || self.gutter.width(self.doc.len_lines(), theme) == 0 {
            0
        } else if self.page.enabled {
            self.doc.len_lines().max(1).ilog10() as u16 + 3
        } else {
            self.gutter.width(self.doc.len_lines(), theme)
        }
    }
    pub(super) fn toggle_wrap(&mut self) {
        self.set_wrap_mode(match self.wrap_mode {
            WrapMode::None => WrapMode::Word,
            WrapMode::Word if !self.page.enabled => WrapMode::Char,
            _ => WrapMode::None,
        });
        if self.page.enabled {
            self.scroll_left = 0;
            self.scroll_subrow = 0;
            self.page.overrides.soft_wrap = Some(self.wrap_mode != WrapMode::None);
            self.persist();
        }
    }
    pub(super) fn toggle_special(&mut self) {
        if !self.page.enabled {
            return;
        }
        self.page.special = match self.page.special {
            SpecialChars::Off if self.page.prefs.special == SpecialChars::Important => {
                SpecialChars::Important
            }
            SpecialChars::Off => SpecialChars::All,
            _ => SpecialChars::Off,
        };
        self.page.overrides.special_chars = Some(self.page.special.label().into());
        self.persist();
    }
    pub(super) fn page_step(&self) -> usize {
        if self.page.enabled {
            scroll::page_step(self.page_size)
        } else {
            self.page_size
        }
    }
    pub(super) fn follow_row(&self, row: usize) -> usize {
        self.scroll_top
            .clamp((row + 1).saturating_sub(self.page_size.max(1)), row)
    }
    pub(super) fn line_marks(&self, line: usize, theme: &Theme) -> Option<LineMarks> {
        if !self.page.enabled {
            return None;
        }
        let mut chars: Vec<_> = self.doc.rope().line(line).chars().collect();
        if chars.last() == Some(&'\n') {
            chars.pop();
            if chars.last() == Some(&'\r') {
                chars.pop();
            }
        }
        let shell = self.page.prefs.shell;
        Some(LineMarks {
            level: self.page.special,
            trailing: if self.page.zen {
                usize::MAX
            } else {
                chars
                    .iter()
                    .rposition(|c| !matches!(c, ' ' | '\t'))
                    .map_or(0, |i| i + 1)
            },
            chars,
            g: ChromeGlyphs::for_config(
                theme.tier(),
                shell.icons,
                shell.ambiguous_width == AmbiguousWidth::Wide,
            ),
            mark: if theme.tier() == crate::commands::tree::tui::theme::Tier::T0 {
                Style::new().add_modifier(ratatui_core::style::Modifier::REVERSED)
            } else {
                theme.page_mark()
            },
            warning: theme.bidi_warning_style(),
            trailing_style: theme.trailing_space_style(),
        })
    }
}
pub(super) struct LineMarks {
    level: SpecialChars,
    chars: Vec<char>,
    trailing: usize,
    g: ChromeGlyphs,
    pub(super) mark: Style,
    warning: Style,
    trailing_style: Style,
}
impl LineMarks {
    pub(super) fn cell(&self, cell: &VisualCell) -> Option<(MarkGlyph, Style)> {
        if cell.raw_char_start == cell.raw_char_end {
            return None;
        }
        let mut m = Mark::of(*self.chars.get(cell.raw_char_start)?)?;
        if m == Mark::Space && cell.raw_char_start >= self.trailing {
            m = Mark::TrailingSpace;
        }
        if !m.visible(self.level, true) || (m == Mark::SoftHyphen && cell.grapheme == "-") {
            return None;
        }
        let style = match m {
            Mark::Bidi => self.warning,
            Mark::TrailingSpace => self.trailing_style,
            _ => self.mark,
        };
        Some((m.glyph(self.g)?, style))
    }
    pub(super) fn end(&self) -> Option<&'static str> {
        Mark::LineEnd
            .visible(self.level, true)
            .then_some(self.g.line_end)
    }
    pub(super) fn continuation(&self) -> &'static str {
        if self.g.ascii() {
            self.g.continuation
        } else {
            "↪"
        }
    }
    pub(super) fn overflow(
        &self,
        buf: &mut Buffer,
        text: Rect,
        gutter: u16,
        width: u16,
        left: u16,
    ) {
        let style = if self.g.mono { Style::new() } else { self.mark };
        if left > 0 && width > 0 && gutter > 0 {
            buf[(text.x - 1, text.y)]
                .set_symbol(self.g.overflow_left)
                .set_style(style);
        }
        if width > left.saturating_add(text.width) {
            buf[(text.right(), text.y)]
                .set_symbol(self.g.overflow_right)
                .set_style(style);
        }
    }
}
