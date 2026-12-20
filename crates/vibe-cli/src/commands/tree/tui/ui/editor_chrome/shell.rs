#![deny(unsafe_code)]
use super::{
    contribution::{CaretContext, EditorShellContribution},
    glyphs::ChromeGlyphs,
    height_plan::{self, HeightPlan},
    keybar,
    margins_modal::MarginsModal,
    ribbon::{RibbonEvent, RibbonFocus, RibbonState, RibbonToggleState},
    ribbon_render::RibbonView,
    ruler::{self, DocLayoutDelta, Handle, RulerAction, RulerState},
    sheet::{self, SheetSpec},
    stats_modal::{DocumentStats, FileInfoModal, StatsModal},
    status_bar::{self, StatusBar, StatusClickTarget as Target, StatusHitPlan},
};
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{
        settings::{TreeSettings, page_prefs::*},
        theme::Theme,
        ui::{markdown_editor::MarkdownRequest, system::modal::*},
    },
    workspace_tui::actions_catalog::WorkspaceActionBundle,
};
use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{
    Event, KeyCode as K, KeyEvent, KeyEventKind, KeyModifiers as M, MouseButton, MouseEventKind,
};
use std::time::Instant;
use vibe_actions::ActionAddr;
mod input;
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ShellFocus {
    Editor,
    Ribbon,
    Ruler,
}
use ShellFocus::*;
// File and All Commands menus share the ribbon's nested focus and escape stack.
pub(crate) enum ShellModal {
    Stats(StatsModal),
    FileInfo(DocumentStats, u64),
    Margins(MarginsModal),
    Prompt(MarkdownRequest, String),
}
pub(crate) enum FileEditAction {
    Pass,
    Keep,
    OpenAppearanceSettings,
    Invoke(ActionAddr),
    Command(&'static str),
    Key(u8),
    Layout(Option<DocLayoutDelta>),
    Ruler(RulerAction),
    Prompt(MarkdownRequest, String),
    Pref(&'static str, toml::Value),
}
pub(crate) struct EditorShell {
    pub ribbon: RibbonState,
    pub ruler: RulerState,
    pub active_modal: Option<ShellModal>,
    pub notice: Option<String>,
    pub focus: ShellFocus,
    pub last_status_hits: StatusHitPlan,
    pub last_keybar_hits: Vec<(Rect, u8)>,
    pub last_ruler_hits: Vec<(u16, u16, Handle)>,
    buttons: Vec<Rect>,
    pub spec: SheetSpec,
    pub prefs: PagePrefs,
}
pub(crate) struct Frame<'a> {
    pub area: Rect,
    pub body: Rect,
    pub split_sheet: Option<[sheet::SheetPlan; 2]>,
    pub toggles: RibbonToggleState,
    pub read_only: bool,
    pub plan: HeightPlan,
    pub lang: UiLang,
    pub theme: &'a Theme,
    pub path: &'a str,
    pub filename: &'a str,
    pub encoding: &'a str,
    pub eol: &'a str,
    pub caret: CaretContext,
    pub column: usize,
    pub heading: Option<(usize, usize)>,
    pub words: usize,
    pub selected_words: Option<usize>,
    pub ch: Option<char>,
    pub zen: bool,
    pub map: &'a vibe_actions::Keymap,
    pub label: &'a dyn Fn(&str, u8) -> String,
}
impl EditorShell {
    pub fn new(
        lang: UiLang,
        prefs: PagePrefs,
        spec: SheetSpec,
        editor: &dyn EditorShellContribution,
        bundle: &WorkspaceActionBundle,
    ) -> Self {
        Self {
            ribbon: RibbonState::new(
                lang,
                prefs.shell.ribbon,
                editor,
                CaretContext {
                    line: 0,
                    byte_column: 0,
                    selection: false,
                },
                bundle,
            ),
            ruler: RulerState::new(DocLayoutDelta::from_spec(spec), prefs.size_lock),
            active_modal: None,
            notice: None,
            focus: Editor,
            last_status_hits: Default::default(),
            last_keybar_hits: vec![],
            last_ruler_hits: vec![],
            buttons: vec![],
            spec,
            prefs,
        }
    }
    pub fn set_notice(&mut self, text: impl Into<String>) {
        let text = text.into();
        self.notice = (!text.is_empty()).then_some(text)
    }
    pub fn refresh(&mut self, p: PagePrefs, spec: SheetSpec) {
        if self.ribbon.mode != p.shell.ribbon {
            self.ribbon.set_mode(p.shell.ribbon);
            self.focus = Editor;
        }
        if spec != self.spec && self.focus != Ruler {
            self.ruler = RulerState::new(DocLayoutDelta::from_spec(spec), p.size_lock);
        }
        self.ruler.set_locked(p.size_lock);
        self.prefs = p;
        self.spec = spec;
    }
    pub fn body(&self, area: Rect, zen: bool, search: bool) -> (Rect, HeightPlan) {
        let s = self.prefs.shell;
        let mut p = height_plan::plan(
            area.height,
            s.ribbon,
            s.ruler,
            self.spec.pad_top,
            self.spec.pad_bottom,
            search,
            false,
        );
        if zen {
            p.tabs = false;
            p.commands = 0;
            p.labels = false;
            p.ruler = RulerMode::Off;
            p.keybar = false;
            p.status = false;
        }
        let top = u16::from(p.tabs)
            + p.commands
            + u16::from(p.labels)
            + u16::from(p.ruler == RulerMode::Full);
        let bottom = u16::from(p.keybar) + u16::from(p.status);
        (
            Rect::new(area.x, area.y + top, area.width, area.height - top - bottom),
            p,
        )
    }
    pub fn draw(&mut self, f: Frame<'_>, editor: &dyn EditorShellContribution, buf: &mut Buffer) {
        let Frame {
            area,
            body,
            plan,
            lang,
            theme,
            caret,
            ..
        } = f;
        let p = self.prefs;
        let s = p.shell;
        let g = ChromeGlyphs::for_config(
            theme.tier(),
            s.icons,
            s.ambiguous_width == AmbiguousWidth::Wide,
        );
        let mac = s.macos_option_as_alt == MacosOptionAsAlt::No;
        self.ribbon.catalog.sync(f.map);
        self.ruler.refresh_markers(editor, caret);
        let sheet = f.split_sheet.map(|[left, _]| left).unwrap_or_else(|| {
            sheet::plan(
                body,
                SheetSpec {
                    pad_top: plan.top,
                    pad_bottom: plan.bottom,
                    ..self.spec
                },
            )
        });
        self.last_ruler_hits = match f.split_sheet {
            Some([left, right]) => {
                ruler::paint_split(buf, left, right, plan.ruler, &self.ruler, g, theme)
            }
            None => ruler::paint(buf, sheet, plan.ruler, &self.ruler, g, theme),
        };
        let width = self.spec.text_width;
        self.ribbon.toggles = RibbonToggleState {
            text_width: width,
            clamped_width: (sheet.text.width < width).then_some(sheet.text.width),
            ..f.toggles
        };
        self.ribbon.refresh(lang, editor, caret);
        let row = |i| Rect::new(area.x, area.bottom() - i, area.width, 1);
        self.last_status_hits = if plan.status {
            let hint = self
                .ribbon
                .status_hint(lang, mac, g.mono)
                .or_else(|| self.ruler.status_hint(lang));
            status_bar::draw_status_bar(
                row(1 + u16::from(plan.keybar)),
                &StatusBar {
                    read_only: f.read_only,
                    file_name: Some(f.filename.into()),
                    dirty: self.ribbon.toggles.is_dirty,
                    ribbon_hidden: !plan.tabs,
                    mode: s.status_bar,
                    lang,
                    glyphs: g,
                    line: caret.line + 1,
                    column: f.column + 1,
                    heading: f.heading,
                    words: f.words,
                    selected_words: f.selected_words,
                    telegram: None,
                    encoding: f.encoding,
                    eol: f.eol,
                    show_all: p.special == SpecialChars::All,
                    no_wrap: !p.soft_wrap,
                    unlocked: !p.size_lock,
                    width: self.spec.text_width,
                    effective_width: sheet.text.width,
                    chrome_hint: hint.as_deref(),
                    transient_notice: self.notice.as_deref(),
                    char_under_caret: f.ch,
                },
                editor,
                theme,
                buf,
            )
        } else {
            Default::default()
        };
        self.last_keybar_hits = if plan.keybar {
            keybar::draw_live(row(1), lang, editor, theme, buf, f.label)
        } else {
            vec![]
        };
        RibbonView {
            area,
            plan: &plan,
            theme,
            glyphs: &g,
            lang,
            filename: f.filename,
            tips: s.keytips,
            macos_option_no: mac,
        }
        .draw(&mut self.ribbon, buf);
        self.buttons.clear();
        self.buttons = match &self.active_modal {
            None => return,
            Some(ShellModal::Stats(m)) => m.draw(area, lang, theme, buf),
            Some(ShellModal::FileInfo(stats, size)) => FileInfoModal {
                path: f.path,
                encoding: f.encoding,
                eol: f.eol,
                byte_size: *size,
                lines: stats.lines,
                words: stats.words,
            }
            .draw(area, lang, theme, buf),
            Some(ShellModal::Margins(m)) => m.paint(area, lang, theme, buf),
            Some(ShellModal::Prompt(req, text)) => {
                let title = match req {
                    MarkdownRequest::Language(_) => lang.tr("Language", "Язык"),
                    MarkdownRequest::EditLink(..) => lang.tr("Link target", "Адрес ссылки"),
                    MarkdownRequest::Open(_) => lang.tr("Link", "Ссылка"),
                };
                Modal::paint(
                    area,
                    &ModalSpec {
                        title,
                        kind: ModalKind::Message,
                        blocks: vec![ModalBlock::Paragraph(text)],
                        buttons: vec![ModalButton {
                            label: "OK",
                            enabled: true,
                            destructive: false,
                        }],
                        focused_button: 0,
                        max_width: 72,
                        max_height: 12,
                        hint_entries: vec![],
                    },
                    theme,
                    buf,
                )
            }
        }
        .buttons;
    }
}
