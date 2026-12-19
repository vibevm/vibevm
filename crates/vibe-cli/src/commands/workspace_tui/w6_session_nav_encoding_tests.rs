#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::theme::{PaletteName, Theme, Tier};
use ratatui_crossterm::crossterm::event::{
    Event, KeyCode as K, KeyEvent, KeyModifiers as M, MouseButton, MouseEvent, MouseEventKind,
};

fn key(code: K, mods: M) -> Event {
    Event::Key(KeyEvent::new(code, mods))
}

fn buf_rows(buf: &Buffer, area: Rect) -> Vec<String> {
    (0..area.height)
        .map(|y| {
            (0..area.width)
                .map(|x| buf[(x, y)].symbol())
                .collect::<String>()
        })
        .collect()
}

fn new_en_app(root: PathBuf) -> WorkspaceApp {
    let mut a = WorkspaceApp::new(Screen::Files, None, root, None, true);
    a.lang = UiLang::En;
    a.editor_prefs.prefer_external = false;
    a.theme = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    a
}

fn app_with_files(root: PathBuf, files: Vec<PathBuf>) -> WorkspaceApp {
    let mut a = new_en_app(root);
    a.files.visible_probe_requests(&mut a.prober);
    a.files.apply_probe_updates(
        dir_prober::ProbeOwner::FilesLeft,
        dir_prober::Update::Files(files.into_iter().map(|p| (p, false)).collect(), false),
    );
    a
}

#[test]
fn blocker_a_lossless_roundtrip_unrepresentable_and_lossy_both_editors() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().to_owned();
    let cp1251_sample = "Привет, мир! Проверка кодировки Windows-1251 в текстовом редакторе.\nВторая строка текста на русском языке для точного определения.\n";
    let (cp1251_bytes, _, had_err) = encoding_rs::WINDOWS_1251.encode(cp1251_sample);
    assert!(!had_err);

    for ext in ["rs", "md"] {
        // 1. Mixed CRLF + LF preserved byte-for-byte on open -> save.
        let mixed_path = root.join(format!("mixed.{ext}"));
        let mixed = b"a\r\nb\nc\n";
        fs::write(&mixed_path, mixed)?;
        let mut a = new_en_app(root.clone());
        let _ = a.open_editor(Origin::Files, mixed_path.clone(), None);
        assert!(a.file_edit_open(), "failed to open mixed.{ext}");
        a.edit_event(&key(K::F(2), M::NONE), false);
        assert_eq!(
            fs::read(&mixed_path)?,
            mixed,
            "mixed EOL changed for .{ext}"
        );

        // 2. Standalone CR preserved byte-for-byte on open -> save.
        let cr_path = root.join(format!("cr.{ext}"));
        let cr = b"a\rb\n";
        fs::write(&cr_path, cr)?;
        let mut a = new_en_app(root.clone());
        let _ = a.open_editor(Origin::Files, cr_path.clone(), None);
        assert!(a.file_edit_open(), "failed to open cr.{ext}");
        a.edit_event(&key(K::F(2), M::NONE), false);
        assert_eq!(fs::read(&cr_path)?, cr, "standalone CR changed for .{ext}");

        // 3. Windows-1251 + unrepresentable '→' refuses save without writing &#8594;.
        let win_path = root.join(format!("cp1251.{ext}"));
        fs::write(&win_path, cp1251_bytes.as_ref())?;
        let mut a = new_en_app(root.clone());
        let _ = a.open_editor(Origin::Files, win_path.clone(), None);
        a.edit_event(&key(K::Char('→'), M::NONE), false);
        a.edit_event(&key(K::F(2), M::NONE), false);
        let notice = &a
            .file_edit
            .as_ref()
            .unwrap()
            .shell
            .notice
            .as_deref()
            .unwrap_or_default();
        assert!(
            notice.contains('→') && notice.contains("line 1"),
            "expected unrepresentable char & line notice for .{ext}, got: {notice:?}"
        );
        assert_eq!(
            fs::read(&win_path)?,
            cp1251_bytes.as_ref(),
            "disk bytes must remain untouched when save rejects unrepresentable char (.{ext})"
        );

        // 4. Lossy round-trip bytes open read-only with clear notice and refuse save.
        let lossy_path = root.join(format!("lossy.{ext}"));
        let lossy = b"\xef\xbb\xbfhello\xffworld\n";
        fs::write(&lossy_path, lossy)?;
        let mut a = new_en_app(root.clone());
        let _ = a.open_editor(Origin::Files, lossy_path.clone(), None);
        assert!(
            a.file_edit
                .as_ref()
                .unwrap()
                .shell
                .notice
                .as_ref()
                .is_some_and(|s| !s.is_empty()),
            "expected read-only notice on lossy .{ext}"
        );
        a.edit_event(&key(K::Char('x'), M::NONE), false);
        assert!(
            !a.file_edit_is_dirty(),
            "lossy .{ext} must stay read-only and clean"
        );
        a.edit_event(&key(K::F(2), M::NONE), false);
        assert_eq!(fs::read(&lossy_path)?, lossy);
    }
    Ok(())
}

#[test]
fn blocker_b_real_keypress_back_forward_with_markdown_dirty_and_deleted() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().to_owned();
    let body = (1..=20)
        .map(|i| format!("line {i:02} content"))
        .collect::<Vec<_>>()
        .join("\n");
    let p1 = root.join("01_one.rs");
    let p2 = root.join("02_two.md");
    let p3 = root.join("03_three.rs");
    fs::write(&p1, &body)?;
    fs::write(&p2, &body)?;
    fs::write(&p3, &body)?;

    let mut a = app_with_files(root, vec![p1.clone(), p2.clone(), p3.clone()]);

    // 1. Open one.rs via F4, Ctrl+G -> 12, Esc close (records one.rs:11).
    let _ = shell::handle(&key(K::F(4), M::NONE), &mut a)?;
    assert_eq!(a.file_edit.as_ref().unwrap().path, p1);
    let _ = shell::handle(&key(K::Char('g'), M::CONTROL), &mut a)?;
    let _ = shell::handle(&key(K::Char('1'), M::NONE), &mut a)?;
    let _ = shell::handle(&key(K::Char('2'), M::NONE), &mut a)?;
    let _ = shell::handle(&key(K::Enter, M::NONE), &mut a)?;
    assert_eq!(a.file_edit.as_ref().unwrap().location().position.line, 11);
    let _ = shell::handle(&key(K::Esc, M::NONE), &mut a)?;
    assert!(!a.file_edit_open());

    // 2. Down + F4 opens two.md, Ctrl+G -> 15, F3 x2 enters Reading, Esc close.
    let _ = shell::handle(&key(K::Down, M::NONE), &mut a)?;
    let _ = shell::handle(&key(K::F(4), M::NONE), &mut a)?;
    assert_eq!(a.file_edit.as_ref().unwrap().path, p2);
    let _ = shell::handle(&key(K::Char('g'), M::CONTROL), &mut a)?;
    let _ = shell::handle(&key(K::Char('1'), M::NONE), &mut a)?;
    let _ = shell::handle(&key(K::Char('5'), M::NONE), &mut a)?;
    let _ = shell::handle(&key(K::Enter, M::NONE), &mut a)?;
    assert_eq!(a.file_edit.as_ref().unwrap().location().position.line, 14);
    let _ = shell::handle(&key(K::F(3), M::NONE), &mut a)?; // Source
    let _ = shell::handle(&key(K::F(3), M::NONE), &mut a)?; // Reading
    let _ = shell::handle(&key(K::Esc, M::NONE), &mut a)?;
    assert!(!a.file_edit_open());

    // 3. Down + F4 opens three.rs, Ctrl+G -> 10, make dirty, test same-file Back/Forward!
    let _ = shell::handle(&key(K::Down, M::NONE), &mut a)?;
    let _ = shell::handle(&key(K::F(4), M::NONE), &mut a)?;
    assert_eq!(a.file_edit.as_ref().unwrap().path, p3);
    let _ = shell::handle(&key(K::Char('g'), M::CONTROL), &mut a)?;
    let _ = shell::handle(&key(K::Char('1'), M::NONE), &mut a)?;
    let _ = shell::handle(&key(K::Char('0'), M::NONE), &mut a)?;
    let _ = shell::handle(&key(K::Enter, M::NONE), &mut a)?;
    assert_eq!(a.file_edit.as_ref().unwrap().location().position.line, 9);

    let _ = shell::handle(&key(K::Char('Z'), M::SHIFT), &mut a)?;
    assert!(a.file_edit_is_dirty());
    // Same-file Alt+Left works IN-PLACE even when dirty!
    let _ = shell::handle(&key(K::Left, M::ALT), &mut a)?;
    assert_eq!(a.file_edit.as_ref().unwrap().path, p3);
    assert_eq!(a.file_edit.as_ref().unwrap().location().position.line, 0);
    assert!(a.file_edit_is_dirty());
    let _ = shell::handle(&key(K::Right, M::ALT), &mut a)?;
    assert_eq!(a.file_edit.as_ref().unwrap().location().position.line, 9);
    // Undo Z so cross-file navigation proceeds cleanly.
    let _ = shell::handle(&key(K::Char('z'), M::CONTROL), &mut a)?;
    assert!(!a.file_edit_is_dirty());

    // 4. Three+ levels Back across three.rs -> two.md (Reading, line 14) -> two.md:0 -> one.rs:11.
    let _ = shell::handle(&key(K::Left, M::ALT), &mut a)?; // three.rs:0
    assert_eq!(a.file_edit.as_ref().unwrap().path, p3);
    assert_eq!(a.file_edit.as_ref().unwrap().location().position.line, 0);

    let _ = shell::handle(&key(K::Left, M::ALT), &mut a)?; // 02_two.md:14 (Reading)
    assert_eq!(a.file_edit.as_ref().unwrap().path, p2);
    assert_eq!(a.file_edit.as_ref().unwrap().location().position.line, 14);
    assert_eq!(
        a.file_edit.as_ref().unwrap().location().position.view_mode,
        2,
        "expected Reading mode preserved on Back"
    );

    // Alt+Left must work FROM Reading mode in Markdown!
    let _ = shell::handle(&key(K::Left, M::ALT), &mut a)?; // two.md:0
    assert_eq!(a.file_edit.as_ref().unwrap().path, p2);
    assert_eq!(a.file_edit.as_ref().unwrap().location().position.line, 0);

    let _ = shell::handle(&key(K::Left, M::ALT), &mut a)?; // one.rs:11
    assert_eq!(a.file_edit.as_ref().unwrap().path, p1);
    assert_eq!(a.file_edit.as_ref().unwrap().location().position.line, 11);

    // Forward back across files to three.rs:9.
    let _ = shell::handle(&key(K::Right, M::ALT), &mut a)?; // two.md:0
    let _ = shell::handle(&key(K::Right, M::ALT), &mut a)?; // two.md:14
    assert_eq!(a.file_edit.as_ref().unwrap().path, p2);
    assert_eq!(a.file_edit.as_ref().unwrap().location().position.line, 14);
    let _ = shell::handle(&key(K::Right, M::ALT), &mut a)?; // three.rs:0
    let _ = shell::handle(&key(K::Right, M::ALT), &mut a)?; // 03_three.rs:9
    assert_eq!(a.file_edit.as_ref().unwrap().path, p3);
    assert_eq!(a.file_edit.as_ref().unwrap().location().position.line, 9);

    // 5. Delete two.md on disk -> Alt+Left skips deleted two.md with notice and lands on one.rs:11.
    fs::remove_file(&p2)?;
    let _ = shell::handle(&key(K::Left, M::ALT), &mut a)?; // three.rs:0
    let _ = shell::handle(&key(K::Left, M::ALT), &mut a)?; // skips deleted two.md -> one.rs:11
    assert_eq!(a.file_edit.as_ref().unwrap().path, p1);
    assert_eq!(a.file_edit.as_ref().unwrap().location().position.line, 11);
    assert!(
        a.file_edit
            .as_ref()
            .unwrap()
            .shell
            .notice
            .as_ref()
            .is_some_and(|s| !s.is_empty()),
        "expected notice when skipping deleted file"
    );
    Ok(())
}

#[test]
fn last_edit_alt_e_source_search_mouse_f9_ru_and_modal_frame_prompt() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().to_owned();
    let body = (1..=20)
        .map(|i| format!("token line {i:02} body"))
        .collect::<Vec<_>>()
        .join("\n");
    let p1 = root.join("one.rs");
    fs::write(&p1, &body)?;

    let mut a = app_with_files(root, vec![p1.clone()]);
    let _ = shell::handle(&key(K::F(4), M::NONE), &mut a)?;

    // Edit line 0, jump to line 9 and edit, jump to line 17 (no edit).
    let _ = shell::handle(&key(K::Char('a'), M::NONE), &mut a)?;
    let _ = shell::handle(&key(K::Char('g'), M::CONTROL), &mut a)?;
    let _ = shell::handle(&key(K::Char('1'), M::NONE), &mut a)?;
    let _ = shell::handle(&key(K::Char('0'), M::NONE), &mut a)?;
    let _ = shell::handle(&key(K::Enter, M::NONE), &mut a)?;
    let _ = shell::handle(&key(K::Char('b'), M::NONE), &mut a)?;
    let _ = shell::handle(&key(K::Char('g'), M::CONTROL), &mut a)?;
    let _ = shell::handle(&key(K::Char('1'), M::NONE), &mut a)?;
    let _ = shell::handle(&key(K::Char('8'), M::NONE), &mut a)?;
    let _ = shell::handle(&key(K::Enter, M::NONE), &mut a)?;
    assert_eq!(a.file_edit.as_ref().unwrap().location().position.line, 17);

    // Alt+E steps back through edit locations (line 9 -> line 0), pushing nav checkpoint.
    let _ = shell::handle(&key(K::Char('e'), M::ALT), &mut a)?;
    assert_eq!(a.file_edit.as_ref().unwrap().location().position.line, 9);
    let _ = shell::handle(&key(K::Char('e'), M::ALT), &mut a)?;
    assert_eq!(a.file_edit.as_ref().unwrap().location().position.line, 0);
    let _ = shell::handle(&key(K::Left, M::ALT), &mut a)?;
    assert_eq!(a.file_edit.as_ref().unwrap().location().position.line, 9);

    // C2: SourceEditor shared search bar with [n/m], backward Shift+F3, No matches, no '>' on T3.
    let area = Rect::new(0, 0, 100, 24);
    let _ = shell::handle(&key(K::Char('f'), M::CONTROL), &mut a)?;
    for ch in "token".chars() {
        let _ = shell::handle(&key(K::Char(ch), M::NONE), &mut a)?;
    }
    let _ = shell::handle(&key(K::Enter, M::NONE), &mut a)?;
    let first_hit_line = a.file_edit.as_ref().unwrap().location().position.line;
    let _ = shell::handle(&key(K::Enter, M::NONE), &mut a)?;
    let second_hit_line = a.file_edit.as_ref().unwrap().location().position.line;
    assert_ne!(second_hit_line, first_hit_line);
    let _ = shell::handle(&key(K::F(3), M::SHIFT), &mut a)?;
    assert_eq!(
        a.file_edit.as_ref().unwrap().location().position.line,
        first_hit_line
    );
    let mut buf = Buffer::empty(area);
    a.draw_edit(area, &mut buf);
    let rows = buf_rows(&buf, area);
    assert!(
        rows[21].contains("Find:") && rows[21].contains("/20]") && !rows[21].contains("> Find:"),
        "expected shared search bar above status bar on row 21, got: {}",
        rows[21]
    );
    for ch in "zzzz".chars() {
        let _ = shell::handle(&key(K::Char(ch), M::NONE), &mut a)?;
    }
    let mut no_match = Buffer::empty(area);
    a.draw_edit(area, &mut no_match);
    assert!(buf_rows(&no_match, area)[21].contains("No matches"));
    let _ = shell::handle(&key(K::Esc, M::NONE), &mut a)?;

    // C5: Mouse click places caret and drag selects text in SourceEditor.
    let mut base = Buffer::empty(area);
    a.draw_edit(area, &mut base);
    let click = Event::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: 10,
        row: 3,
        modifiers: M::NONE,
    });
    let drag = Event::Mouse(MouseEvent {
        kind: MouseEventKind::Drag(MouseButton::Left),
        column: 15,
        row: 3,
        modifiers: M::NONE,
    });
    let up = Event::Mouse(MouseEvent {
        kind: MouseEventKind::Up(MouseButton::Left),
        column: 15,
        row: 3,
        modifiers: M::NONE,
    });
    a.edit_event(&click, false);
    let clicked_pos = a.file_edit.as_ref().unwrap().location().position;
    a.edit_event(&drag, false);
    a.edit_event(&up, false);
    let dragged_pos = a.file_edit.as_ref().unwrap().location().position;
    assert_eq!(dragged_pos.line, clicked_pos.line);
    assert!(
        dragged_pos.col > clicked_pos.col,
        "drag must extend selection right from col {} to > col {}",
        clicked_pos.col,
        dragged_pos.col
    );

    // C4 + C3: Russian F9 menu & Russian Save changes? ModalFrame with filename + equal gaps.
    a.lang = UiLang::Ru;
    let _ = shell::handle(&key(K::F(9), M::NONE), &mut a)?;
    let mut ru_menu = Buffer::empty(area);
    a.draw_edit(area, &mut ru_menu);
    let menu_text = buf_rows(&ru_menu, area).join("\n");
    assert!(
        menu_text.contains("Файл") && menu_text.contains("Макет") && menu_text.contains("Вид"),
        "{menu_text}"
    );
    let _ = shell::handle(&key(K::Esc, M::NONE), &mut a)?;

    assert!(a.file_edit.as_ref().unwrap().prompt.is_none());
    let _ = shell::handle(&key(K::Esc, M::NONE), &mut a)?;
    assert!(a.file_edit.as_ref().unwrap().prompt.is_none());
    // Esc on dirty file opens localized ModalFrame Save changes? with filename & equal button gaps.
    let _ = shell::handle(&key(K::Esc, M::NONE), &mut a)?;
    let mut prompt_buf = Buffer::empty(area);
    a.draw_edit(area, &mut prompt_buf);
    let prompt_text = buf_rows(&prompt_buf, area).join("\n");
    assert!(
        prompt_text.contains("Сохранить изменения?"),
        "{prompt_text}"
    );
    assert!(prompt_text.contains("one.rs"), "{prompt_text}");
    assert!(
        prompt_text.contains("[ Сохранить ]")
            && prompt_text.contains("[ Не сохранять ]")
            && prompt_text.contains("[ Отмена ]"),
        "{prompt_text}"
    );
    assert!(!prompt_text.contains("> [ Отмена ]"), "{prompt_text}");
    let btns = a.file_edit.as_ref().unwrap().buttons;
    let g01 = btns[1].x.saturating_sub(btns[0].right());
    let g12 = btns[2].x.saturating_sub(btns[1].right());
    assert!(g01 >= 2 && g01 == g12, "unequal button gaps: {btns:?}");
    Ok(())
}
