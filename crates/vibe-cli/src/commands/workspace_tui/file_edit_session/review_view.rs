#![deny(unsafe_code)]
use super::{
    super::compare_ui::{RevPickerAction, RevPickerModal, RevPickerMode},
    review_bases::{self as bases, ReviewBaseKind as Base},
    *,
};
use crate::commands::tree::tui::ui::{
    editor::{
        CompareBase, EditPolicy, ReviewProjection, ReviewProjectionBuilder, ReviewViewMode as View,
        base_line_number_digits,
    },
    editor_chrome::{
        contribution::{EditorShellContribution, ReviewChrome, review_status_segment},
        sheet,
    },
    markdown_editor::review_overlay::MarkdownReviewOverlay,
    system::modal::*,
};
use vibe_wt::WtEnv;

enum Picker {
    Git(RevPickerMode, RevPickerModal),
    History(Vec<bases::HistoryBaseEntry>, usize),
}
pub(super) struct ReviewViewState {
    pub lang: Option<UiLang>,
    pub view: View,
    pub base_kind: Base,
    pub base_label: String,
    pub base_indexable: bool,
    pub original_editor: Option<SessionEditor>,
    pub projection_rev: u64,
    pub explicit: bool,
    snapshots: [Option<(String, bases::LoadedBase)>; 2],
    default_kind: Base,
    base_lines: usize,
    original_start: EditorPosition,
    picker: Option<Picker>,
    projected: Option<(u64, u16, String, usize)>,
}
impl Default for ReviewViewState {
    fn default() -> Self {
        Self {
            lang: None,
            view: View::Final,
            base_kind: Base::Disk,
            base_label: String::new(),
            base_indexable: false,
            original_editor: None,
            projection_rev: 0,
            explicit: false,
            snapshots: Default::default(),
            default_kind: Base::Disk,
            base_lines: 1,
            original_start: Default::default(),
            picker: None,
            projected: None,
        }
    }
}
fn position(e: &SessionEditor) -> EditorPosition {
    match e {
        Source(s) => s.position(),
        Markdown(m) => m.position(),
    }
}
impl FileEditSession {
    pub(super) fn original(&self) -> bool {
        self.review_view.view == View::Original
    }
    pub(super) fn sync_review_base(&mut self) {
        let l = match &self.editor {
            Source(s) => s.lang,
            Markdown(_) => self.review_view.lang.unwrap_or(UiLang::En),
        };
        let state = &mut self.review_view;
        state.default_kind = if matches!(self.live.base, CompareBase::Head { .. }) {
            Base::Head
        } else {
            Base::Disk
        };
        let kind = if state.explicit {
            state.base_kind.clone()
        } else {
            state.default_kind.clone()
        };
        state.base_kind = state.default_kind.clone();
        state.base_indexable = state.base_kind == Base::Head;
        state.base_label = if state.base_indexable {
            "HEAD"
        } else {
            l.tr("Disk", "Сохранённое")
        }
        .into();
        state.base_lines = self.live.base_text.bytes().filter(|&b| b == b'\n').count() + 1;
        state.projection_rev += 1;
        if state.explicit {
            if let Err(err) = self.select_base(kind, l) {
                self.review_view.explicit = false;
                self.shell.set_notice(err.to_string());
            }
        } else if self.original() {
            let _ = self.show_view(View::Original, l);
        }
    }
    pub(super) fn select_base(&mut self, kind: Base, l: UiLang) -> Result<()> {
        let mut b = if matches!(kind, Base::Head | Base::Index) {
            bases::git_snapshot(
                &self.path,
                &kind,
                l,
                &mut self.review_view.snapshots[usize::from(kind == Base::Index)],
            )?
        } else {
            bases::load_base(
                &self.path,
                &kind,
                self.saved_raw.as_deref(),
                self.before_external_raw.as_deref(),
                &WtEnv::from_process(),
                l,
            )?
        };
        let mut tail = "";
        if matches!(self.editor, Markdown(_)) {
            let (text, _, _, end) = file_edit_prompt::read_markdown(b.text.as_bytes())?;
            b.text = text.into();
            tail = end;
        }
        let view = self.review_view.view;
        if self.original() {
            self.show_view(View::Final, l)?;
        }
        self.poll_map();
        let state = &mut self.review_view;
        state.explicit = true;
        state.base_label = match &kind {
            Base::Revision(spec) => format!("{} {spec}", l.tr("Revision", "Ревизия")),
            Base::Branch(name) => format!("{} {name}", l.tr("Branch", "Ветка")),
            _ => b.label,
        };
        state.base_kind = kind;
        state.base_indexable = b.indexable;
        state.base_lines = b.text.bytes().filter(|&b| b == b'\n').count() + 1;
        self.live.switch(b.base, b.text, tail);
        if self.live.latest.is_some() {
            self.publish_map();
        } else {
            self.refresh_line_map_now();
        }
        self.show_view(view, l)
    }
    fn show_view(&mut self, view: View, l: UiLang) -> Result<()> {
        self.poll_map();
        if self.live.latest.is_none()
            || ((self.original() || view == View::Original) && self.map_ready().is_err())
        {
            self.refresh_line_map_now();
        }
        let map = self.live.latest.as_ref().unwrap();
        let state = &mut self.review_view;
        if state.view == View::Review && view != View::Review {
            match &mut self.editor {
                Source(s) => ReviewProjection::default().install(&mut s.widget),
                Markdown(m) => m.set_review_overlay(Default::default()),
            }
        }
        if let Some(old) = state.original_editor.take() {
            let mut p = position(&old);
            if p != state.original_start && self.editor.selected().is_none() {
                p.line = map.old_to_new_nearest(p.line);
                p.scroll_top = map.old_to_new_nearest(p.scroll_top);
                self.editor.restore_position(p);
            }
        }
        if view == View::Original {
            let mut p = position(&self.editor);
            let raw = format!(
                "{}{}",
                self.live.base_text,
                if matches!(self.editor, Markdown(_)) {
                    self.live.base_tail
                } else {
                    ""
                }
            );
            state.view = View::Final;
            let (mut original, _, _, _) = reload::decode(
                &self.path,
                raw.as_bytes(),
                matches!(self.editor, Markdown(_)),
                l,
                self.reload_prefs,
            )?;
            match (&mut original, &self.editor) {
                (Source(o), Source(s)) => {
                    o.set_page(&s.widget.page().prefs, Some(&self.path), None);
                    o.widget.set_edit_policy(EditPolicy::ReadOnly);
                    o.minimap_visible = s.minimap_visible;
                    o.minimap_width = s.minimap_width;
                    o.show_line_numbers = s.show_line_numbers();
                    o.live_changes = s.live_changes.as_ref().map(|_| {
                        Arc::new(super::blame_view::OriginalLane) as Arc<dyn ChangeProvider>
                    });
                    p.scroll_top = ReviewProjection::top(&s.widget);
                }
                (Markdown(o), Markdown(m)) => {
                    o.set_page(&m.page_prefs(), Some(&self.path), None);
                    o.column_width = m.column_width;
                    o.width_mode = m.width_mode;
                    o.set_live_changes(self.live_git.as_ref().map(|_| {
                        Arc::new(super::blame_view::OriginalLane) as Arc<dyn ChangeProvider>
                    }));
                }
                _ => unreachable!(),
            }
            p.line = map.new_to_old_nearest(p.line);
            p.scroll_top = map.new_to_old_nearest(p.scroll_top);
            original.restore_position(p);
            state.original_start = position(&original);
            state.original_editor = Some(original);
        }
        state.view = view;
        state.projection_rev += 1;
        state.projected = None;
        self.cached_stats = None;
        self.shell.notice = None;
        Ok(())
    }
    pub(super) fn original_action(
        &mut self,
        a: A,
        event: Option<&Event>,
        t: &Theme,
        map: &vibe_actions::Keymap,
        l: UiLang,
    ) {
        if matches!(a, A::Pass)
            && let Some(Event::Key(k)) = event
        {
            match k.code {
                K::Esc | K::Enter | K::F(10) => self.review_command("review.show.final", l),
                K::Up
                | K::Down
                | K::Left
                | K::Right
                | K::PageDown
                | K::PageUp
                | K::Home
                | K::End
                    if k.modifiers.is_empty() =>
                {
                    self.review_view.original_editor.as_mut().unwrap().input(
                        &Event::Key(*k),
                        t,
                        map,
                    );
                }
                _ => {}
            }
        }
    }
    pub(super) fn review_command(&mut self, name: &str, l: UiLang) {
        let result = (|| match name {
            "review.show.final" => self.show_view(View::Final, l),
            "review.show.review" => self.show_view(View::Review, l),
            "review.show.original" => self.show_view(View::Original, l),
            "review.base.head" => self.select_base(Base::Head, l),
            "review.base.index" => self.select_base(Base::Index, l),
            "review.base.disk" => self.select_base(Base::Disk, l),
            "review.base.branch" | "review.base.revision" => {
                let mode = if name.ends_with("branch") {
                    RevPickerMode::Branch
                } else {
                    RevPickerMode::Revision
                };
                self.review_view.picker = Some(Picker::Git(
                    mode,
                    RevPickerModal::start(bases::location(&self.path)?.0, mode),
                ));
                Ok(())
            }
            "review.base.history" => {
                let rows = bases::list_history_bases(&self.path, &WtEnv::from_process());
                ensure!(
                    !rows.is_empty(),
                    "{}",
                    l.tr("No history", "Нет записей истории")
                );
                self.review_view.picker = Some(Picker::History(rows, 0));
                Ok(())
            }
            _ => anyhow::bail!("Unknown command"),
        })();
        if let Err(e) = result {
            self.shell.set_notice(e.to_string());
        }
    }
    pub(super) fn poll_picker(&mut self, l: UiLang) -> bool {
        let Some(Picker::Git(mode, p)) = &mut self.review_view.picker else {
            return false;
        };
        let busy = p.busy();
        if let RevPickerAction::Selected { label, .. } = p.poll() {
            let kind = if *mode == RevPickerMode::Branch {
                Base::Branch(label)
            } else {
                Base::Revision(label)
            };
            self.finish_picker(kind, l);
            return true;
        }
        busy != p.busy()
    }
    fn finish_picker(&mut self, base: Base, l: UiLang) {
        self.review_view.picker = None;
        if let Err(e) = self.select_base(base, l) {
            self.shell.set_notice(e.to_string());
        }
    }
    pub(super) fn picker_event(&mut self, e: &Event, l: UiLang) -> bool {
        let Some(p) = &mut self.review_view.picker else {
            return false;
        };
        match (p, e) {
            (_, Event::Key(k)) if k.code == K::Esc => self.review_view.picker = None,
            (Picker::Git(_, p), Event::Key(k)) => {
                p.handle_key(*k);
            }
            (Picker::Git(_, p), Event::Mouse(m)) => p.handle_mouse(*m),
            (Picker::History(rows, i), Event::Key(k)) => match k.code {
                K::Up => *i = i.saturating_sub(1),
                K::Down => *i = (*i + 1).min(rows.len() - 1),
                K::Enter => {
                    let id = rows[*i].id;
                    self.finish_picker(Base::LocalHistory(id), l)
                }
                _ => {}
            },
            _ => {}
        }
        true
    }
    pub(super) fn draw_picker(&self, a: Rect, b: &mut Buffer, t: &Theme, l: UiLang) -> bool {
        match &self.review_view.picker {
            None => return false,
            Some(Picker::Git(_, p)) => p.draw(a, t, l, b),
            Some(Picker::History(rows, i)) => {
                let n = usize::from(a.height.saturating_sub(8).clamp(1, 12));
                let start = (i + 1).saturating_sub(n);
                Modal::paint(
                    a,
                    &ModalSpec {
                        kind: ModalKind::List,
                        title: l.tr("Local history", "Запись истории"),
                        blocks: vec![ModalBlock::ListRows(
                            rows.iter()
                                .enumerate()
                                .skip(start)
                                .take(n)
                                .map(|(j, r)| ListRow {
                                    label: &r.label,
                                    active: *i == j,
                                })
                                .collect(),
                        )],
                        buttons: vec![],
                        focused_button: 0,
                        max_width: 76,
                        max_height: 24,
                        hint_entries: vec![],
                    },
                    t,
                    b,
                );
            }
        }
        true
    }
    pub(super) fn draw_review_shell(
        &mut self,
        mut area: Rect,
        b: &mut Buffer,
        t: &Theme,
        l: UiLang,
        user: &actions_catalog::user_keymap::UserKeymapState,
        bundle: &actions_catalog::WorkspaceActionBundle,
    ) {
        let s = &mut self.review_view;
        let digits = base_line_number_digits(s.base_lines, self.editor.document().len_lines());
        let label = match s.view {
            View::Final => l.tr("Final", "Итог"),
            View::Review => l.tr("Review", "Правки"),
            View::Original => l.tr("Original", "Как было"),
        };
        let segment = review_status_segment(
            label,
            if s.view == View::Final && s.base_kind == s.default_kind {
                ""
            } else {
                &s.base_label
            },
            s.view == View::Final,
            l,
        );
        // Only the synchronous paint uses the base editor. Session input, disk checks and undo always own the live document.
        if let Some(o) = &mut s.original_editor {
            std::mem::swap(o, &mut self.editor);
            if area.height > 4 {
                let line = l.tr(
                    "Original — read-only · Switch to Final",
                    "Как было — только чтение · Перейти в Итог",
                );
                b.set_stringn(
                    area.x,
                    area.y,
                    line,
                    area.width as usize,
                    t.ribbon_active_tab_style(),
                );
                area.y += 1;
                area.height -= 1;
            }
        }
        let chrome = ReviewChrome {
            digits,
            segment,
            blame: if self.blame_visible() { 20 } else { 0 },
            ..Default::default()
        };
        match &mut self.editor {
            Source(e) => e.review_chrome = chrome,
            Markdown(e) => e.set_review_chrome(chrome),
        }
        self.draw_shell(area, b, t, l, user, bundle);
        if let Some(o) = &mut self.review_view.original_editor {
            std::mem::swap(o, &mut self.editor);
        }
    }
    pub(super) fn project_view(&mut self, pane: Rect, t: &Theme) {
        if self.review_view.view != View::Review {
            return;
        }
        let Some(map) = &self.live.latest else {
            if self.review_view.projected.take().is_some() {
                match &mut self.editor {
                    Source(s) => ReviewProjection::default().install(&mut s.widget),
                    Markdown(m) => m.set_review_overlay(Default::default()),
                }
            }
            return;
        };
        let (width, cache) = match &self.editor {
            Source(s) => {
                let (_, mut spec) = self.editor.geometry(t);
                spec.pad_left = if pane.width <= 68 { 2 } else { 4 };
                let width =
                    sheet::plan_with_panels(pane, spec, s.left_lanes(), &Default::default())
                        .text
                        .width;
                (
                    width,
                    (s.syntax.cached_version() == Some(s.document().version()))
                        .then(|| s.syntax.cache_view()),
                )
            }
            Markdown(_) => (pane.width, None),
        };
        let key = (
            self.review_view.projection_rev,
            width,
            format!("{}{:?}{:?}", t.palette_name(), t.tier(), t.syntax_theme()),
            cache.as_ref().map_or(0, |v| Arc::as_ptr(v) as usize),
        );
        if self.review_view.projected.as_ref() == Some(&key) {
            return;
        }
        self.review_view.projected = Some(key);
        let text = self.live.snapshot.to_string();
        let old = &self.live.base_text;
        match &mut self.editor {
            Source(s) => {
                let runs = |i| {
                    cache
                        .as_ref()
                        .map(|v| v.runs(i).iter().map(|r| r.local_chars.clone()).collect())
                        .unwrap_or_default()
                };
                ReviewProjectionBuilder::new(map, old, &text, View::Review, t, width.max(1))
                    .with_syntax_runs(&|_| Vec::new(), &runs)
                    .build()
                    .install(&mut s.widget);
            }
            Markdown(m) => {
                let mut overlay = MarkdownReviewOverlay::from_line_map(map, old, &text);
                overlay.revision = self.review_view.projection_rev;
                m.set_review_overlay(overlay);
            }
        }
    }
}
