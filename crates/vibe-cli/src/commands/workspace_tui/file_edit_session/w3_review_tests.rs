#![deny(unsafe_code)]
use super::*;
use ratatui_crossterm::crossterm::event::{KeyEvent, KeyModifiers as M};
use std::path::Path;
use vibe_wt::{
    config::{CommitMode, save_git_settings},
    git_client as git,
    local_history::*,
};
fn run(root: &Path, args: &[&str]) -> String {
    let out = std::process::Command::new("git")
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{args:?} {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}
fn example(changed: bool) -> String {
    (1..=24)
        .map(|i| {
            format!(
                "let value_{i} = {};\n",
                if changed && [7, 12, 17].contains(&i) {
                    i * 10
                } else {
                    i
                }
            )
        })
        .collect()
}
fn setup(name: &str, lists: bool, l: UiLang) -> (tempfile::TempDir, WorkspaceApp) {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    run(p, &["init", "-q"]);
    run(p, &["config", "user.name", "Test"]);
    run(p, &["config", "user.email", "test@example.org"]);
    let path = p.join(name);
    fs::write(&path, example(false)).unwrap();
    run(p, &["add", "."]);
    run(p, &["commit", "-qm", "base"]);
    fs::write(&path, example(true)).unwrap();
    save_git_settings(
        &p.join(".git"),
        Some(if lists {
            CommitMode::Changelists
        } else {
            CommitMode::Staging
        }),
    )
    .unwrap();
    let mut app = WorkspaceApp::new(Screen::Files, None, p.into(), None, true);
    app.lang = l;
    app.layout = Some(tui_store::TuiStoreLayout::from_settings_dir(
        p.join("prefs"),
    ));
    assert!(app.install_editor(Origin::Files, path, None, name.ends_with(".md"), false));
    let s = session(&mut app);
    s.refresh_line_map_now();
    s.jump_line(6);
    (dir, app)
}
fn session(a: &mut WorkspaceApp) -> &mut FileEditSession {
    a.file_edit.as_mut().unwrap()
}
fn key(a: &mut WorkspaceApp, k: K, m: M) {
    a.edit_event(&Event::Key(KeyEvent::new(k, m)), false)
}
fn popup(a: &mut WorkspaceApp) {
    key(a, K::Char('R'), M::ALT | M::SHIFT);
    assert!(matches!(
        session(a).review.as_ref().map(|p| &p.intent),
        Some(review_popup::Intent::Hunk(_))
    ))
}
fn draw(a: &mut WorkspaceApp, w: u16, h: u16) -> Buffer {
    let area = Rect::new(0, 0, w, h);
    let mut b = Buffer::empty(area);
    shell::draw(area, &mut b, a);
    b
}
fn dirty(a: &mut WorkspaceApp, line: usize) {
    let s = session(a);
    s.jump_line(line);
    let Source(e) = &mut s.editor else { panic!() };
    let pos = e.document().rope().line_to_char(line);
    e.replace(pos..pos, "// ");
    s.refresh_line_map_now();
}
#[test]
fn popup_navigation_stage_and_unstage() {
    let (d, mut a) = setup("code.rs", false, UiLang::En);
    draw(&mut a, 120, 36);
    popup(&mut a);
    key(&mut a, K::Char(']'), M::NONE);
    assert_eq!(session(&mut a).location().position.line, 11);
    key(&mut a, K::Char('['), M::NONE);
    key(&mut a, K::Esc, M::NONE);
    assert!(session(&mut a).review.is_none());
    popup(&mut a);
    key(&mut a, K::Char(' '), M::NONE);
    assert!(run(d.path(), &["show", ":code.rs"]).contains("= 70;"));
    popup(&mut a);
    key(&mut a, K::Char(' '), M::NONE);
    assert_eq!(run(d.path(), &["show", ":code.rs"]), example(false));
}
#[test]
fn save_first_reselects_and_never_uses_stale_ordinal() {
    let (d, mut a) = setup("code.rs", false, UiLang::En);
    let stale = session(&mut a).current_review().unwrap();
    dirty(&mut a, 6);
    let s = session(&mut a);
    assert!(s.accept(&stale, false, UiLang::En).is_err());
    s.review_action("review.accept", false, UiLang::En);
    assert_eq!(s.review.as_ref().unwrap().title, "Save and accept?");
    key(&mut a, K::Enter, M::NONE);
    assert!(run(d.path(), &["show", ":code.rs"]).contains("// let value_7"));
}
#[test]
fn buffer_reject_undo_and_snapshot() {
    for name in ["code.rs", "guide.md"] {
        let (d, mut a) = setup(name, false, UiLang::En);
        popup(&mut a);
        key(&mut a, K::Char('u'), M::NONE);
        let s = session(&mut a);
        assert_eq!(
            s.buffer_bytes(UiLang::En).unwrap().as_ref(),
            example(true).replace("= 70;", "= 7;").as_bytes()
        );
        assert_eq!(
            fs::read_to_string(d.path().join(name)).unwrap(),
            example(true)
        );
        let store =
            LocalHistoryStore::open_git(&d.path().join(".git"), Default::default()).unwrap();
        assert!(
            store
                .timeline(WorktreeScope::All)
                .unwrap()
                .iter()
                .any(|e| matches!(e.reason, HistoryReason::BeforeRollback))
        );
        key(&mut a, K::Char('z'), M::CONTROL);
        assert_eq!(
            session(&mut a).buffer_bytes(UiLang::En).unwrap().as_ref(),
            example(true).as_bytes()
        );
    }
}
#[test]
fn excluded_policy_requires_confirmation() {
    let (_d, mut a) = setup(".env", false, UiLang::En);
    dirty(&mut a, 6);
    let s = session(&mut a);
    let before = s.buffer_bytes(UiLang::En).unwrap();
    s.reject_all(UiLang::En).unwrap();
    assert!(
        s.review
            .as_ref()
            .unwrap()
            .rows
            .iter()
            .any(|r| r.contains("No history"))
    );
    key(&mut a, K::Esc, M::NONE);
    assert_eq!(
        session(&mut a).buffer_bytes(UiLang::En).unwrap().as_ref(),
        before.as_ref()
    );
}
#[test]
fn broken_history_aborts_before_mutation() {
    let (d, mut a) = setup("code.rs", false, UiLang::En);
    let path = d.path().join(".git/vwt/history");
    if path.exists() {
        fs::rename(&path, path.with_extension("old")).unwrap();
    }
    fs::write(path, "not a directory").unwrap();
    let s = session(&mut a);
    s.review_action("review.reject", false, UiLang::En);
    assert!(matches!(
        s.review.as_ref().map(|p| &p.intent),
        Some(review_popup::Intent::Error)
    ));
    assert_eq!(
        s.buffer_bytes(UiLang::En).unwrap().as_ref(),
        example(true).as_bytes()
    );
}
#[test]
fn shared_selection_is_saved_only() {
    let (d, mut a) = setup("code.rs", true, UiLang::En);
    let s = session(&mut a);
    let h = s.current_review().unwrap();
    s.toggle_review(&h).unwrap();
    let store = git::ChangelistStore::new(d.path().join(".git"));
    let id = s.checked_file().unwrap().1.place_id;
    let place = store.read_place(&id).unwrap();
    assert_eq!(place.selection.included[0].anchor, h.target().unwrap().key);
    assert_eq!(s.live_git.as_ref().unwrap().checkbox(6), Some(true));
    store
        .set_selection_checked(&id, place.revision, Default::default())
        .unwrap();
    s.refresh_review();
    assert_eq!(s.live_git.as_ref().unwrap().checkbox(6), Some(false));
    dirty(&mut a, 6);
    assert_eq!(session(&mut a).live_git.as_ref().unwrap().checkbox(6), None);
    let (_d, mut a) = setup("code.rs", false, UiLang::En);
    assert!(session(&mut a).live_git.as_ref().unwrap().checks.is_empty());
}
fn split(d: &Path, a: &mut WorkspaceApp) {
    let s = session(a);
    let path = d.join(".git/settings.toml");
    fs::write(&path,"[vibe.git]\ncommit-mode='changelists'\naccept-commits-immediately=true\naccept-run-hooks=false\n").unwrap();
    s.review_settings = Some(path);
    let f = s.checked_file().unwrap().1;
    git::move_to_changelist(
        d,
        &f.place_id,
        "Later",
        Some("Later"),
        &[],
        &[f.hunks[1].key.clone()],
    )
    .unwrap();
    s.refresh_review();
    dirty(a, 16);
}
#[test]
fn immediate_all_has_one_commit_and_preserves_foreign_index() {
    let (d, mut a) = setup("code.rs", true, UiLang::En);
    fs::write(d.path().join("foreign"), "keep").unwrap();
    run(d.path(), &["add", "foreign"]);
    session(&mut a).refresh_review();
    split(d.path(), &mut a);
    let s = session(&mut a);
    s.accept_all(UiLang::En).unwrap();
    let rows = s.review.as_ref().unwrap().rows.join(" ");
    let screen = w4_review_view_tests::lines(&draw(&mut a, 120, 36)).join("\n");
    assert!(screen.contains("Save and accept"), "{screen}");
    key(&mut a, K::Tab, M::NONE);
    key(&mut a, K::Left, M::NONE);
    assert!(
        rows.contains("Later") && rows.contains("1 unsaved — save first"),
        "{rows}"
    );
    key(&mut a, K::Enter, M::NONE);
    assert_eq!(run(d.path(), &["rev-list", "--count", "HEAD"]).trim(), "2");
    assert_eq!(
        run(d.path(), &["show", "HEAD:code.rs"]),
        example(false).replace("= 7;", "= 70;")
    );
    assert_eq!(run(d.path(), &["show", ":foreign"]), "keep");
}
#[test]
fn ribbon_review_live_state() {
    let (_d, mut a) = setup("code.rs", false, UiLang::Ru);
    draw(&mut a, 120, 36);
    key(&mut a, K::F(9), M::NONE);
    key(&mut a, K::Char('к'), M::NONE);
    let s = session(&mut a);
    assert_eq!(s.shell.ribbon.tab().label, "Рецензирование");
    assert!(s.live_git.as_ref().unwrap().review_state().indexable);
    s.live.latest.as_mut().unwrap().base =
        crate::commands::tree::tui::ui::editor::CompareBase::Disk { sha256: [0; 32] };
    assert!(s.checked_file().is_err());
}

#[test]
fn review_copy_and_bulk_cancel() {
    use ratatui_crossterm::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
    for lists in [true, false] {
        let (_d, mut a) = setup("code.rs", lists, UiLang::Ru);
        draw(&mut a, 120, 36);
        popup(&mut a);
        let p = session(&mut a).review.as_ref().unwrap();
        assert_eq!(p.title, "Изменение");
        assert_eq!(
            p.rows[0],
            if lists {
                "Строка 7 · список «Default» · вне индекса"
            } else {
                "Строка 7 · вне индекса"
            }
        );
        assert!(p.rows.iter().any(|r| r == "Space: Принять · u: Отклонить"));
        key(&mut a, K::Esc, M::NONE);
        session(&mut a).accept_all(UiLang::Ru).unwrap();
        let text = w4_review_view_tests::lines(&draw(&mut a, 120, 36));
        let screen = text.join("\n");
        assert!(screen.contains("Принять изменения файла"));
        assert!(!screen.contains("Не войдут:") && !screen.contains("Сохранить и принять"));
        let (y, row) = text
            .iter()
            .enumerate()
            .find(|(_, r)| r.contains("Отмена"))
            .unwrap();
        let x = row.split("Отмена").next().unwrap().chars().count();
        a.edit_event(
            &Event::Mouse(MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column: x as u16,
                row: y as u16,
                modifiers: M::NONE,
            }),
            false,
        );
        assert!(session(&mut a).review.is_none());
        session(&mut a).accept_all(UiLang::Ru).unwrap();
        key(&mut a, K::Right, M::NONE);
        key(&mut a, K::Enter, M::NONE);
        assert!(session(&mut a).review.is_none());
    }
}
