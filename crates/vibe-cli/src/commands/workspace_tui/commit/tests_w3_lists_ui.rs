#![deny(unsafe_code)]
use super::list_actions::Target;
use super::tests::{fixture, key, render};
use super::tests_w2b::{deliver, harness, next, select};
use super::*;
use ratatui_crossterm::crossterm::event::{KeyCode as K, KeyModifiers as M};
use vibe_wt::git_client::ChangelistStore;

// Measure the mutation before a separate snapshot refresh can reanchor the checkout.
fn published(s: &CommitScreenState) -> PlaceChangelists {
    ChangelistStore::new(s.root.as_ref().unwrap().join(".git"))
        .read_place(&s.snapshot.as_ref().unwrap().place_id)
        .unwrap()
}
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
        let before = load(root).unwrap().lists.revision;
        create(&mut s);
        hit(&mut s, K::Enter);
        deliver(&mut s, next(&rx)).unwrap();
        assert_eq!(published(&s).revision, before + 1);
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
    let before = load(d.path()).unwrap().lists.revision;
    deliver(&mut s, next(&rx)).unwrap();
    assert_eq!(published(&s).revision, before + 1);
    deliver(&mut s, next(&rx)).unwrap();
    let lists = &s.snapshot.as_ref().unwrap().lists;
    let docs = lists.lists.iter().find(|l| l.name == "Docs").unwrap();
    assert_eq!(docs.comment, "Draft");
    assert_eq!(docs.paths, ["a.txt"]);
    s.cursor = s
        .rows()
        .iter()
        .position(|r| r.depth == 0 && r.list.as_ref() == Some(&docs.id))
        .unwrap();
    hit(&mut s, K::Char('s'));
    while let Ok(job) = rx.try_recv() {
        deliver(&mut s, job).unwrap();
    }
    assert_eq!(
        s.snapshot.as_ref().unwrap().lists.active_id,
        published(&s)
            .lists
            .iter()
            .find(|l| l.name == "Docs")
            .unwrap()
            .id
    );
    key(&mut s, K::Char('k'), M::CONTROL);
    assert_eq!(s.message.text(), "Draft");
}
#[test]
fn split_file_moves_only_focused_hunk_in_one_generation() {
    use super::tests::git;
    let d = fixture();
    let root = d.path();
    let path = root.join("src/auth.rs");
    let text = |edited: bool| {
        (1..=60)
            .map(|i| {
                format!(
                    "{}line {i}\n",
                    if edited && [12, 28, 40].contains(&i) {
                        "*"
                    } else {
                        ""
                    }
                )
            })
            .collect::<String>()
    };
    std::fs::write(&path, text(false)).unwrap();
    git(root, &["add", "src/auth.rs"]);
    git(root, &["commit", "-qm", "base"]);
    std::fs::write(&path, text(true)).unwrap();
    let snapshot = load(root).unwrap();
    let keys: Vec<_> = snapshot.files["src/auth.rs"]
        .iter()
        .map(|e| e.key.anchor.clone())
        .collect();
    let docs = vibe_wt::git_client::move_to_changelist(
        root,
        &snapshot.place_id,
        "Docs",
        Some(""),
        &[],
        &keys[2..],
    )
    .unwrap();
    let (mut s, rx) = harness(root);
    focus_change(&mut s);
    let before = s.snapshot.as_ref().unwrap().lists.revision;
    hit(&mut s, K::F(6));
    hit(&mut s, K::Down);
    hit(&mut s, K::Enter);
    deliver(&mut s, next(&rx)).unwrap();
    assert_eq!(published(&s).revision, before + 1);
    deliver(&mut s, next(&rx)).unwrap();
    let snapshot = s.snapshot.as_ref().unwrap();
    let edits = &snapshot.files["src/auth.rs"];
    assert_eq!(edits[0].owner, docs.target_id);
    assert_eq!(edits[1].owner, DEFAULT_CHANGELIST_ID);
    assert_eq!(edits[2].owner, docs.target_id);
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

#[test]
fn six_roles_and_ascii_slots() {
    use crate::commands::tree::tui::theme::PaletteName;
    use ratatui_core::{buffer::Buffer, layout::Rect, style::Color};
    let d = fixture();
    let root = d.path();
    let store = ChangelistStore::new(root.join(".git"));
    let id = load(root).unwrap().place_id;
    for i in 2..=6 {
        store.create(&id, &format!("List {i}")).unwrap();
    }
    let (mut s, _) = harness(root);
    s.cursor = 1;
    let area = Rect::new(0, 0, 180, 48);
    for tier in [Tier::T3, Tier::T2, Tier::T1, Tier::T0] {
        let theme = Theme::new(PaletteName::MisanthropicDark, tier);
        let mut buf = Buffer::empty(area);
        s.draw(area, &mut buf, &theme, UiLang::En, "Ctrl+S");
        for i in 1..=6 {
            let tag = format!("[{i}]");
            let (x, y) = (0..area.height)
                .find_map(|y| {
                    let text = (0..area.width / 2)
                        .map(|x| buf[(x, y)].symbol())
                        .collect::<String>();
                    text.find(&tag)
                        .map(|b| (text[..b].chars().count() as u16, y))
                })
                .unwrap_or_else(|| panic!("missing {tag}"));
            assert_eq!(
                buf[(x, y)].fg,
                if tier == Tier::T0 {
                    Color::Reset
                } else {
                    theme.changelist_color(i)
                }
            );
        }
    }
}
#[test]
fn inactive_edit_is_inline_only() {
    let d = fixture();
    let root = d.path();
    let store = ChangelistStore::new(root.join(".git"));
    let id = load(root).unwrap().place_id;
    let docs = store.create(&id, "Docs").unwrap();
    store
        .move_paths(&id, &docs.id, &["src/auth.rs".into()])
        .unwrap();
    let _baseline = load(root).unwrap();
    std::fs::write(root.join("src/auth.rs"), "edited again\n").unwrap();
    let (s, _) = harness(root);
    for (lang, text) in [
        (UiLang::Ru, "правка в неактивном списке"),
        (UiLang::En, "edited in inactive list"),
    ] {
        let frame = render(&s, lang, 200, 40, "Ctrl+S");
        assert!(frame.contains(text), "{frame}");
    }
    for (width, height) in [(120, 36), (80, 24)] {
        let frame = render(&s, UiLang::Ru, width, height, "Ctrl+S");
        assert!(
            frame
                .lines()
                .any(|line| line.contains("[2]") && line.contains("Docs")),
            "{frame}"
        );
    }
    assert!(s.overlay.is_none());
}
#[test]
fn split_cursor_keeps_path_and_move_is_default() {
    use super::tests::git;
    use crate::commands::tree::tui::theme::PaletteName;
    use ratatui_core::{buffer::Buffer, layout::Rect};
    let d = fixture();
    let root = d.path();
    let path = root.join("a.rs");
    let base = (0..35).map(|i| format!("line {i}\n")).collect::<String>();
    std::fs::write(&path, &base).unwrap();
    git(root, &["add", "a.rs"]);
    git(root, &["commit", "-qm", "base"]);
    std::fs::write(&path, base.replace("line 10", "a").replace("line 25", "b")).unwrap();
    let snap = load(root).unwrap();
    vibe_wt::git_client::move_to_changelist(
        root,
        &snap.place_id,
        "Docs",
        Some(""),
        &[],
        &[snap.files["a.rs"][1].key.anchor.clone()],
    )
    .unwrap();
    let (mut s, _rx) = harness(root);
    select(&mut s, "a.rs", None);
    s.focus = CommitFocus::Tree;
    let area = Rect::new(0, 0, 80, 24);
    let mut buf = Buffer::empty(area);
    s.draw(
        area,
        &mut buf,
        &Theme::new(PaletteName::MisanthropicDark, Tier::T0),
        UiLang::Ru,
        "Ctrl+S",
    );
    let rows: Vec<String> = (0..24)
        .map(|y| (0..80).map(|x| buf[(x, y)].symbol()).collect())
        .collect();
    assert!(
        rows.iter()
            .any(|l| l.contains('>') && l.contains("a.rs (1/2)")),
        "{}",
        rows.join("\n")
    );
    hit(&mut s, K::F(6));
    assert!(matches!(s.overlay, Some(Overlay::Move(..))));
    let theme = Theme::default();
    let area = Rect::new(0, 0, 120, 36);
    let mut buf = Buffer::empty(area);
    s.draw_overlay(area, &mut buf, &theme, UiLang::Ru);
    let layout = s.modal_layout.borrow();
    let buttons = &layout.as_ref().unwrap().buttons;
    assert_eq!(buttons.len(), 2);
    for (i, rect) in buttons.iter().enumerate() {
        for x in rect.x..rect.right() {
            assert_eq!(
                Some(buf[(x, rect.y)].bg) == theme.button_focused().bg,
                i == 1
            );
        }
    }
}
#[test]
fn banner_uses_report_not_hook_stdout() {
    use vibe_wt::git_client::{IndexMergeReport, IndexMergeStatus};
    let mut s = CommitScreenState::default();
    s.accept_response(Response {
        generation: s.generation,
        mutation: true,
        commit: true,
        result: Ok(Reply::CommittedExt(SelectiveCommitExtReport {
            commit_oid: Some("1234567890abcdef".into()),
            branch: Default::default(),
            preserved_paths: vec!["c".into()],
            previous_head_oid: None,
            backup_ref: None,
            op_id: None,
            committed_paths: vec!["a".into(), "b".into()],
            affected_children: vec![],
            amended: false,
            dry_run: false,
            hook_output: "untrusted hook stdout".into(),
            index_merge: Some(IndexMergeReport {
                status: IndexMergeStatus::Clean,
                base: None,
                candidate: String::new(),
                absorbed: vec![],
                preserved: vec!["c".into()],
                conflicts: vec![],
            }),
        })),
    });
    let status = s.notice.as_deref().unwrap();
    assert_eq!(status, "Commit 1234567890ab · 2 files · index preserved");
    assert_eq!(
        s.status_notice(status, UiLang::Ru),
        "Коммит 1234567890ab · 2 файл. · индекс сохранён"
    );
}

#[test]
fn focused_list_contrast_across_palettes() {
    use crate::commands::tree::tui::theme::{PaletteName, Rgb, tier::indexed_rgb};
    use ratatui_core::{buffer::Buffer, layout::Rect, style::Color};
    fn luminance(c: Color) -> f64 {
        let Rgb(r, g, b) = match c {
            Color::Rgb(r, g, b) => Rgb(r, g, b),
            Color::Indexed(i) => indexed_rgb(i),
            _ => panic!("unexpected {c:?}"),
        };
        let linear = |v: u8| {
            let v = f64::from(v) / 255.;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
    }
    let d = fixture();
    let (mut s, _) = harness(d.path());
    s.cursor = 0;
    s.focus = CommitFocus::Tree;
    let area = Rect::new(0, 0, 80, 24);
    for name in PaletteName::ALL {
        for tier in [Tier::T3, Tier::T2] {
            let theme = Theme::new(name, tier);
            let mut buf = Buffer::empty(area);
            s.draw(area, &mut buf, &theme, UiLang::En, "Ctrl+S");
            let pos = area
                .positions()
                .find(|p| buf[*p].symbol() == "[" && buf[(p.x + 1, p.y)].symbol() == "1")
                .unwrap();
            let cell = &buf[pos];
            let (f, b) = (luminance(cell.fg), luminance(cell.bg));
            assert!(
                (f.max(b) + 0.05) / (f.min(b) + 0.05) >= 3.,
                "{name:?} {tier:?}"
            );
        }
    }
}
