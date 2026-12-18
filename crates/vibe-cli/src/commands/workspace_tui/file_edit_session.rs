#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL");
use super::file_edit_prompt::{self, encode_notice};
use super::source_editor::{SourceEditor, SourceEditorOutcome as Outcome};
use super::{files_bridge::Origin, *};
#[cfg(not(test))]
use crate::commands::tree::tui::settings::ui_prefs::{EDITOR_MINIMAP_VISIBLE, set_editor_pref_key};
use crate::commands::tree::tui::ui::{
    MarkdownEditor, MarkdownEditorConfig,
    editor::{EditorPosition, EncodeError, EncodingInfo, Eol, NavLocation, encoding},
};
pub(super) mod history;
mod markdown_keys;
use SessionEditor::*;
use anyhow::ensure;
pub(super) enum SessionEditor {
    Markdown(Box<MarkdownEditor>),
    Source(Box<SourceEditor>),
}

#[cfg(test)]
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
    notice: String,
}
impl FileEditSession {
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
            editor.set_reading_locked(info.roundtrip_lossy);
            editor.width_mode = crate::commands::tree::tui::ui::EditorWidthMode::FitToScreen;
            (Markdown(Box::new(editor)), snapshot, info, eol, trailing)
        };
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
        Ok(Self {
            editor,
            path,
            origin,
            snapshot,
            md_encoding,
            md_eol,
            md_trailing_eol,
            notice,
            prompt: None,
            buttons: Default::default(),
        })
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
            s.notice = "Save or discard changes before navigating".into();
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
                    s.notice = e.to_string();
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
            let notice = &mut self.file_edit.as_mut().unwrap().notice;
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
        let Some(event) = self.markdown_event(e) else {
            return;
        };
        let Some(s) = self.file_edit.as_mut() else {
            return;
        };
        let closing = s.prompt.is_some();
        let before_rev = s.editor.revision();
        let outcome = s.input(&event, &self.theme, self.user_keymap.effective_keymap());
        if let Some(position) = s.editor.take_nav_checkpoint() {
            self.editor_nav.push(NavLocation {
                path: s.path.clone(),
                position,
            });
        }
        if s.editor.revision() != before_rev {
            self.edit_locations.record(s.location());
        }
        if let Source(ed) = &s.editor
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
            Outcome::Save => {
                if let Err(err) = s.save(busy, self.history_sink.as_ref(), self.lang) {
                    s.notice = err.to_string();
                    return;
                }
                s.notice.clear();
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
        match &mut s.editor {
            Source(e) => {
                e.set_lang(self.lang);
                let (user, d) = (&self.user_keymap, &self.actions.keymap);
                e.render_live(area, buf, t, &|n, k| {
                    actions_catalog::sync::live_label(user, d, "vibe.editor", n, k)
                })
            }
            Markdown(e) => {
                e.render_with_keymap(area, buf, t, Some(self.user_keymap.effective_keymap()))
            }
        }
        if !s.notice.is_empty() && !area.is_empty() {
            buf.set_stringn(area.x, area.y, &s.notice, area.width as usize, t.panel());
        }
        if let Some(i) = s.prompt {
            file_edit_prompt::draw_prompt(area, buf, t, self.lang, &s.path, i, &mut s.buttons);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use file_manager::FileManagerAction as A;
    use ratatui_crossterm::crossterm::event::{KeyEvent, KeyModifiers as M};
    #[test]
    fn polish_01_file_edit_fits_screen_and_bounds_split_header_while_keeping_status_path()
    -> Result<()> {
        for name in [
            "README.md",
            "very_long_filename_exceeding_split_column_width_limit_here.md",
        ] {
            let tmp = tempfile::tempdir()?;
            let root = tmp.path().to_owned();
            let path = root.join(name);
            fs::write(&path, "# Title")?;
            let mut a = WorkspaceApp::new(Screen::Files, None, root.clone(), None, true);
            a.theme = crate::commands::tree::tui::theme::Theme::new(
                crate::commands::tree::tui::theme::PaletteName::MisanthropicDark,
                crate::commands::tree::tui::theme::Tier::T3,
            );
            a.files.visible_probe_requests(&mut a.prober);
            a.files.apply_probe_updates(
                dir_prober::ProbeOwner::FilesLeft,
                dir_prober::Update::Files(vec![(path, false)], false),
            );
            let f4 = Event::Key(KeyEvent::new(K::F(4), M::NONE));
            let _ = shell::handle(&f4, &mut a)?;
            let _ = shell::handle(&f4, &mut a)?;
            let area = Rect::new(0, 0, 100, 16);
            let mut b = Buffer::empty(area);
            a.draw_edit(area, &mut b);
            let row = |y| (0..100).map(|x| b[(x, y)].symbol()).collect::<String>();
            assert_eq!(b[(0, 2)].symbol(), "╔");
            assert_eq!(b[(99, 2)].symbol(), "╗");
            assert_eq!(b[(50, 2)].symbol(), "╦");
            assert!(row(2).starts_with(&format!("╔═ {}", &name[..9])));
            assert_eq!(
                row(2)
                    .split_once('╦')
                    .unwrap()
                    .1
                    .trim_matches(['═', '╗', ' ']),
                "Preview"
            );
            assert!(row(14).contains(root.file_name().unwrap().to_str().unwrap()));
        }
        Ok(())
    }
    #[test]
    fn save_and_close_rechecks_pending_and_existing_targets() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path().to_owned();
        let path = root.join("new.MARKDOWN");
        let mut a = WorkspaceApp::new(Screen::Files, None, root.clone(), None, true);
        let key = |k| Event::Key(KeyEvent::new(k, M::NONE));
        let _ = a.open_editor(Origin::Files, path.clone(), None);
        a.edit_event(&key(K::Char('x')), false);
        a.edit_event(&key(K::Esc), false);
        a.edit_event(&key(K::Char('s')), true);
        assert!(a.file_edit_is_dirty() && !path.exists());
        fs::write(&path, "external")?;
        a.edit_event(&key(K::F(2)), false);
        assert!(a.file_edit_is_dirty());
        assert_eq!(fs::read_to_string(&path)?, "external");
        fs::remove_file(&path)?;
        a.edit_event(&key(K::F(10)), false);
        a.edit_event(&key(K::Char('s')), false);
        assert!(!a.file_edit_open());
        assert_eq!(fs::read_to_string(&path)?, "x");
        fs::write(&path, "\u{feff}one\r\ntwo")?;
        let _ = a.open_editor(Origin::Files, path.clone(), Some(2));
        for k in [K::End, K::Char('!'), K::F(2)] {
            a.edit_event(&key(k), false);
        }
        assert_eq!(fs::read_to_string(&path)?, "\u{feff}one\r\ntwo!");
        fs::write(&path, "changed")?;
        a.edit_event(&key(K::Char('?')), false);
        a.edit_event(&key(K::F(2)), false);
        assert!(a.file_edit_is_dirty());
        assert_eq!(fs::read_to_string(&path)?, "changed");
        #[cfg(unix)]
        {
            let link = root.join("link");
            std::os::unix::fs::symlink(&root, &link)?;
            assert!(write_printwd_file(&link.join("pwd"), &root).is_err());
        }
        Ok(())
    }
    #[test]
    fn f4_on_markdown_opens_builtin_editor_saves_atomically_and_guards_dirty_close() -> Result<()> {
        let (l, r) = (tempfile::tempdir()?, tempfile::tempdir()?);
        let (left, right) = (l.path().to_owned(), r.path().to_owned());
        let path = left.join("notes.md");
        let initial = "# Title\r\nbody\r\n";
        let saved = "# Title!\r\nbody\r\n";
        fs::write(&path, initial)?;
        let mut a = WorkspaceApp::new(Screen::Files, None, left.clone(), None, true);
        a.files =
            FileManagerWidget::new(FileManagerMode::DualPane, left.clone(), Some(right.clone()));
        a.files.visible_probe_requests(&mut a.prober);
        a.files.apply_probe_updates(
            dir_prober::ProbeOwner::FilesLeft,
            dir_prober::Update::Files(vec![(path.clone(), false)], false),
        );
        let key = |k| Event::Key(KeyEvent::new(k, M::NONE));
        let ctrl = |c| Event::Key(KeyEvent::new(K::Char(c), M::CONTROL));
        let f4 = key(K::F(4));
        assert!(matches!(shell::handle(&f4, &mut a)?, Control::Changed));
        assert!(a.file_edit_open());
        let _ = shell::handle(&key(K::Esc), &mut a)?;
        a.files.set_prefer_external_md(true);
        let _ = shell::handle(&f4, &mut a)?;
        assert!(matches!(a.foreground.take(),Some(ForegroundRequest::Editor(p)) if p==path));
        a.files.set_prefer_external_md(false);
        for e in [f4, key(K::End), key(K::Char('!'))] {
            let _ = shell::handle(&e, &mut a)?;
        }
        a.edit_event(&key(K::F(2)), true);
        assert!(a.file_edit_is_dirty());
        assert_eq!(fs::read_to_string(&path)?, initial);
        let _ = shell::handle(&key(K::F(2)), &mut a)?;
        assert!(a.file_edit_open() && !a.file_edit_is_dirty());
        assert_eq!(fs::read_to_string(&path)?, saved);
        let _ = shell::handle(&Event::Paste("line1\r\nline2".into()), &mut a)?;
        for e in [key(K::F(1)), ctrl('p')] {
            let _ = shell::handle(&e, &mut a)?;
            assert!(a.navigation_open());
            let _ = shell::handle(&key(K::Esc), &mut a)?;
        }
        let _ = shell::handle(&key(K::F(10)), &mut a)?;
        assert_eq!(a.file_edit.as_ref().unwrap().prompt, Some(2));
        let _ = shell::handle(&key(K::Enter), &mut a)?;
        assert!(a.file_edit_is_dirty());
        for k in [K::F(10), K::Left, K::Enter] {
            let _ = shell::handle(&key(k), &mut a)?;
        }
        assert!(!a.file_edit_open());
        assert_eq!(fs::read_to_string(&path)?, saved);
        for e in [key(K::F(9)), key(K::Esc), key(K::Tab), ctrl('o')] {
            let _ = shell::handle(&e, &mut a)?;
            assert_eq!(a.active, Screen::Files);
        }
        assert_eq!(a.active_files_cwd(), right);
        assert!(matches!(a.foreground.take(),Some(ForegroundRequest::Subshell(p)) if p==right));
        let out = left.join("pwd");
        write_printwd_file(&out, &a.active_files_cwd())?;
        assert_eq!(fs::read_to_string(&out)?, format!("{}\n", right.display()));
        #[cfg(unix)]
        {
            let link = left.join("link");
            std::os::unix::fs::symlink(&out, &link)?;
            assert!(write_printwd_file(&link, &left).is_err());
        }
        a.active = Screen::Worktrees;
        a.worktree_prefs.right_pane_visible = true;
        a.worktrees.seed_test_checkout(left.clone());
        let area = Rect::new(0, 0, 120, 36);
        shell::draw(area, &mut Buffer::empty(area), &mut a);
        a.set_embedded_focus(true);
        assert!(a.embedded_focused());
        let _ = a.dispatch_file_action_with(Origin::Embedded, Some(A::EditFile(path, None)), false);
        assert!(a.file_edit_open());
        let _ = shell::handle(&key(K::F(10)), &mut a)?;
        assert!(!a.file_edit_open() && a.embedded_focused() && a.active == Screen::Worktrees);
        let new = left.join("new.md");
        for busy in [true, false] {
            if !busy {
                a.purpose = Purpose::SelectWorktree {
                    originating_common: left.join(".git"),
                    selected: None,
                };
            }
            for origin in [Origin::Files, Origin::Embedded] {
                for action in [
                    A::EditFile(new.clone(), None),
                    A::RunExternalEditor(new.clone()),
                ] {
                    let _ = a.dispatch_file_action_with(origin, Some(action), busy);
                    assert!(!a.file_edit_open() && !new.exists() && a.foreground.is_none());
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "w6_session_nav_encoding_tests.rs"]
mod w6_session_nav_encoding_tests;
