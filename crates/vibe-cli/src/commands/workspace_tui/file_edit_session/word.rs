#![deny(unsafe_code)]
mod frame;
use super::*;
use crate::commands::tree::tui::{
    settings::page_prefs::*,
    ui::{
        EditorWidthMode, PreviewMode,
        editor::WrapMode,
        editor_chrome::{
            contribution::{CaretContext, EditorShellContribution},
            ruler::{self, RulerAction},
            sheet::SheetSpec,
            shell::{Frame, ShellModal},
            stats_modal::StatsModal,
        },
        markdown_editor::MarkdownRequest,
    },
};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use unicode_segmentation::UnicodeSegmentation;
mod toggles;
impl SessionEditor {
    pub(super) fn contribute<T>(&self, f: impl FnOnce(&dyn EditorShellContribution) -> T) -> T {
        match self {
            Markdown(e) => f(e.as_ref()),
            Source(e) => f(e.as_ref()),
        }
    }
    pub(super) fn inner(&self) -> bool {
        match self {
            Markdown(e) => e.inner_ui(),
            Source(e) => e.overlay.is_some(),
        }
    }
    pub(super) fn geometry(&self, t: &Theme) -> (PagePrefs, SheetSpec) {
        let (p, text_width, fit_to_window, (code, gutter, right_slot)) = match self {
            Markdown(e) => (
                e.page_prefs(),
                e.column_width,
                e.width_mode == EditorWidthMode::FitToScreen,
                (false, 0, 0),
            ),
            Source(e) => {
                let mut p = e.widget.page().prefs;
                p.special = e.widget.page().special;
                p.soft_wrap = e.widget.wrap_mode() != WrapMode::None;
                (
                    p,
                    p.code_width,
                    e.widget.page().fit,
                    (
                        e.left_lanes().line_number_digits > 0,
                        crate::commands::tree::tui::ui::editor_chrome::sheet::gutter_width(
                            e.left_lanes(),
                        ),
                        e.right_slot(t),
                    ),
                )
            }
        };
        let [pad_left, pad_right, pad_top, pad_bottom] = p.padding();
        (
            p,
            SheetSpec {
                blame: match self {
                    Source(s) => s.review_chrome.blame,
                    Markdown(m) => m.requested_blame(),
                },
                text_width,
                fit_to_window,
                code,
                gutter,
                right_slot,
                pad_left: if code { 0 } else { pad_left },
                pad_right: if code { 2 } else { pad_right },
                pad_top,
                pad_bottom,
                sheet_left_offset: p.sheet_left_offset,
                sheet_right_offset: p.sheet_right_offset,
                ..Default::default()
            },
        )
    }
    pub(super) fn stats_rope(&self) -> &ropey::Rope {
        match self {
            Markdown(e) => e.shell_rope(),
            Source(e) => e.document().rope(),
        }
    }
    pub(super) fn selected(&self) -> Option<String> {
        match self {
            Markdown(e) => e.shell_selection(),
            Source(e) => {
                let s = e.widget.selected_raw_text();
                (!s.is_empty()).then_some(s)
            }
        }
    }
}
impl FileEditSession {
    pub(super) fn change_targets(&self) -> Vec<git_changes::ChangeNavTarget> {
        self.live_git
            .as_ref()
            .map(|g| g.hunk_targets())
            .unwrap_or_default()
    }
    pub(super) fn jump_line(&mut self, line: usize) {
        let mut pos = self.location().position;
        self.jump_from = Some(pos.clone());
        pos.line = line;
        pos.col = 0;
        pos.scroll_top = line.saturating_sub(usize::from(self.shell.text_height / 2));
        self.editor.restore_position(pos);
    }
    fn step_node(&mut self, forward: bool) {
        let line = self.location().position.line;
        let outline = || {
            self.editor
                .contribute(|c| EditorShell::next_node(c, line, forward))
        };
        let changes = || {
            self.live_git
                .as_ref()
                .and_then(|g| g.next_change_line(line, forward))
        };
        let target = match self.goto_changes {
            Some(true) => changes().or_else(outline),
            Some(false) => outline(),
            None => outline().or_else(changes),
        };
        if let Some(line) = target {
            self.jump_line(line);
        }
    }
    fn open_changes(&mut self) -> bool {
        let targets = self.change_targets();
        if targets.is_empty() {
            return false;
        }
        let line = self.location().position.line;
        self.goto_pick = Some(targets.iter().position(|t| t.line >= line).unwrap_or(0));
        true
    }
    pub(super) fn handle_goto(&mut self, e: &Event, t: &Theme, map: &vibe_actions::Keymap) -> bool {
        let Some(i) = self.goto_pick else {
            return false;
        };
        let Event::Key(k) = e else {
            return true;
        };
        let targets = self.change_targets();
        let n = targets.len() + 2;
        match k.code {
            K::Esc => self.goto_pick = None,
            K::Up | K::BackTab => self.goto_pick = Some((i + n - 1) % n),
            K::Down | K::Tab => self.goto_pick = Some((i + 1) % n),
            K::Home => self.goto_pick = Some(0),
            K::End => self.goto_pick = Some(n - 1),
            K::Enter => {
                self.goto_pick = None;
                if let Some(target) = targets.get(i) {
                    self.goto_changes = Some(true);
                    self.jump_line(target.line);
                } else if i == n - 2 {
                    self.goto_changes = Some(false);
                    self.step_node(true);
                } else {
                    self.goto_changes = None;
                    self.editor.input(
                        &Event::Key(KeyEvent::new(K::Char('g'), KeyModifiers::CONTROL)),
                        t,
                        map,
                    );
                }
            }
            _ => {}
        }
        true
    }
    pub(in super::super) fn apply_prefs(&mut self, p: EditorPrefs, t: &Theme) {
        self.reload_prefs = p;
        match &mut self.editor {
            Markdown(e) => e.apply_defaults(&p.page, p.column_width),
            Source(e) => e.apply_prefs(p),
        }
        let (p, spec) = self.editor.geometry(t);
        let width_changed = self.shell.prefs.shell.ambiguous_width != p.shell.ambiguous_width;
        self.shell.refresh(p, spec);
        if width_changed {
            self.refresh_git_changes();
        }
    }
}
impl WorkspaceApp {
    fn write_page(&mut self, key: &'static str, value: toml::Value) {
        #[cfg(not(test))]
        let paths = crate::commands::prefs::load(&self.root).map(|l| Some(l.paths));
        #[cfg(test)]
        let paths: anyhow::Result<_> =
            Ok(self.file_edit.as_ref().and_then(|s| s.test_paths.as_ref()));
        if let Err(e) = paths.and_then(|paths| {
            if let Some(paths) = paths {
                crate::commands::tree::tui::settings::ui_prefs::set_editor_pref_key(
                    &paths,
                    key,
                    value.clone(),
                )?;
            }
            Ok(())
        }) {
            self.file_edit
                .as_mut()
                .unwrap()
                .shell
                .set_notice(e.to_string());
            return;
        }
        let p = &mut self.editor_prefs.page;
        let text = value.as_str().unwrap_or_default();
        let number = value.as_integer().unwrap_or_default();
        match key {
            PAGE_SIZE_LOCK => p.size_lock = value.as_bool().unwrap(),
            PAGE_COMPACT => p.compact = value.as_bool().unwrap(),
            PAGE_PARAGRAPH_SPACING => p.paragraph_spacing = number as u16,
            "vibe.editor.shell.ribbon" => p.shell.ribbon = RibbonMode::parse(text).unwrap(),
            "vibe.editor.shell.ruler" => p.shell.ruler = RulerMode::parse(text).unwrap(),
            "vibe.editor.shell.keytips" => p.shell.keytips = KeyTipsMode::parse(text).unwrap(),
            PAGE_PADDING_LEFT => p.padding_left = number as u16,
            PAGE_PADDING_RIGHT => p.padding_right = number as u16,
            PAGE_PADDING_TOP => p.padding_top = number as u16,
            PAGE_PADDING_BOTTOM => p.padding_bottom = number as u16,
            PAGE_SHEET_LEFT_OFFSET => p.sheet_left_offset = number as i16,
            PAGE_SHEET_RIGHT_OFFSET => p.sheet_right_offset = number as i16,
            PAGE_CODE_WIDTH => p.code_width = number as u16,
            "vibe.editor.column-width" => self.editor_prefs.column_width = number as u16,
            _ => return,
        }
        self.apply_editor_prefs(self.editor_prefs);
    }
    pub(super) fn run_shell_action(&mut self, a: A) -> Outcome {
        let s = self.file_edit.as_mut().unwrap();
        let prefs = self.editor_prefs;
        let mut key = None;
        match a {
            A::OpenAppearanceSettings => {
                if let Err(err) = settings_screen::activate(self) {
                    self.file_edit
                        .as_mut()
                        .unwrap()
                        .shell
                        .set_notice(err.to_string())
                } else if self.navigate(Screen::Settings, NavIntent::Plain) {
                    self.settings
                        .as_mut()
                        .unwrap()
                        .open_page_focused("vibe.prefs.editor.appearance", "");
                }
                return Outcome::Keep;
            }
            A::Pref(k, v) => {
                self.write_page(k, v);
                return Outcome::Keep;
            }
            A::Key(5) if s.open_changes() => {}
            A::Key(n) => key = Some(Event::Key(KeyEvent::new(KeyCode::F(n), KeyModifiers::NONE))),
            A::Margins(d) => match &mut s.editor {
                Markdown(e) => {
                    let mode = e.width_mode;
                    e.change_layout(Some(d), &prefs.page, prefs.column_width);
                    e.width_mode = mode;
                    e.save_width();
                }
                Source(e) => e
                    .widget
                    .change_layout(Some(d), &prefs.page, e.widget.page().fit),
            },
            A::Layout(d) => match &mut s.editor {
                Markdown(e) => e.change_layout(d, &prefs.page, prefs.column_width),
                Source(e) => e.widget.change_layout(d, &prefs.page, false),
            },
            A::Ruler(RulerAction::LockedNotice) => {
                s.shell.set_notice(ruler::locked_notice(self.lang))
            }
            A::Ruler(r) => {
                if let Markdown(e) = &mut s.editor {
                    match r {
                        RulerAction::AdjustListIndent { level } => {
                            let old = e
                                .page_contribution()
                                .ruler_markers(CaretContext {
                                    line: e.position().line,
                                    byte_column: 0,
                                    selection: false,
                                })
                                .first()
                                .map_or(0, |m| m.column);
                            e.apply_ruler_list_indent(level as i16 - old as i16);
                        }
                        RulerAction::AlignTableColumn { column, width } => {
                            e.apply_ruler_table_col_width(column, width.into());
                        }
                        _ => {}
                    }
                }
            }
            A::Prompt(r, text) => {
                if let Markdown(e) = &mut s.editor {
                    match r {
                        MarkdownRequest::EditLink(label, _) => {
                            e.edit_link(&label, &text);
                        }
                        MarkdownRequest::Language(_) => {
                            EditorShell::declare(e.as_mut(), &text);
                        }
                        MarkdownRequest::Open(_) => {
                            s.shell.set_notice(text);
                        }
                    }
                }
            }
            A::Invoke(_) | A::Command(_) => {
                let id = match &a {
                    A::Invoke(addr) => addr.name(),
                    A::Command(n) => *n,
                    _ => unreachable!(),
                };
                match id {
                    "layout.fit" => match &mut s.editor {
                        Markdown(e) => {
                            e.width_mode = EditorWidthMode::FitToScreen;
                            e.save_width();
                        }
                        Source(e) => {
                            e.widget
                                .change_layout(Some(s.shell.ruler.preview()), &prefs.page, true)
                        }
                    },
                    "goto.open" if s.open_changes() => {}
                    "goto.open" => {
                        key = Some(Event::Key(KeyEvent::new(
                            KeyCode::Char('g'),
                            KeyModifiers::CONTROL,
                        )))
                    }
                    "goto.next" | "goto.prev" => s.step_node(id == "goto.next"),
                    "markup.less" | "markup.more" => {
                        let target = s
                            .editor
                            .contribute(|c| EditorShell::markup_step(c, id == "markup.more"));
                        if let Markdown(e) = &mut s.editor {
                            match target {
                                Some("reading") => e.set_mode(PreviewMode::Reading),
                                Some("live") => e.set_mode(PreviewMode::Live),
                                Some("source") => e.set_mode(PreviewMode::Source),
                                _ => {}
                            }
                        }
                    }
                    "toggle.zen" => return Outcome::ToggleZen,
                    "save" => return Outcome::Save,
                    "close" => {
                        return if s.editor.is_dirty() {
                            Outcome::PromptDiscard
                        } else {
                            Outcome::Cancel
                        };
                    }
                    "file.stats" | "file.info" => {
                        let stats = s.stats();
                        s.shell.active_modal = Some(if id == "file.stats" {
                            ShellModal::Stats(
                                StatsModal(stats),
                                match &s.editor {
                                    Markdown(e) => Some(e.fenced_code_lines()),
                                    Source(_) => None,
                                },
                            )
                        } else {
                            ShellModal::FileInfo(
                                stats,
                                s.snapshot.map_or_else(
                                    || s.editor.stats_rope().len_bytes() as u64,
                                    |x| x.0,
                                ),
                            )
                        })
                    }
                    "layout.save.default" => {
                        let d = s.shell.ruler.preview();
                        let [l, r, t, b] = d.margins;
                        let width = if matches!(s.editor, Markdown(_)) {
                            "vibe.editor.column-width"
                        } else {
                            PAGE_CODE_WIDTH
                        };
                        for (k, v) in [
                            (width, d.text_width as i64),
                            (PAGE_PADDING_LEFT, l.into()),
                            (PAGE_PADDING_RIGHT, r.into()),
                            (PAGE_PADDING_TOP, t.into()),
                            (PAGE_PADDING_BOTTOM, b.into()),
                            (PAGE_SHEET_LEFT_OFFSET, d.sheet_left_offset.into()),
                            (PAGE_SHEET_RIGHT_OFFSET, d.sheet_right_offset.into()),
                        ] {
                            self.write_page(k, v.into());
                        }
                        return Outcome::Keep;
                    }
                    _ => match &mut s.editor {
                        Source(e) => {
                            if id == "toggle.fit" {
                                e.widget.change_layout(
                                    Some(s.shell.ruler.preview()),
                                    &prefs.page,
                                    !e.widget.page().fit,
                                );
                            } else if e.execute_action(if id == "goto" { "goto.line" } else { id })
                            {
                                return e.take_navigation_request().unwrap_or(Outcome::Keep);
                            }
                        }
                        Markdown(e) => match id {
                            "mode.reading" => e.set_mode(PreviewMode::Reading),
                            "mode.live" => e.set_mode(PreviewMode::Live),
                            "mode.source" => e.set_mode(PreviewMode::Source),
                            "split" => e.set_mode(PreviewMode::Split),
                            "toggle.fit" | "toggle.wrap" | "toggle.marks" => {
                                let c = match id {
                                    "toggle.fit" => 'u',
                                    "toggle.wrap" => 'z',
                                    _ => '8',
                                };
                                key = Some(Event::Key(KeyEvent::new(
                                    KeyCode::Char(c),
                                    KeyModifiers::ALT,
                                )))
                            }
                            _ => {
                                if !e.execute_action(id)
                                    && let A::Invoke(addr) = &a
                                    && let Some(binding) =
                                        self.actions.keymap.bindings_for(addr).first()
                                {
                                    key = shortcuts_view::event(binding.chord[0]);
                                } else if id == "goto" {
                                    key = Some(Event::Key(KeyEvent::new(
                                        KeyCode::Char('g'),
                                        KeyModifiers::CONTROL,
                                    )))
                                }
                            }
                        },
                    },
                }
            }
            _ => {}
        }
        if let Some(event) = key {
            return s.editor.input(&event, &self.theme, &self.actions.keymap);
        }
        Outcome::Keep
    }
}
