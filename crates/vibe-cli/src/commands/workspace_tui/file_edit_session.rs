#![deny(unsafe_code)]
mod blame_popup;
pub(super) mod blame_view;
mod io;
mod live_map;
mod navigation;
pub(super) mod reload;
pub(crate) mod review_bases;
mod review_checkboxes;
pub(crate) mod review_ops;
mod review_popup;
mod review_reject;
mod review_view;
#[cfg(test)]
mod w3_review_tests;
#[cfg(test)]
mod w4_review_view_tests;
#[cfg(test)]
mod w5_blame_tests;
#[cfg(test)]
mod w6_release_perf_gate;
use crate::commands::tree::tui::ui::editor_chrome::change_lane::ChangeProvider;
use reload::{ExternalCheckOutcome, ReloadTrigger};
use std::{sync::Arc, time::Instant};
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL");
use super::file_edit_prompt::{self, encode_notice};
use super::source_editor::{SourceEditor, SourceEditorOutcome as Outcome};
use super::{files_bridge::Origin, *};
#[cfg(not(test))]
use crate::commands::tree::tui::settings::ui_prefs::{EDITOR_MINIMAP_VISIBLE, set_editor_pref_key};
use crate::commands::tree::tui::ui::{
    MarkdownEditor, MarkdownEditorConfig,
    editor::{EditorPosition, EncodeError, EncodingInfo, Eol, NavLocation, encoding},
    editor_chrome::stats_modal::DocumentStats,
};
mod git_changes;
#[cfg(test)]
mod git_changes_tests;
pub(super) mod history;
mod markdown_keys;
mod word;
use crate::commands::tree::tui::ui::editor_chrome::shell::{EditorShell, FileEditAction as A};
mod zen;
use SessionEditor::*;
use anyhow::ensure;
pub(super) enum SessionEditor {
    Markdown(Box<MarkdownEditor>),
    Source(Box<SourceEditor>),
}

use ratatui_crossterm::crossterm::event::KeyCode as K;
use std::{fs, io::Write, time::SystemTime};

use super::files_bridge::{options, regular};
pub(super) use super::files_bridge::{parent, write_printwd_file};
pub(super) struct FileEditSession {
    pub(super) editor: SessionEditor,
    pub(super) path: PathBuf,
    origin: Origin,
    snapshot: Option<(u64, SystemTime)>,
    pub(super) live_git: Option<Arc<git_changes::LiveGitChanges>>,
    live: live_map::LiveLineMap,
    review_view: review_view::ReviewViewState,
    anchors: crate::commands::tree::tui::ui::editor::anchors::AnchorRegistry,
    blame: blame_view::Canvas,
    review_anchor: usize,
    review_settings: Option<PathBuf>,
    review: Option<review_popup::Popup>,
    compare: Option<file_manager::PairViewer>,
    jump_from: Option<EditorPosition>,
    goto_pick: Option<usize>,
    goto_changes: Option<bool>,
    saved_raw: Option<Arc<[u8]>>,
    saved_sha256: Option<[u8; 32]>,
    pub(super) before_external_raw: Option<Arc<[u8]>>,
    last_external_poll: Instant,
    external_conflict: Option<reload::ExternalConflictState>,
    external_error: Option<String>,
    compare_request: Option<reload::ExternalCompare>,
    reload_prefs: EditorPrefs,
    md_encoding: EncodingInfo,
    md_eol: Eol,
    prompt: Option<usize>,
    buttons: [Rect; 3],
    zen: Option<zen::EditorZenState>,
    shell: EditorShell,
    cached_stats: Option<(u64, DocumentStats)>,
    #[cfg(test)]
    test_paths: Option<crate::commands::prefs::LayerPaths>,
}
impl FileEditSession {
    pub(super) fn search_paths(&self, lang: UiLang) -> std::collections::HashMap<String, String> {
        self.shell.ribbon.paths(lang)
    }

    pub(crate) fn refresh_git_changes(&mut self) {
        use crate::commands::tree::tui::settings::page_prefs::AmbiguousWidth;
        let wide = self.shell.prefs.shell.ambiguous_width == AmbiguousWidth::Wide;
        self.goto_pick = None;
        self.live_git = git_changes::LiveGitChanges::load(&self.path, wide).map(Arc::new);
        self.reset_map();
        self.publish_changes();
    }
    fn publish_changes(&mut self) {
        let changes = self.live_git.clone().map(|c| c as Arc<dyn ChangeProvider>);
        match &mut self.editor {
            Markdown(e) => e.set_live_changes(changes),
            Source(e) => e.live_changes = changes,
        }
    }
    fn input(&mut self, e: &Event, theme: &Theme, map: &vibe_actions::Keymap) -> Outcome {
        use Outcome::*;
        if self.prompt.is_some() {
            return match file_edit_prompt::handle_prompt(&mut self.prompt, &self.buttons, e) {
                Some(0) => Save,
                Some(1) => Cancel,
                _ => Keep,
            };
        }
        self.editor.input(e, theme, map)
    }
    fn location(&self) -> NavLocation {
        NavLocation {
            path: self.path.clone(),
            position: match &self.editor {
                Source(e) => e.position(),
                Markdown(e) => e.position(),
            },
        }
    }
}
impl WorkspaceApp {
    pub(super) fn has_pending_syntax(&self) -> bool {
        match self
            .file_edit
            .as_ref()
            .map(|s| s.review_view.original_editor.as_ref().unwrap_or(&s.editor))
        {
            Some(Source(e)) => e.has_pending_syntax(),
            Some(Markdown(e)) => e.has_pending_syntax(),
            None => false,
        }
    }

    pub(super) fn poll_syntax(&mut self) -> bool {
        self.sync_blame()
            | self.poll_external_editor()
            | match self.file_edit.as_mut().map(|s| {
                s.review_view
                    .original_editor
                    .as_mut()
                    .unwrap_or(&mut s.editor)
            }) {
                Some(Source(e)) => e.poll_syntax(),
                Some(Markdown(e)) => {
                    use std::time::{Duration, Instant};
                    e.poll_syntax()
                        | e.revalidate_images_due(Instant::now(), Duration::from_secs(2))
                }
                None => false,
            }
    }

    pub(super) fn file_edit_open(&self) -> bool {
        self.file_edit.is_some()
    }
    #[cfg(test)]
    fn file_edit_is_dirty(&self) -> bool {
        self.file_edit.as_ref().is_some_and(|s| s.editor.is_dirty())
    }
    pub(super) fn install_editor(
        &mut self,
        origin: Origin,
        path: PathBuf,
        pos: Option<EditorPosition>,
        md: bool,
        push: bool,
    ) -> bool {
        if let Some(s) = &mut self.file_edit
            && s.editor.is_dirty()
        {
            s.shell
                .set_notice("Save or discard changes before navigating");
            return false;
        }
        match FileEditSession::open(path, origin, pos, self, md) {
            Ok(s) => {
                if let Some(old) = &mut self.file_edit {
                    if push {
                        old.push_nav(&mut self.editor_nav, old.location().position);
                    }
                    old.detach(&mut self.editor_nav);
                }
                self.file_edit = Some(s);
                true
            }
            Err(e) => {
                let widget = match origin {
                    Origin::Files => &mut self.files,
                    Origin::Embedded => &mut self.embedded_files,
                };
                widget.status = e.to_string();
                if let Some(s) = &mut self.file_edit {
                    s.shell.set_notice(e.to_string());
                }
                false
            }
        }
    }
    pub(super) fn navigate_editor_back(&mut self) -> bool {
        self.back_to_pane() || self.jump_editor(Outcome::NavigateBack)
    }
    pub(super) fn navigate_editor_forward(&mut self) -> bool {
        self.jump_editor(Outcome::NavigateForward)
    }
    fn navigate_last_edit(&mut self) -> bool {
        self.jump_editor(Outcome::NavigateLastEdit)
    }
    fn jump_editor(&mut self, direction: Outcome) -> bool {
        let Some(s) = &self.file_edit else {
            return false;
        };
        let (current, origin) = (s.location(), s.origin);
        let mut nav = self.editor_nav.clone();
        let mut edits = self.edit_locations.clone();
        let mut skipped = Vec::new();
        // Stage cursor changes until the destination opens. Only confirmed deletions survive failure.
        let moved = loop {
            let target = match direction {
                Outcome::NavigateBack => nav.peek(true),
                Outcome::NavigateForward => nav.peek(false),
                Outcome::NavigateLastEdit => edits.step_back(&current),
                _ => unreachable!(),
            };
            let Some(loc) = target else {
                break false;
            };
            if loc.path != current.path
                && fs::symlink_metadata(&loc.path)
                    .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
            {
                if direction == Outcome::NavigateLastEdit {
                    edits.remove_path(&loc.path);
                    self.edit_locations.remove_path(&loc.path);
                } else {
                    nav.remove_path(&loc.path);
                    self.editor_nav.remove_path(&loc.path);
                }
                skipped.push(
                    loc.path
                        .file_name()
                        .unwrap_or(loc.path.as_os_str())
                        .to_string_lossy()
                        .into_owned(),
                );
                continue;
            }
            let s = self.file_edit.as_mut().unwrap();
            let mut here = s.anchored(current.clone());
            if loc.path != current.path {
                s.detach(&mut nav);
                here.anchor_id = None;
                if !self.install_editor(origin, loc.path.clone(), None, markdown(&loc.path), false)
                {
                    return false;
                }
            }
            let s = self.file_edit.as_mut().unwrap();
            let pos = if direction == Outcome::NavigateLastEdit {
                self.edit_locations = edits;
                nav.push_anchored(here.location, here.anchor_id, here.fingerprint);
                loc.position
            } else {
                s.resolve_jump(
                    &mut nav,
                    here,
                    direction == Outcome::NavigateBack,
                    self.lang,
                )
            };
            s.editor.restore_position(pos);
            nav.retain_live(&mut s.anchors);
            self.editor_nav = nav;
            break true;
        };
        if !skipped.is_empty() {
            let notice = &mut self
                .file_edit
                .as_mut()
                .unwrap()
                .shell
                .notice
                .get_or_insert_with(String::new);
            if !notice.is_empty() {
                notice.push_str("; ");
            }
            notice.push_str(
                self.lang
                    .tr("Skipped missing files: ", "Пропущены отсутствующие файлы: "),
            );
            notice.push_str(&skipped.join(", "));
        }
        moved
    }
    pub(super) fn edit_event(&mut self, e: &Event, busy: bool) {
        let Some(s) = self.file_edit.as_mut() else {
            return;
        };
        if matches!(e, Event::FocusGained) {
            self.on_focus_gained();
            return;
        }
        if let Some(view) = &mut s.compare {
            match e {
                Event::Key(k) if view.handle_key(*k) => s.compare = None,
                Event::Mouse(m) => {
                    view.mouse(*m);
                }
                _ => {}
            }
            return;
        }
        if s.handle_external(e, self.history_sink.as_ref(), self.lang) {
            if let Some(req) = self.take_external_compare() {
                let side = |name: &str, bytes| file_manager::DiffSideSpec::Snapshot {
                    label: format!(
                        "{} · {}",
                        req.path.file_name().unwrap_or_default().to_string_lossy(),
                        name
                    ),
                    bytes,
                };
                self.file_edit.as_mut().unwrap().compare =
                    Some(file_manager::PairViewer::start_pair(
                        side(self.lang.tr("Disk", "Диск"), req.disk),
                        side(self.lang.tr("Buffer", "Буфер"), req.buffer),
                        Default::default(),
                    ));
            }
            return;
        }
        if s.picker_event(e, self.lang)
            || (!s.original() && s.review_event(e, busy, self.history_sink.as_ref(), self.lang))
        {
            return;
        }
        if s.handle_goto(e, &self.theme, &self.actions.keymap) {
            if let Some(pos) = s.jump_from.take() {
                s.push_nav(&mut self.editor_nav, pos);
            }
            return;
        }
        s.shell.notice = None;
        let action = if s.prompt.is_none() && !s.editor.inner() {
            s.blame_key(e).unwrap_or_else(|| s.shell.handle(e))
        } else {
            A::Pass
        };
        self.apply_edit_action(action, Some(e), busy);
    }
    pub(super) fn invoke_editor_command(&mut self, addr: vibe_actions::ActionAddr) {
        if addr.name() == "all.commands" {
            self.open_workspace_search(true);
            return;
        }
        self.apply_edit_action(A::Invoke(addr), None, self.worktree_job_running());
    }
    fn apply_edit_action(&mut self, mut action: A, e: Option<&Event>, busy: bool) {
        let Some(s) = self.file_edit.as_mut() else {
            return;
        };
        if s.external_pending() {
            return;
        }
        let name = match &action {
            A::Invoke(addr) => addr.name(),
            A::Command(id) => *id,
            _ => "",
        };
        let name = name
            .strip_prefix("action://vibe.editor.shell/")
            .unwrap_or(name);
        if name == "blame.toggle" {
            s.blame.enabled = !s.blame.enabled;
            self.sync_blame();
            return;
        }
        if name.starts_with("review.show.") || name.starts_with("review.base.") {
            s.review_command(name, self.lang);
            return;
        }
        if s.original() && name != "tab.review" {
            s.original_action(
                action,
                e,
                &self.theme,
                self.user_keymap.effective_keymap(),
                self.lang,
            );
            return;
        }
        if name.starts_with("review.") || name == "tab.review" {
            s.review_action(name, busy, self.lang);
            return;
        }
        let closing = s.prompt.is_some();
        let before_rev = s.editor.revision();
        if matches!(action, A::OpenSearchActions | A::Key(1)) {
            self.open_workspace_search(matches!(action, A::OpenSearchActions));
            return;
        }
        if let A::Invoke(addr) = &action {
            if let Some(a) = s.shell.command(addr.name()) {
                action = a;
            }
        }
        if let A::Command(id) = action
            && let Some(a) = s.shell.command(id)
        {
            action = a;
        }
        let outcome = if matches!(action, A::Pass) {
            let Some(e) = e else {
                return;
            };
            let remapped;
            let e = if !closing
                && s.editor.inner()
                && let Event::Key(k) = e
                && k.modifiers == ratatui_crossterm::crossterm::event::KeyModifiers::ALT
                && matches!(k.code, K::PageUp | K::PageDown)
            {
                use ratatui_crossterm::crossterm::event::{KeyEvent, KeyModifiers as M};
                remapped = Event::Key(KeyEvent::new(
                    K::F(3),
                    if k.code == K::PageUp {
                        M::SHIFT
                    } else {
                        M::NONE
                    },
                ));
                &remapped
            } else {
                e
            };
            let Some(event) = self.markdown_event(e) else {
                return;
            };
            let Some(s) = self.file_edit.as_mut() else {
                return;
            };
            if let Some(toggle) = s.zen_key(&event) {
                if toggle {
                    self.toggle_editor_zen(std::time::Instant::now());
                }
                return;
            }
            s.input(&event, &self.theme, self.user_keymap.effective_keymap())
        } else {
            self.run_shell_action(action)
        };
        let Some(s) = self.file_edit.as_mut() else {
            return;
        };
        if let Markdown(e) = &mut s.editor
            && let Some(r) = e.take_markdown_request()
        {
            s.shell.request(r);
        }
        let (p, spec) = s.editor.geometry(&self.theme);
        s.shell.refresh(p, spec);
        s.poll_map();
        if let Some(position) = s.editor.take_nav_checkpoint().or(s.jump_from.take()) {
            s.push_nav(&mut self.editor_nav, position);
        }
        if s.editor.revision() != before_rev {
            self.edit_locations.record(s.location());
        }
        if s.zen.is_none()
            && let Source(ed) = &s.editor
            && ed.minimap_visible() != self.editor_prefs.minimap_visible
        {
            self.editor_prefs.minimap_visible = ed.minimap_visible();
            #[cfg(not(test))]
            if let Ok(loaded) = crate::commands::prefs::load(&self.root) {
                let _ = set_editor_pref_key(
                    &loaded.paths,
                    EDITOR_MINIMAP_VISIBLE,
                    ed.minimap_visible().into(),
                );
            }
        }

        if let Some(seq) = s.editor.take_osc52_sequence() {
            let mut out = std::io::stdout().lock();
            let _ = out.write_all(seq.as_bytes()).and_then(|_| out.flush());
        }
        match outcome {
            Outcome::ToggleZen => {
                self.toggle_editor_zen(std::time::Instant::now());
                return;
            }
            Outcome::Save => {
                if let Err(err) = s.save(busy, self.history_sink.as_ref(), self.lang) {
                    s.shell.set_notice(err.to_string());
                    return;
                }
                s.shell.set_notice(self.lang.tr("Saved", "Сохранено"));
                self.files.refresh();
                self.embedded_files.refresh();
                if !closing {
                    return;
                }
            }
            Outcome::PromptDiscard => {
                s.prompt = Some(2);
                return;
            }
            Outcome::Keep => return,
            Outcome::NavigateBack => {
                self.navigate_editor_back();
                return;
            }
            Outcome::NavigateForward => {
                self.navigate_editor_forward();
                return;
            }
            Outcome::NavigateLastEdit => {
                self.navigate_last_edit();
                return;
            }
            Outcome::Cancel => {}
        }
        let embedded = matches!(s.origin, Origin::Embedded);
        s.push_nav(&mut self.editor_nav, s.location().position);
        s.detach(&mut self.editor_nav);
        self.file_edit = None;
        if self.active == Screen::Log && self.return_to_previous_frame() {
            self.log.reload_diff();
            return;
        }
        self.active = if embedded {
            Screen::Worktrees
        } else {
            Screen::Files
        };
        self.set_embedded_focus(embedded);
    }
    pub(super) fn draw_edit(&mut self, area: Rect, buf: &mut Buffer) {
        self.poll_external_editor();
        let Some(s) = &mut self.file_edit else { return };
        let t = &self.theme;
        let area = area.intersection(buf.area);
        if area.is_empty() {
            return;
        }
        if let Some(view) = &s.compare {
            view.draw(area, buf, t, &mut Default::default(), self.lang);
            return;
        }
        let area = s.zen_area(
            area,
            buf,
            t,
            self.lang,
            self.editor_prefs,
            self.user_keymap.effective_keymap(),
        );
        if let Some(g) = &s.live_git {
            g.hits.borrow_mut().clear();
        }
        s.draw_review_shell(area, buf, t, self.lang, &self.user_keymap, &self.actions);
        if s.draw_picker(area, buf, t, self.lang) {
            return;
        }
        if s.external_pending() {
            s.draw_external(area, buf, t, self.lang);
        } else if let Some(i) = s.goto_pick {
            s.draw_goto(area, buf, t, self.lang, i);
        } else if s.review.is_some() {
            s.draw_review(area, buf, t, self.lang);
        } else if let Some(i) = s.prompt {
            file_edit_prompt::draw_prompt(area, buf, t, self.lang, &s.path, i, &mut s.buttons);
        }
    }
}
#[cfg(test)]
mod tests;
#[cfg(test)]
#[path = "w6_session_nav_encoding_tests.rs"]
mod w6_session_nav_encoding_tests;

#[cfg(test)]
mod word_shell_tests;

#[cfg(test)]
mod w2_integration_tests;
