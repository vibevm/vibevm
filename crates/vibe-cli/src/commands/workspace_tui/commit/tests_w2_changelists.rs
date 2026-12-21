#![deny(unsafe_code)]
use super::tests::{fixture, git, key, render};
use super::tests_w2b::{deliver, harness, next, select};
use super::*;
use ratatui_crossterm::crossterm::event::{KeyCode as K, KeyModifiers as M};
use std::fs;
use vibe_wt::git_client::ChangelistStore;

fn text(lines: &[usize]) -> String {
    (1..=55)
        .map(|i| format!("{}line {i}\n", if lines.contains(&i) { "*" } else { "" }))
        .collect()
}
fn changes(lines: &[usize]) -> tempfile::TempDir {
    let dir = fixture();
    let root = dir.path();
    fs::write(root.join("a.txt"), text(&[])).unwrap();
    git(root, &["add", "-u"]);
    git(root, &["commit", "-qm", "base"]);
    fs::write(root.join("a.txt"), text(lines)).unwrap();
    dir
}
fn split() -> tempfile::TempDir {
    let dir = changes(&[12, 40]);
    let root = dir.path();
    git(root, &["add", "a.txt"]);
    let s = load(root).unwrap();
    let store = ChangelistStore::new(root.join(".git"));
    let docs = store.create(&s.place_id, "Docs").unwrap();
    let keys = s.files["a.txt"]
        .iter()
        .map(|e| e.key.anchor.clone())
        .collect::<Vec<_>>();
    store
        .reconcile_place_after_write(&s.place_id, &["a.txt".into()], &keys)
        .unwrap();
    store.move_hunks(&s.place_id, &docs.id, &keys[1..]).unwrap();
    dir
}
#[test]
fn split_rows_count_and_diff_ownership() {
    let dir = split();
    let (mut s, _) = harness(dir.path());
    let english = render(&s, UiLang::En, 190, 36, "Ctrl+S");
    assert_eq!(
        english.matches("a.txt (1 of 2 hunks)").count(),
        2,
        "{english}"
    );
    assert_eq!(
        render(&s, UiLang::Ru, 190, 36, "Ctrl+S")
            .matches("a.txt (1 из 2 кусков)")
            .count(),
        2
    );
    let mut keys = vec![];
    for (i, row) in s
        .rows()
        .iter()
        .enumerate()
        .filter(|(_, r)| r.path.as_deref() == Some("a.txt"))
    {
        s.cursor = i;
        s.diff_key = s.current_diff_key();
        keys.push(s.diff_key.clone().unwrap());
        assert_eq!(
            s.owned("a.txt", 0),
            row.list.as_deref() == Some(DEFAULT_CHANGELIST_ID)
        );
        assert_ne!(s.owned("a.txt", 0), s.owned("a.txt", 1));
    }
    assert_ne!(keys[0], keys[1]);
}
#[test]
fn d5_refresh_and_submit_drift() {
    let dir = changes(&[20, 45]);
    let root = dir.path();
    let (mut s, rx) = harness(root);
    select(&mut s, "a.txt", None);
    s.toggle_diff_item(DiffItem::HunkHeader { hunk_index: 0 });
    deliver(&mut s, next(&rx)).unwrap();
    let guard = s.selection_guard(&s.selection).unwrap();
    fs::write(root.join("a.txt"), text(&[6, 20, 45])).unwrap();
    assert!(guard.validate(root).is_err());
    let (mut reopened, _) = harness(root);
    reopened.restore_marks();
    assert!(!reopened.line_selected("a.txt", 0, 0));
    assert!(reopened.line_selected("a.txt", 1, 0));
    assert!(!reopened.line_selected("a.txt", 2, 0));
}
#[test]
fn q4_target_staged_only_unmarkable_and_foreign_preserved() {
    let dir = split();
    let root = dir.path();
    let (mut s, rx) = harness(root);
    s.restore_marks();
    assert!(s.line_selected("a.txt", 0, 0));
    assert!(!s.line_selected("a.txt", 1, 0));
    key(&mut s, K::Char(' '), M::NONE);
    deliver(&mut s, next(&rx)).unwrap();
    assert!(!s.line_selected("a.txt", 0, 0));
    key(&mut s, K::Char(' '), M::NONE);
    deliver(&mut s, next(&rx)).unwrap();
    execute(
        root,
        Command::RunCommitExt {
            guard: s.selection_guard(&s.selection),
            exact: false,
            selection: s.selection.clone(),
            known_paths: s.all_paths(),
            opts: SelectiveCommitOptions::new("target"),
            expected_amend: None,
        },
    )
    .unwrap();
    assert_eq!(git(root, &["show", "HEAD:a.txt"]), text(&[12]).trim());
    assert_eq!(git(root, &["show", ":a.txt"]), text(&[12, 40]).trim());
}
#[test]
fn ctrl_k_seeds_once_and_never_replaces_a_draft() {
    let dir = changes(&[20, 45]);
    let (mut s, rx) = harness(dir.path());
    s.snapshot.as_mut().unwrap().lists.lists[0].comment = "from list".into();
    key(&mut s, K::Char('k'), M::CONTROL);
    assert!(s.selection.is_selected("a.txt"));
    assert_eq!(s.message.text(), "from list");
    key(&mut s, K::Esc, M::NONE);
    key(&mut s, K::Char('n'), M::NONE);
    deliver(&mut s, next(&rx)).unwrap();
    s.snapshot = Some(load(dir.path()).unwrap());
    s.restore_marks();
    key(&mut s, K::Char('k'), M::CONTROL);
    assert!(!s.selection.is_selected("a.txt"));
    let (mut draft, _) = harness(dir.path());
    draft.message.insert("draft");
    draft.snapshot.as_mut().unwrap().lists.lists[0].comment = "ignored".into();
    draft.restore_marks();
    assert_eq!(draft.message.text(), "draft");
}

#[test]
fn split_headers_identify_both_owners_and_stage_at_eighty_columns() {
    use crate::commands::tree::tui::theme::PaletteName;
    use ratatui_core::{buffer::Buffer, layout::Rect};
    let dir = split();
    let (mut s, _) = harness(dir.path());
    super::tests_w2b::select(&mut s, "a.txt", None);
    for tier in [Tier::T3, Tier::T0] {
        let area = Rect::new(0, 0, 80, 24);
        let mut buf = Buffer::empty(area);
        s.draw(
            area,
            &mut buf,
            &Theme::new(PaletteName::MisanthropicDark, tier),
            UiLang::Ru,
            "Ctrl+S",
        );
        let lines = (0..24)
            .map(|y| (0..80).map(|x| buf[(x, y)].symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n");
        for part in [
            "[1] Изменения в индексе",
            "[2] Docs в индексе",
            "[1] акт.",
            "F6: в список",
        ] {
            assert!(
                lines.to_lowercase().contains(&part.to_lowercase()),
                "missing {part}: {lines}"
            );
        }
    }
}
