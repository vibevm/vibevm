#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL");
use super::source_editor::{SourceEditor, SourceEditorOutcome as Outcome};
use super::{files_bridge::Origin, *};
#[cfg(not(test))]
use crate::commands::tree::tui::settings::ui_prefs::{EDITOR_MINIMAP_VISIBLE, set_editor_pref_key};
use crate::commands::tree::tui::ui::editor::{EditorPosition, NavLocation};
use crate::commands::tree::tui::ui::{
    MarkdownEditor, MarkdownEditorConfig, button::Button, window::Window,
};
use SessionEditor::*;
use anyhow::ensure;
pub(super) enum SessionEditor {
    Markdown(Box<MarkdownEditor>),
    Source(Box<SourceEditor>),
}

use ratatui_crossterm::crossterm::event::{
    KeyCode as K, KeyEventKind, MouseButton, MouseEventKind,
};
use std::{
    fs,
    io::{Read, Write},
    time::SystemTime,
};

use super::files_bridge::{options, regular};
pub(super) use super::files_bridge::{parent, write_printwd_file};
pub(super) struct FileEditSession {
    pub(super) editor: SessionEditor,
    pub(super) path: PathBuf,
    origin: Origin,
    snapshot: Option<(u64, SystemTime)>,
    bom: bool,
    crlf: bool,
    newline: bool,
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
        const CAP: u64 = 2 * 1024 * 1024;
        let dir = parent(&path)?;
        let lang = app.lang;
        if !markdown {
            regular(&fs::symlink_metadata(&path)?)?;
            let file = options().read(true).open(&path)?;
            let stamp = regular(&file.metadata()?)?;
            let mut editor = SourceEditor::open(file, stamp.0, &path, lang, app.editor_prefs)?;
            if let Some(pos) = pos {
                editor.restore_position(pos);
            }
            editor.document().notify_opened(app.history_sink.as_ref());
            return Ok(Self::new(
                Source(Box::new(editor)),
                path,
                origin,
                Some(stamp),
            ));
        }
        let mut text = String::new();
        let snapshot = match fs::symlink_metadata(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            m => {
                regular(&m?)?;
                let file = options().read(true).open(&path)?;
                let stamp = regular(&file.metadata()?)?;
                file.take(CAP + 1).read_to_string(&mut text)?;
                ensure!(text.len() as u64 <= CAP, "File exceeds 2 MiB");
                ensure!(!text.contains('\0'), "Binary file contains NUL");
                Some(stamp)
            }
        };
        let bom = text.starts_with('\u{feff}');
        let crlf = text.contains("\r\n");
        let newline = text.ends_with('\n');
        let text = text
            .strip_prefix('\u{feff}')
            .unwrap_or(&text)
            .replace("\r\n", "\n");
        let config =
            MarkdownEditorConfig::document(path.display().to_string(), lang).with_base_dir(dir);
        let mut editor =
            MarkdownEditor::with_config(text.strip_suffix('\n').unwrap_or(&text), config);
        editor.width_mode = crate::commands::tree::tui::ui::EditorWidthMode::FitToScreen;
        if let Some(n) = pos {
            editor.set_cursor_line(n.line.saturating_add(1));
        }
        let mut session = Self::new(Markdown(Box::new(editor)), path, origin, snapshot);
        session.bom = bom;
        session.crlf = crlf;
        session.newline = newline;
        Ok(session)
    }
    fn new(
        editor: SessionEditor,
        path: PathBuf,
        origin: Origin,
        snapshot: Option<(u64, SystemTime)>,
    ) -> Self {
        Self {
            editor,
            path,
            origin,
            snapshot,
            bom: false,
            crlf: false,
            newline: false,
            prompt: None,
            buttons: Default::default(),
            notice: String::new(),
        }
    }
    fn save(&mut self, busy: bool, sink: &dyn HistorySink) -> Result<()> {
        ensure!(!busy, "Worktree operation in progress; save refused");
        let mut temp = tempfile::NamedTempFile::new_in(parent(&self.path)?)?;
        match &self.editor {
            Source(e) => temp.write_all(&e.to_bytes().map_err(|err| {
                std::io::Error::new(std::io::ErrorKind::InvalidData, err.to_string())
            })?)?,
            Markdown(e) => {
                let mut text = e.value();
                if self.newline {
                    text.push('\n');
                }
                if self.crlf {
                    text = text.replace('\n', "\r\n");
                }
                if self.bom {
                    text.insert(0, '\u{feff}');
                }
                temp.write_all(text.as_bytes())?;
            }
        }
        temp.flush()?;
        temp.as_file().sync_all()?;
        if let Some(stamp) = self.snapshot {
            let m = fs::symlink_metadata(&self.path)?;
            ensure!(
                regular(&m)? == stamp,
                "File changed externally; save refused"
            );
            temp.as_file().set_permissions(m.permissions())?;
            temp.persist(&self.path)?;
        } else {
            temp.persist_noclobber(&self.path)?;
        }
        self.snapshot = Some(regular(&fs::symlink_metadata(&self.path)?)?);
        match &mut self.editor {
            Markdown(e) => e.mark_saved(),
            Source(e) => {
                e.mark_saved();
                e.document().notify_saved(sink);
            }
        }
        Ok(())
    }
    fn input(&mut self, e: &Event) -> Outcome {
        use Outcome::*;
        if let Some(i) = self.prompt {
            let choice = match e {
                Event::Mouse(m) if m.kind == MouseEventKind::Down(MouseButton::Left) => self
                    .buttons
                    .iter()
                    .position(|r| r.contains((m.column, m.row).into())),
                Event::Key(k) if k.kind != KeyEventKind::Release => match k.code {
                    K::Left | K::BackTab => {
                        self.prompt = Some((i + 2) % 3);
                        None
                    }
                    K::Right | K::Tab => {
                        self.prompt = Some((i + 1) % 3);
                        None
                    }
                    K::Enter => Some(i),
                    K::Char('s') => Some(0),
                    K::Char('d') => Some(1),
                    K::Esc | K::Char('c') => Some(2),
                    _ => None,
                },
                _ => None,
            };
            if choice.is_some() {
                self.prompt = None;
            }
            return match choice {
                Some(0) => Save,
                Some(1) => Cancel,
                _ => Keep,
            };
        }
        self.editor.input(e)
    }
    fn location(&self) -> NavLocation {
        NavLocation {
            path: self.path.clone(),
            position: match &self.editor {
                Source(e) => e.position(),
                Markdown(_) => EditorPosition::default(),
            },
        }
    }
}
impl WorkspaceApp {
    #[cfg(test)]
    pub(super) fn last_draw_skipped_background(&self) -> bool {
        self.last_draw_skipped_background
    }
    pub(super) fn file_edit_open(&self) -> bool {
        self.file_edit.is_some()
    }
    #[cfg(test)]
    fn file_edit_is_dirty(&self) -> bool {
        self.file_edit.as_ref().is_some_and(|s| s.editor.is_dirty())
    }
    pub(super) fn open_editor(
        &mut self,
        origin: Origin,
        path: PathBuf,
        line: Option<usize>,
    ) -> Control<AppEvent> {
        self.open_at(
            origin,
            path,
            line.map(|n| EditorPosition {
                line: n.saturating_sub(1),
                ..Default::default()
            }),
        )
    }
    pub(super) fn open_at(
        &mut self,
        origin: Origin,
        path: PathBuf,
        pos: Option<EditorPosition>,
    ) -> Control<AppEvent> {
        let md = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("md") || e.eq_ignore_ascii_case("markdown"));
        let widget = match origin {
            Origin::Files => &self.files,
            Origin::Embedded => &self.embedded_files,
        };
        if self.editor_prefs.prefer_external || md && widget.prefer_external_md() {
            return self.request_foreground(match pos {
                Some(p) => ForegroundRequest::EditorAt(path, p.line.saturating_add(1)),
                None => ForegroundRequest::Editor(path),
            });
        }
        self.install_editor(origin, path, pos, md, true);
        Control::Changed
    }
    fn install_editor(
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
        self.jump_editor(false)
    }
    pub(super) fn navigate_editor_forward(&mut self) -> bool {
        self.jump_editor(true)
    }
    fn jump_editor(&mut self, forward: bool) -> bool {
        let Some(s) = &self.file_edit else {
            return false;
        };
        let mut nav = self.editor_nav.clone();
        let target = if forward {
            nav.forward(s.location())
        } else {
            nav.back(s.location())
        };
        let Some(loc) = target else { return false };
        let md = loc
            .path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("md") || e.eq_ignore_ascii_case("markdown"));
        if self.install_editor(s.origin, loc.path, Some(loc.position), md, false) {
            self.editor_nav = nav;
            true
        } else {
            false
        }
    }
    pub(super) fn edit_event(&mut self, e: &Event, busy: bool) {
        let Some(s) = self.file_edit.as_mut() else {
            return;
        };
        let closing = s.prompt.is_some();
        let outcome = s.input(e);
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
                if let Err(err) = s.save(busy, self.history_sink.as_ref()) {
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
            Outcome::Cancel => {}
        }
        let embedded = matches!(s.origin, Origin::Embedded);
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
            Source(e) => e.render(area, buf, t),
            Markdown(e) => e.render(area, buf, t),
        }
        if !s.notice.is_empty() && !area.is_empty() {
            buf.set_stringn(area.x, area.y, &s.notice, area.width as usize, t.panel());
        }
        if let Some(i) = s.prompt {
            let inner = Window::centered(area, buf, " Save changes? ", 36, 5, t);
            for (j, label) in ["Save", "Discard", "Cancel"].iter().enumerate() {
                let button = Button::new(*label).focused(i == j);
                let r = Rect::new(inner.x + j as u16 * 11, inner.y + 1, button.width(), 1)
                    .intersection(inner);
                s.buttons[j] = r;
                if !r.is_empty() {
                    button.render(r, buf, t);
                }
            }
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
