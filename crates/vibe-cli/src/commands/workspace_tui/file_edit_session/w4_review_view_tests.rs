#![deny(unsafe_code)]
use super::{review_bases::ReviewBaseKind as Base, *};
use crate::commands::tree::tui::ui::{
    editor::ReviewViewMode as View,
    editor_chrome::{contribution::drop_rank, sheet},
};
use ratatui_crossterm::crossterm::event::{
    KeyEvent, KeyModifiers as M, MouseButton, MouseEvent, MouseEventKind,
};
use vibe_wt::local_history::*;
pub(super) fn run(root: &std::path::Path, args: &[&str]) {
    assert!(
        std::process::Command::new("git")
            .current_dir(root)
            .args(args)
            .status()
            .unwrap()
            .success()
    );
}
pub(super) fn setup(name: &str, old: &str, new: &str) -> (tempfile::TempDir, WorkspaceApp) {
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    let path = root.join(name);
    run(root, &["init", "-q"]);
    fs::write(&path, old).unwrap();
    run(root, &["add", "."]);
    run(
        root,
        &[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.org",
            "commit",
            "-qm",
            "base",
        ],
    );
    fs::write(&path, new).unwrap();
    let mut app = WorkspaceApp::new(Screen::Files, None, root.into(), None, true);
    app.lang = UiLang::Ru;
    app.layout = Some(tui_store::TuiStoreLayout::from_settings_dir(
        root.join("prefs"),
    ));
    assert!(app.install_editor(Origin::Files, path, None, name.ends_with(".md"), false));
    session(&mut app).refresh_line_map_now();
    (d, app)
}
pub(super) fn session(a: &mut WorkspaceApp) -> &mut FileEditSession {
    a.file_edit.as_mut().unwrap()
}
pub(super) fn key(a: &mut WorkspaceApp, k: K, m: M) {
    a.edit_event(&Event::Key(KeyEvent::new(k, m)), false)
}
pub(super) fn command(a: &mut WorkspaceApp, name: &str) {
    a.invoke_editor_command(vibe_actions::ActionAddr::new("vibe.editor.shell", name).unwrap())
}
pub(super) fn draw(a: &mut WorkspaceApp, w: u16, h: u16) -> Buffer {
    let area = Rect::new(0, 0, w, h);
    let mut b = Buffer::empty(area);
    shell::draw(area, &mut b, a);
    b
}
pub(super) fn lines(b: &Buffer) -> Vec<String> {
    (0..b.area.height)
        .map(|y| (0..b.area.width).map(|x| b[(x, y)].symbol()).collect())
        .collect()
}
#[test]
fn frozen_columns_and_clickable_status() {
    for name in ["code.rs", "text.md"] {
        let (_d, mut a) = setup(
            name,
            &format!("first\n{}", "removed\n".repeat(1002)),
            "first\nnew\n",
        );
        if let Markdown(m) = &mut session(&mut a).editor {
            m.set_mode(crate::commands::tree::tui::ui::PreviewMode::Source);
        }
        let mut geometry = None;
        for id in [
            "review.show.final",
            "review.show.review",
            "review.show.original",
            "review.show.final",
            "review.base.disk",
        ] {
            command(&mut a, id);
            let b = draw(&mut a, 120, 36);
            let s = a.file_edit.as_ref().unwrap();
            let e = s.review_view.original_editor.as_ref().unwrap_or(&s.editor);
            let (_, spec) = e.geometry(&a.theme);
            let plan = e.contribute(|c| {
                sheet::plan_with_panels(b.area, spec, c.left_lanes(), &Default::default())
            });
            let cols = (plan.text.x, plan.text.width, plan.gutter.width);
            if id.starts_with("review.show.") {
                assert_eq!(*geometry.get_or_insert(cols), cols, "{name} {id}");
            }
            let seg = e.contribute(|c| c.status_segments().into_iter().find(|x| x.id == "review"));
            assert_eq!(seg.is_some(), id != "review.show.final");
            if let Some(x) = seg {
                assert_eq!(x.drop_rank, drop_rank::NEVER);
            }
            if id == "review.show.original" {
                let text = lines(&b);
                let banner = text
                    .iter()
                    .position(|r| {
                        r.contains(
                            "Как было · HEAD · только чтение. Вернуться к правке: Итог (F9 К А)",
                        )
                    })
                    .unwrap_or_else(|| panic!("{}", text.join("\n")));
                assert!(banner > 0 && text[banner - 1].trim().len() > 0);
                assert!(
                    s.shell
                        .last_ruler_hits
                        .iter()
                        .any(|(_, y, _)| usize::from(*y) == banner + 1),
                    "{}",
                    text.join("\n")
                );
                assert_eq!(text.join("").matches("только чтение").count(), 1);
                let (row, line) = text
                    .iter()
                    .enumerate()
                    .find(|(i, s)| *i != banner && s.contains("Как было · HEAD"))
                    .unwrap_or_else(|| panic!("{}", text.join("\n")));
                let col = line.split("Как было").next().unwrap().chars().count();
                a.edit_event(
                    &Event::Mouse(MouseEvent {
                        kind: MouseEventKind::Down(MouseButton::Left),
                        column: col as u16,
                        row: row as u16,
                        modifiers: M::NONE,
                    }),
                    false,
                );
                assert_eq!(session(&mut a).review_view.view, View::Final);
            }
        }
    }
}
#[test]
fn original_preserves_dirty_document_and_undo() {
    for name in ["code.rs", "text.md"] {
        let (d, mut a) = setup(name, "original\n", "edited\n");
        let before = session(&mut a).editor.document().rope().to_string();
        key(&mut a, K::Char('x'), M::NONE);
        let edited = session(&mut a).editor.document().rope().to_string();
        assert_ne!(before, edited);
        command(&mut a, "review.show.review");
        draw(&mut a, 120, 36);
        command(&mut a, "review.show.original");
        draw(&mut a, 120, 36);
        key(&mut a, K::Char('q'), M::NONE);
        key(&mut a, K::F(2), M::NONE);
        key(&mut a, K::Char('z'), M::CONTROL);
        key(&mut a, K::Char('b'), M::CONTROL);
        a.edit_event(&Event::Paste("paste".into()), false);
        let s = session(&mut a);
        assert!(s.original());
        assert_eq!(s.editor.document().rope().to_string(), edited);
        assert!(s.editor.is_dirty());
        assert_eq!(
            s.review_view
                .original_editor
                .as_ref()
                .unwrap()
                .document()
                .rope()
                .to_string()
                .trim(),
            "original"
        );
        assert_eq!(fs::read_to_string(d.path().join(name)).unwrap(), "edited\n");
        command(&mut a, "review.show.final");
        key(&mut a, K::Char('z'), M::CONTROL);
        assert_eq!(session(&mut a).editor.document().rope().to_string(), before);
    }
}
#[test]
fn six_bases_gate_staging_and_reopen() {
    let (d, mut a) = setup("code.rs", "original\n", "edited\n");
    let root = d.path();
    run(root, &["branch", "topic"]);
    let store = LocalHistoryStore::open_git(&root.join(".git"), Default::default()).unwrap();
    store
        .record_bytes(RecordRequest {
            worktree_key: root.to_str().unwrap(),
            rel_path: std::path::Path::new("code.rs"),
            bytes: b"historic",
            reason: HistoryReason::Save,
            label: Some("saved"),
            op_id: None,
            is_delete: false,
        })
        .unwrap();
    drop(store);
    let index = root.join(".git/index");
    let path = root.join("code.rs");
    let snapshot = || {
        [&path, &index].map(|p| {
            (
                fs::read(p).unwrap(),
                fs::metadata(p).unwrap().modified().unwrap(),
            )
        })
    };
    let before = snapshot();
    command(&mut a, "review.base.history");
    key(&mut a, K::Enter, M::NONE);
    assert!(matches!(
        session(&mut a).review_view.base_kind,
        Base::LocalHistory(_)
    ));
    assert_eq!(&*session(&mut a).live.base_text, "historic");
    assert!(!session(&mut a).live_git.as_ref().unwrap().indexable);
    assert_eq!(snapshot(), before);
    for kind in [
        Base::Head,
        Base::Index,
        Base::Revision("HEAD~0".into()),
        Base::Branch("topic".into()),
        Base::Disk,
    ] {
        let s = session(&mut a);
        s.select_base(kind.clone(), UiLang::Ru).unwrap();
        assert_eq!(
            s.live_git.as_ref().unwrap().indexable,
            matches!(kind, Base::Head | Base::Index)
        );
        let accept = s.editor.contribute(|c| {
            c.review_groups()
                .into_iter()
                .flat_map(|group| group.commands)
                .find(|cmd| cmd.action.ends_with("/review.accept"))
                .unwrap()
        });
        if !matches!(kind, Base::Head | Base::Index) {
            assert!(accept.disabled_reason.is_some());
        }
        assert_eq!(snapshot(), before);
    }
    command(&mut a, "review.show.original");
    assert!(a.install_editor(Origin::Files, path, None, false, false));
    let s = session(&mut a);
    assert_eq!(s.review_view.view, View::Final);
    assert_eq!(s.review_view.base_kind, Base::Head);
}
