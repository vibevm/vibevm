#![deny(unsafe_code)]
use super::*;

impl WorkspaceApp {
    pub(in super::super::super) fn poll_external_editor(&mut self) -> bool {
        let busy = self.worktree_job_running();
        self.file_edit.as_mut().is_some_and(|s| {
            if let Some(view) = &mut s.compare {
                let ready = view.poll();
                if ready && s.review_view.options.flag("diff_collapse_unchanged") == Some(false) {
                    view.view.get_mut().toggle_all_folds();
                }
                if !view.busy() {
                    use ratatui_crossterm::crossterm::event::{KeyEvent, KeyModifiers};
                    for _ in 0..std::mem::take(&mut s.review_anchor) {
                        view.handle_key(KeyEvent::new(K::F(7), KeyModifiers::NONE));
                    }
                }
                return ready;
            }
            let changed = s.poll_picker(self.lang) | s.poll_map();
            let pending = s.external_pending();
            let result =
                s.check_external_change(ReloadTrigger::Poll, self.history_sink.as_ref(), self.lang);
            let saved = s.autosave(Instant::now(), busy, self.history_sink.as_ref(), self.lang);
            changed
                || saved
                || pending != s.external_pending()
                || matches!(
                    result,
                    ExternalCheckOutcome::ReloadedClean | ExternalCheckOutcome::Unavailable(_)
                )
        })
    }
}
impl FileEditSession {
    pub(super) fn stats(&mut self) -> DocumentStats {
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

    pub(in super::super) fn draw_shell(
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
        let (mut body, plan) = self.shell.body(area, zen, self.editor.inner());
        if self.original() && body.height > 1 {
            let y = body.y - u16::from(plan.ruler == RulerMode::Full);
            let base = &self.review_view.base_label;
            let line = match lang {
                UiLang::Ru => {
                    format!("Как было · {base} · только чтение. Вернуться к правке: Итог (F9 К А)")
                }
                UiLang::En => {
                    format!("Original · {base} · read-only. Return to editing: Final (F9 R A)")
                }
            };
            buf.set_stringn(
                area.x,
                y,
                line,
                area.width as usize,
                t.ribbon_active_tab_style(),
            );
            body.y += 1;
            body.height -= 1;
        }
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
        self.project_view(pane, t);
        let changes = self.live_git.as_ref().filter(|_| !zen && !self.original());
        let (group, info, eol, pos, heading, ch, split_sheet) = match &mut self.editor {
            Markdown(e) => {
                e.shell_page(lang, air);
                let mode = e.width_mode;
                if drag.is_some() {
                    e.preview_sheet(spec);
                }
                let mut markdown_pane = pane;
                if let Some(changes) = changes
                    && pane.width > 1
                    && pane.height > 0
                {
                    use crate::commands::tree::tui::ui::editor::right_margin::*;
                    markdown_pane.width -= 1;
                    OverviewRulerMargin {
                        mode: RightMarginMode::Overview,
                    }
                    .render_column(
                        Rect::new(markdown_pane.right(), pane.y, 1, pane.height),
                        e.shell_rope().len_lines(),
                        e.position().scroll_top,
                        usize::from(pane.height),
                        &changes.overview_markers(),
                        t,
                        buf,
                    );
                }
                e.render_with_keymap(markdown_pane, buf, t, Some(map));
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
                        markdown_pane,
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
                if e.search_hit_lines.is_empty() {
                    e.widget
                        .set_markers(changes.map(|c| c.overview_markers()).unwrap_or_default());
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
        self.paint_blame(buf, t, lang, pos.line);
        // Source chrome needs selection state, not a Unicode census of the
        // entire file on each keystroke. The stats dialog still computes it.
        let (words, selected_words) = if matches!(self.editor, Source(_)) {
            (0, self.editor.selected().map(|s| s.unicode_words().count()))
        } else {
            let stats = self.stats();
            (stats.words, stats.selected_words)
        };
        let label = |id: &str, n| {
            let (group, id) = match n {
                1 => ("core", "search"),
                5 => ("vibe.editor.shell", "goto.open"),
                9 => ("vibe.editor.shell", "ribbon.menu"),
                _ => (group, id),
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
            toggles: self.editor.toggles(p, spec, zen),
            read_only: !self.original()
                && matches!(&self.editor, Markdown(e) if e.mode() == PreviewMode::Reading),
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

impl FileEditSession {
    pub(in super::super) fn draw_goto(
        &self,
        area: Rect,
        buf: &mut Buffer,
        t: &Theme,
        lang: UiLang,
        i: usize,
    ) {
        use crate::commands::tree::tui::theme::Tier;
        use crate::commands::tree::tui::ui::system::modal::*;
        let targets = self.change_targets();
        let width = targets
            .iter()
            .map(|x| x.line + 1)
            .max()
            .unwrap_or(1)
            .to_string()
            .len();
        let cols = usize::from(area.width.saturating_sub(2).min(64).saturating_sub(7));
        let mut labels = Vec::new();
        if let Some(changes) = &self.live_git {
            for target in &targets {
                let text = self
                    .live
                    .snapshot
                    .get_line(target.line)
                    .map(|line| line.to_string())
                    .unwrap_or_default();
                let mut label = changes.nav_label(target, &text, width, cols, t, lang);
                // The monochrome cursor adds a column only to the active row.
                if t.tier() == Tier::T0 && labels.len() != i {
                    label.insert(0, ' ');
                }
                labels.push(label);
            }
        }
        // The separator has no logical selection index.
        let i = i + usize::from(i >= labels.len());
        labels.push(if t.tier() == Tier::T0 { "-" } else { "─" }.repeat(cols.min(32)));
        labels.push(lang.tr("Outline", "Структура").into());
        labels.push(lang.tr("Go to line", "К строке").into());
        let rows = labels
            .iter()
            .enumerate()
            .map(|(index, label)| ListRow {
                label,
                active: index == i,
            })
            .collect();
        let spec = ModalSpec {
            kind: ModalKind::List,
            title: lang.tr("Changes", "Изменения"),
            blocks: vec![ModalBlock::ListRows(rows)],
            buttons: vec![],
            focused_button: 0,
            max_width: 64,
            max_height: 24,
            hint_entries: vec![],
        };
        let height = usize::from(Modal::measure(area, &spec, t).body.height);
        Modal::paint_scrolled(
            area,
            &spec,
            i.saturating_sub(height.saturating_sub(1)),
            t,
            buf,
        );
    }
}
