#![deny(unsafe_code)]
use crate::commands::tree::tui::ui::editor_chrome::change_lane::ChangeProvider;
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
    md_encoding: EncodingInfo,
    md_eol: Eol,
    md_trailing_eol: &'static str,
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

    fn open(
        path: PathBuf,
        origin: Origin,
        pos: Option<EditorPosition>,
        app: &WorkspaceApp,
        markdown: bool,
    ) -> Result<Self> {
        let dir = parent(&path)?;
        let lang = app.lang;
        let (mut editor, snapshot, md_encoding, md_eol, md_trailing_eol) = if !markdown {
            regular(&fs::symlink_metadata(&path)?)?;
            let file = options().read(true).open(&path)?;
            let stamp = regular(&file.metadata()?)?;
            let (editor, raw) =
                SourceEditor::open_with_bytes(file, stamp.0, &path, lang, app.editor_prefs)?;
            history::opened(app.history_sink.as_ref(), &path, raw.into());
            (
                Source(Box::new(editor)),
                Some(stamp),
                encoding::decode_bytes(&[]).1,
                Eol::Lf,
                "",
            )
        } else {
            let (snapshot, (text, info, eol, trailing)) =
                history::open_markdown(&path, app.history_sink.as_ref())?;
            let config =
                MarkdownEditorConfig::document(path.display().to_string(), lang).with_base_dir(dir);
            let mut editor = MarkdownEditor::with_config(&text, config);
            editor.file_session = true;
            editor.set_reading_locked(info.roundtrip_lossy);
            editor.column_width = app.editor_prefs.column_width;
            (Markdown(Box::new(editor)), snapshot, info, eol, trailing)
        };
        let p = &app.editor_prefs.page;
        match (&mut editor, &app.layout) {
            (Markdown(e), Some(l)) => e.set_page_with_layout(p, Some(&path), l),
            (Markdown(e), None) => e.set_page(p, Some(&path), None),
            (Source(e), Some(l)) => e.set_page_in(p, &path, l),
            (Source(e), None) => e.set_page(p, Some(&path), None),
        }
        let (prefs, spec) = editor.geometry(&app.theme);
        let mut shell = editor.contribute(|c| EditorShell::new(lang, prefs, spec, c, &app.actions));
        if let Some(pos) = pos {
            editor.restore_position(pos);
        }
        let info = match &editor {
            Source(e) => e.document().encoding(),
            Markdown(_) => md_encoding,
        };
        let notice = if info.roundtrip_lossy {
            encode_notice(
                EncodeError::LossyRoundtrip {
                    encoding: info.encoding.name(),
                },
                lang,
            )
        } else {
            String::new()
        };
        shell.set_notice(notice);
        let mut session = Self {
            editor,
            path,
            origin,
            snapshot,
            md_encoding,
            md_eol,
            md_trailing_eol,
            zen: None,
            shell,
            cached_stats: None,
            #[cfg(test)]
            test_paths: None,
            prompt: None,
            buttons: Default::default(),
        };
        session.refresh_git_changes();
        Ok(session)
    }
    pub(crate) fn refresh_git_changes(&mut self) {
        use crate::commands::tree::tui::settings::page_prefs::AmbiguousWidth;
        let wide = self.shell.prefs.shell.ambiguous_width == AmbiguousWidth::Wide;
        let changes: Option<std::sync::Arc<dyn ChangeProvider>> =
            git_changes::LiveGitChanges::load(&self.path, wide)
                .map(|c| std::sync::Arc::new(c) as _);
        match &mut self.editor {
            Markdown(e) => e.set_live_changes(changes),
            Source(e) => e.live_changes = changes,
        }
    }
    fn save(&mut self, busy: bool, sink: &dyn HistorySink, lang: UiLang) -> Result<()> {
        ensure!(!busy, "Worktree operation in progress; save refused");
        let bytes = match &self.editor {
            Source(e) => e.to_bytes(),
            Markdown(_) if self.md_encoding.roundtrip_lossy => Err(EncodeError::LossyRoundtrip {
                encoding: self.md_encoding.encoding.name(),
            }),
            Markdown(e) => {
                let mut text = e.value();
                text.push_str(self.md_trailing_eol);
                encoding::encode_text(&text, self.md_encoding, self.md_eol)
            }
        }
        .map_err(|err| anyhow::anyhow!(encode_notice(err, lang)))?;
        let bytes: std::sync::Arc<[u8]> = bytes.into();
        let mut temp = tempfile::NamedTempFile::new_in(parent(&self.path)?)?;
        temp.write_all(&bytes)?;
        temp.flush()?;
        temp.as_file().sync_all()?;
        if let Some(stamp) = self.snapshot {
            let m = fs::symlink_metadata(&self.path)?;
            if regular(&m)? != stamp {
                history::conflict(sink, &self.path);
                anyhow::bail!("File changed externally; save refused");
            }
            temp.as_file().set_permissions(m.permissions())?;
            temp.persist(&self.path)?;
        } else {
            temp.persist_noclobber(&self.path)?;
        }
        history::saved(sink, &self.path, bytes);
        self.snapshot = Some(regular(&fs::symlink_metadata(&self.path)?)?);
        match &mut self.editor {
            Markdown(e) => e.mark_saved(),
            Source(e) => e.mark_saved(),
        }
        self.refresh_git_changes();
        Ok(())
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
        match self.file_edit.as_ref().map(|s| &s.editor) {
            Some(Source(e)) => e.has_pending_syntax(),
            Some(Markdown(e)) => e.has_pending_syntax(),
            None => false,
        }
    }

    pub(super) fn poll_syntax(&mut self) -> bool {
        match self.file_edit.as_mut().map(|s| &mut s.editor) {
            Some(Source(e)) => e.poll_syntax(),
            Some(Markdown(e)) => {
                use std::time::{Duration, Instant};
                e.poll_syntax() | e.revalidate_images_due(Instant::now(), Duration::from_secs(2))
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
                if push && let Some(old) = &self.file_edit {
                    self.editor_nav.push(old.location());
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
        self.jump_editor(Outcome::NavigateBack)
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
                Outcome::NavigateBack => nav.pop_back_raw(),
                Outcome::NavigateForward => nav.pop_forward_raw(),
                Outcome::NavigateLastEdit => edits.step_back(&current),
                _ => unreachable!(),
            };
            let Some(loc) = target else {
                break false;
            };
            if loc.path == current.path {
                self.file_edit
                    .as_mut()
                    .unwrap()
                    .editor
                    .restore_position(loc.position);
            } else if fs::symlink_metadata(&loc.path)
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
            } else {
                let md = markdown(&loc.path);
                if !self.install_editor(origin, loc.path, Some(loc.position), md, false) {
                    return false;
                }
            }
            match direction {
                Outcome::NavigateBack => nav.push_forward_raw(current),
                Outcome::NavigateForward => nav.push_back_raw(current),
                _ => {
                    self.edit_locations = edits;
                    nav.push(current);
                }
            }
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
        s.shell.notice = None;
        let action = if s.prompt.is_none() && !s.editor.inner() {
            s.shell.handle(e)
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
        if let Some(position) = s.editor.take_nav_checkpoint() {
            self.editor_nav.push(NavLocation {
                path: s.path.clone(),
                position,
            });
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
        self.editor_nav.push(s.location());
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
        let Some(s) = &mut self.file_edit else { return };
        let t = &self.theme;
        let area = area.intersection(buf.area);
        if area.is_empty() {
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
        s.draw_shell(area, buf, t, self.lang, &self.user_keymap, &self.actions);
        if let Some(i) = s.prompt {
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
