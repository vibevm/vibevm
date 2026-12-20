#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::{
    settings::page_prefs::*,
    ui::{
        EditorWidthMode, PreviewMode,
        editor::WrapMode,
        editor_chrome::{
            contribution::{CaretContext, EditorShellContribution},
            ribbon::RibbonToggleState,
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
    fn toggles(&self, p: PagePrefs, spec: SheetSpec) -> RibbonToggleState {
        let layout = ruler::DocLayoutDelta::from_spec(spec);
        let mut state = RibbonToggleState {
            in_code_injection: matches!(self, Markdown(md) if md.active_injection_lang().is_some()),
            size_locked: p.size_lock,
            is_dirty: self.is_dirty(),
            ..Default::default()
        };
        let mut press = |name: &str, active: bool| {
            if active {
                state.pressed_actions.push(name.into());
            }
        };
        press("toggle.wrap", p.soft_wrap);
        press("toggle.marks", p.special != SpecialChars::Off);
        press(
            "layout.symmetric",
            i32::from(layout.sheet_left_offset) == -(layout.width() / 2),
        );
        match self {
            Markdown(e) => {
                let a = e.active_formatting_flags();
                press("bold", a.bold);
                press("italic", a.italic);
                press("underline", a.underline);
                press("strike", a.strike);
                press("spoiler", a.spoiler);
                press("code", a.code);
                press("list.bullet", a.bullet_list);
                press("list.numbered", a.numbered_list);
                press("list.task", a.task_list);
                press("quote", a.quote);
                press("toggle.compact", p.compact);
                let styles = ["style.normal", "one", "two", "three", "four", "five", "six"];
                press(styles[usize::from(a.heading_level)], true);
                press(
                    match e.mode() {
                        PreviewMode::Live => "mode.live",
                        PreviewMode::Reading => "mode.reading",
                        PreviewMode::Source => "mode.source",
                        PreviewMode::Split => "split",
                    },
                    true,
                );
            }
            Source(e) => {
                press("toggle.line.numbers", e.show_line_numbers());
                press("toggle.minimap", e.minimap_visible());
                state.active_lang = e.language_label();
            }
        }
        state
    }
    fn stats_rope(&self) -> &ropey::Rope {
        match self {
            Markdown(e) => e.shell_rope(),
            Source(e) => e.document().rope(),
        }
    }
    fn selected(&self) -> Option<String> {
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
    fn step_node(&mut self, forward: bool) {
        let mut pos = self.location().position;
        if let Some(line) = self
            .editor
            .contribute(|c| EditorShell::next_node(c, pos.line, forward))
        {
            pos.line = line;
            pos.col = 0;
            pos.scroll_top = line.saturating_sub(usize::from(self.shell.text_height / 2));
            self.editor.restore_position(pos);
        }
    }
    fn stats(&mut self) -> DocumentStats {
        let rev = self.editor.revision();
        let mut stats = match self.cached_stats {
            Some((v, stats)) if v == rev => stats,
            _ => {
                let mut stats = DocumentStats::from_chunks(self.editor.stats_rope().chunks());
                if let Markdown(e) = &self.editor {
                    e.apply_prose_stats(&mut stats);
                }
                self.cached_stats = Some((rev, stats));
                stats
            }
        };
        stats.selected_words = self.editor.selected().map(|s| s.unicode_words().count());
        stats
    }

    pub(in super::super) fn apply_prefs(&mut self, p: EditorPrefs, t: &Theme) {
        match &mut self.editor {
            Markdown(e) => e.apply_defaults(&p.page, p.column_width),
            Source(e) => e.apply_prefs(p),
        }
        let (p, spec) = self.editor.geometry(t);
        self.shell.refresh(p, spec);
    }
    pub(super) fn draw_shell(
        &mut self,
        area: Rect,
        buf: &mut Buffer,
        t: &Theme,
        lang: UiLang,
        user: &actions_catalog::user_keymap::UserKeymapState,
        bundle: &actions_catalog::WorkspaceActionBundle,
    ) {
        let map = user.effective_keymap();
        let zen = self.zen.is_some();
        let (p, saved) = self.editor.geometry(t);
        self.shell.refresh(p, saved);
        // Paint the draft without touching document overrides or the persisted width.
        let drag = self.shell.ruler.layout_drag();
        self.shell.spec = drag.map_or(saved, |d| d.sheet(saved));
        let spec = self.shell.spec;
        let caret = match &self.editor {
            Markdown(e) => e.position(),
            Source(e) => e.position(),
        };
        self.editor.contribute(|c| {
            self.shell.sync_problems(
                c,
                CaretContext {
                    line: caret.line,
                    byte_column: caret.col,
                    selection: false,
                },
            )
        });
        let (body, plan) = self.shell.body(area, zen, self.editor.inner());
        let docks = if zen {
            Default::default()
        } else {
            self.shell.panels.resolve(area.width, plan.bottom_panel)
        };
        let pane = Rect::new(
            body.x + docks.left,
            body.y,
            body.width - docks.left - docks.right,
            body.height,
        );
        let air = (plan.top, plan.bottom);
        let (group, info, eol, pos, heading, ch, split_sheet) = match &mut self.editor {
            Markdown(e) => {
                e.shell_page(lang, air);
                let mode = e.width_mode;
                if drag.is_some() {
                    e.preview_sheet(spec);
                }
                e.render_with_keymap(pane, buf, t, Some(map));
                if drag.is_some() {
                    e.preview_sheet(saved);
                    e.width_mode = mode;
                }
                (
                    "vibe.markdown.editor",
                    self.md_encoding,
                    self.md_eol,
                    e.position(),
                    e.current_heading_index(),
                    e.shell_char(),
                    e.split_sheet(
                        pane,
                        SheetSpec {
                            pad_top: plan.top,
                            pad_bottom: plan.bottom,
                            ..spec
                        },
                    ),
                )
            }
            Source(e) => {
                e.set_lang(lang);
                e.dock_right(docks.right > 0);
                e.widget.shell_air(air);
                if drag.is_some() {
                    e.widget.preview_sheet(spec);
                }
                e.render_live(pane, buf, t, &|_, k| k.into());
                if drag.is_some() {
                    e.widget.preview_sheet(saved);
                }
                let pos = e.position();
                let doc = e.document();
                (
                    "vibe.editor",
                    doc.encoding(),
                    doc.eol(),
                    pos,
                    None,
                    doc.line_text(pos.line).chars().nth(pos.col),
                    None,
                )
            }
        };
        let stats = self.stats();
        let words = stats.words;
        let selected_words = stats.selected_words;
        let label = |id: &str, n| {
            let (group, id) = if n == 5 {
                ("vibe.editor.shell", "goto.open")
            } else if n == 9 {
                ("vibe.editor.shell", "ribbon.menu")
            } else {
                (group, id)
            };
            let addr = vibe_actions::ActionAddr::new(group, id).unwrap();
            if map.primary_label(&addr) != bundle.keymap.primary_label(&addr) {
                map.primary_label(&addr).unwrap_or_else(|| "—".into())
            } else {
                format!("F{n}")
            }
        };
        let frame = Frame {
            area,
            body,
            split_sheet,
            toggles: self.editor.toggles(p, spec),
            read_only: matches!(&self.editor, Markdown(e) if e.mode() == PreviewMode::Reading),
            plan,
            lang,
            theme: t,
            path: &self.path.to_string_lossy(),
            filename: &self.path.file_name().unwrap_or_default().to_string_lossy(),
            encoding: info.encoding.name(),
            eol: eol.label(),
            caret: CaretContext {
                line: pos.line,
                byte_column: pos.col,
                selection: selected_words.is_some(),
            },
            column: pos.col,
            heading,
            words,
            selected_words,
            ch,
            zen,
            map,
            label: &label,
        };
        self.editor.contribute(|c| self.shell.draw(frame, c, buf));
        self.shell.spec = saved;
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
