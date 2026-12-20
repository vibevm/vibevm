#![deny(unsafe_code)]
use super::*;
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEventKind, KeyModifiers};

impl WorkspaceApp {
    // Translate only physical editor commands. Dialog navigation, text insertion,
    // mouse targets and synthetic menu events retain their own semantics.
    pub(super) fn markdown_event<'a>(
        &self,
        event: &'a Event,
    ) -> Option<std::borrow::Cow<'a, Event>> {
        use std::borrow::Cow::*;
        let Event::Key(mut key) = *event else {
            return Some(Borrowed(event));
        };
        let session = self.file_edit.as_ref()?;
        let Markdown(editor) = &session.editor else {
            return Some(Borrowed(event));
        };
        if session.prompt.is_some()
            || key.kind == KeyEventKind::Release
            || matches!(key.code, KeyCode::Char(_))
                && !key
                    .modifiers
                    .intersects(KeyModifiers::ALT | KeyModifiers::CONTROL)
            || editor.owns_dialog_key(key)
        {
            return Some(Borrowed(event));
        }
        let kind = key.kind;
        key.kind = KeyEventKind::Press;
        let Event::Key(mut translated) =
            self.local_event(&Event::Key(key), actions_catalog::SCOPE_MARKDOWN_EDITOR.id)?
        else {
            return None;
        };
        translated.kind = kind;
        Some(Owned(Event::Key(translated)))
    }
}

#[cfg(test)]
#[test]
fn live_markdown_view_changes_input_footer_and_menu() -> Result<()> {
    use actions_catalog::{WorkspaceActionBundle, user_keymap::UserKeymapState};
    use ratatui_crossterm::crossterm::event::KeyEvent;
    let root = tempfile::tempdir()?;
    let path = root.path().join("test.md");
    fs::write(&path, "text")?;
    let mut app = WorkspaceApp::new(Screen::Files, None, root.path().into(), None, true);
    app.file_edit = Some(FileEditSession::open(
        path,
        Origin::Files,
        None,
        &app,
        true,
    )?);
    let mut bundle = WorkspaceActionBundle::build();
    for b in std::mem::take(&mut bundle.keymap).bindings() {
        let chord = if b.addr.group() == "vibe.markdown.editor"
            && b.addr.name() == "view"
            && b.chord == vibe_actions::parse_chord("F3").unwrap()
        {
            vibe_actions::parse_chord("Alt+M").unwrap()
        } else {
            b.chord.clone()
        };
        bundle
            .keymap
            .bind(chord, b.addr.clone(), b.params.clone(), b.weight);
    }
    app.user_keymap = UserKeymapState::default_in_memory(&bundle);
    let mode = |app: &WorkspaceApp| {
        let Markdown(editor) = &app.file_edit.as_ref().unwrap().editor else {
            panic!()
        };
        editor.mode()
    };
    let draw = |app: &mut WorkspaceApp| {
        let area = Rect::new(0, 0, 120, 24);
        let mut buf = Buffer::empty(area);
        shell::draw(area, &mut buf, app);
        buf.content
            .chunks(120)
            .map(|row| row.iter().map(|c| c.symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    };
    let initial = mode(&app);
    let press = |app: &mut WorkspaceApp, code, mods| {
        let _ = shell::handle(&Event::Key(KeyEvent::new(code, mods)), app).unwrap();
    };
    press(&mut app, K::Char('m'), KeyModifiers::NONE);
    assert!(app.file_edit_is_dirty());
    press(&mut app, K::F(3), KeyModifiers::NONE);
    assert_eq!(mode(&app), initial);
    press(&mut app, K::Char('m'), KeyModifiers::ALT);
    assert_ne!(mode(&app), initial);
    let footer = draw(&mut app);
    assert!(
        footer.contains("Alt+M: Mode") && !footer.contains("F3: Mode"),
        "{footer}"
    );
    press(&mut app, K::F(9), KeyModifiers::NONE);
    press(&mut app, K::F(9), KeyModifiers::NONE);
    for c in "cycle view".chars() {
        press(&mut app, K::Char(c), KeyModifiers::NONE);
    }
    let menu = draw(&mut app);
    assert!(
        menu.lines()
            .any(|r| r.contains("Cycle view") && r.contains("Alt+M") && !r.contains("F3")),
        "{menu}"
    );
    Ok(())
}
