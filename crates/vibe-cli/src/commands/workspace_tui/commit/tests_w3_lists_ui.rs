#![deny(unsafe_code)]
use super::list_actions::{Destination, Target};
use super::tests::{fixture, key, render};
use super::tests_w2b::{deliver, harness, next, select};
use super::*;
use ratatui_crossterm::crossterm::event::{KeyCode as K, KeyModifiers as M};
use vibe_wt::git_client::ChangelistStore;

fn hit(s: &mut CommitScreenState, k: K) {
    key(s, k, M::NONE);
}
fn type_text(s: &mut CommitScreenState, text: &str) {
    for c in text.chars() {
        hit(s, K::Char(c));
    }
}
fn create(s: &mut CommitScreenState) {
    hit(s, K::F(6));
    assert!(matches!(s.overlay, Some(Overlay::Move(..))));
    assert!(render(s, UiLang::En, 130, 36, "Ctrl+S").contains("Create new changelist"));
    hit(s, K::Down);
    hit(s, K::Enter);
    assert!(matches!(s.overlay, Some(Overlay::CreateMove(..))));
    type_text(s, "Docs");
}
#[test]
fn file_batch_and_untracked_create_and_move() {
    for (path, batch) in [("a.txt", false), ("new.txt", false), ("a.txt", true)] {
        let d = fixture();
        let root = d.path();
        let (mut s, rx) = harness(root);
        select(&mut s, path, None);
        if batch {
            s.mark_paths(&["a.txt".into(), "src/auth.rs".into()], None, true);
            deliver(&mut s, next(&rx)).unwrap();
        }
        create(&mut s);
        hit(&mut s, K::Enter);
        deliver(&mut s, next(&rx)).unwrap();
        let snapshot = load(root).unwrap();
        let docs = snapshot
            .lists
            .lists
            .iter()
            .find(|l| l.name == "Docs")
            .unwrap();
        assert!(docs.paths.contains(&path.to_string()), "{:?}", docs.paths);
        assert_eq!(docs.paths.len(), if batch { 2 } else { 1 });
        assert_eq!(docs.paths.iter().any(|p| p == "src/auth.rs"), batch);
    }
}
#[test]
fn rejects_reserved_names_and_carries_comment() {
    let d = fixture();
    let (mut s, rx) = harness(d.path());
    select(&mut s, "a.txt", None);
    create(&mut s);
    for name in ["DEFAULT", "Changes", "иЗмЕнения"] {
        let Some(Overlay::CreateMove(f, _)) = &mut s.overlay else {
            panic!()
        };
        f.name = name.into();
        hit(&mut s, K::Enter);
        assert!(rx.try_recv().is_err());
    }
    let Some(Overlay::CreateMove(f, _)) = &mut s.overlay else {
        panic!()
    };
    f.name = "Docs".into();
    hit(&mut s, K::Tab);
    type_text(&mut s, "Draft");
    hit(&mut s, K::Enter);
    assert!(
        matches!(next(&rx).command,Command::Mutate{operation:Mutation::Move(Destination::New{comment,..},_),..} if comment=="Draft")
    );
}
fn focus_change(s: &mut CommitScreenState) {
    select(s, "src/auth.rs", None);
    s.focus = CommitFocus::Diff;
    let v = s.diff.as_mut().unwrap().view.get_mut();
    v.cursor = v
        .projection
        .rows
        .iter()
        .position(|row| matches!(row, dv::DiffRow::HunkHeader(_)))
        .unwrap();
}
#[test]
fn diff_hunk_and_expanded_lines_are_distinct_targets() {
    let d = fixture();
    let (mut s, rx) = harness(d.path());
    focus_change(&mut s);
    hit(&mut s, K::Char('s'));
    assert!(s.expanded_hunks.contains(&("src/auth.rs".into(), 0)));
    hit(&mut s, K::F(6));
    assert!(
        matches!(&s.overlay,Some(Overlay::Move(_,Target::Changes(k))) if k.len()==1 && k[0].lines.is_empty())
    );
    hit(&mut s, K::Esc);
    s.toggle_diff_item(DiffItem::RawLine {
        hunk_index: 0,
        raw_line_index: 0,
    });
    deliver(&mut s, next(&rx)).unwrap();
    hit(&mut s, K::F(6));
    assert!(
        matches!(&s.overlay,Some(Overlay::Move(_,Target::Changes(k))) if k.len()==1 && k[0].lines.len()==1)
    );
}
#[test]
fn diff_create_moves_exact_hunk() {
    let d = fixture();
    let (mut s, rx) = harness(d.path());
    focus_change(&mut s);
    let anchor = s.diff_key.as_ref().unwrap().edits[0].key.anchor.clone();
    create(&mut s);
    hit(&mut s, K::Enter);
    deliver(&mut s, next(&rx)).unwrap();
    let lists = load(d.path()).unwrap().lists;
    assert_eq!(
        lists.lists.iter().find(|l| l.name == "Docs").unwrap().hunks,
        vec![anchor]
    );
}
#[test]
fn active_only_on_header_and_literal_in_message() {
    let d = fixture();
    let root = d.path();
    let store = ChangelistStore::new(root.join(".git"));
    let id = load(root).unwrap().place_id;
    let docs = store.create(&id, "Docs").unwrap();
    let (mut s, rx) = harness(root);
    select(&mut s, "a.txt", None);
    hit(&mut s, K::Char('s'));
    assert!(rx.try_recv().is_err());
    s.cursor = s
        .rows()
        .iter()
        .position(|r| r.list.as_ref() == Some(&docs.id) && r.depth == 0)
        .unwrap();
    assert!(render(&s, UiLang::En, 130, 36, "Ctrl+S").contains("set active"));
    s.focus = CommitFocus::Message;
    hit(&mut s, K::Char('s'));
    assert_eq!(s.message.text(), "s");
    s.focus = CommitFocus::Tree;
    hit(&mut s, K::Char('s'));
    deliver(&mut s, next(&rx)).unwrap();
    let p = store.read_place(&id).unwrap();
    assert_eq!(p.active_id, docs.id);
    assert!(
        p.lists
            .iter()
            .find(|l| l.id == docs.id)
            .unwrap()
            .hunks
            .is_empty()
    );
}
