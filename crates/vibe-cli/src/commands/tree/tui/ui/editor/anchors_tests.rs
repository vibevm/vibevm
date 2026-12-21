#![deny(unsafe_code)]
use super::super::MarkdownEditor;
use super::{SelectionSet, TextDocument, anchors::*, anchors_l2_l3::*};
use crate::commands::tg_i18n::UiLang;
use Bias::*;
use Shifted::*;
use Unit::*;
use ropey::Rope;
use std::ops::Range;

const INNER: (Bias, Bias) = (Right, Left);

#[test]
fn edit_constructor_matches_three_field_seam() {
    let mut d = doc("abcd");
    replace(&mut d, 1..3, "");
    let edit = Edit::new(d.edits_since(0).unwrap()[0].rec);
    let Edit {
        rec,
        undo_of,
        moved,
    } = edit;
    assert!(std::ptr::eq(rec, edit.rec) && undo_of.is_none() && moved.is_none());
    assert_eq!(shift(3..4, Chars, INNER, &edit), Live(1..2));
    assert_eq!(
        shift(1..3, Chars, INNER, &edit),
        Deleted { at: 1, version: 1 }
    );
}

#[test]
fn durable_marks_reopen_after_external_edits_and_rename() {
    use super::anchors_store::*;
    use std::{fs, process::Command};
    use vibe_wt::{
        WtEnv,
        marks::{DocKey, MarkId, PersistentMarkStore, StoredMarkKind, StoredMarkRecord},
    };
    for git in [true, false] {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let mut env = WtEnv::empty();
        env.xdg_data_home = Some(root.join("data"));
        let json = if git {
            assert!(
                Command::new("git")
                    .args(["init", "-q"])
                    .current_dir(&root)
                    .status()
                    .unwrap()
                    .success()
            );
            root.join(".git/vwt/marks/marks.json")
        } else {
            env.vwt_data_dir().unwrap().join("marks/nogit/marks.json")
        };
        let key = |name: &str| {
            if git {
                DocKey::Git {
                    place_id: "main".into(),
                    rel_path: name.into(),
                }
            } else {
                DocKey::Standalone {
                    canonical_path: root.join(name).to_str().unwrap().into(),
                }
            }
        };
        let path = root.join("notes.txt");
        let old = key("notes.txt");
        let new = key("renamed.txt");
        let before = "obsolete\ncontext\nЯ TOKEN=private🚀\nfollowing\nend\n";
        let after = "first\nsecond\ncontext\nЯ TOKEN=private🚀\nfollowing\nlast\nextra\n";
        let target = "private🚀";
        fs::write(&path, before).unwrap();
        let original = doc(&fs::read_to_string(&path).unwrap());
        let start = before.find(target).unwrap();
        let mut fingerprint =
            stored_fingerprint(original.rope(), start..start + target.len(), Bytes, INNER);
        fingerprint.snippet = Some(target.into());
        fingerprint.struct_path = "TOKEN".into();
        let id = MarkId::generate().unwrap();
        let store = PersistentMarkStore::discover_for_path(&path, &env).unwrap();
        MarkStore::put(
            &store,
            StoredMarkRecord {
                id: id.clone(),
                doc: old.clone(),
                kind: StoredMarkKind::Bookmark,
                fingerprint,
                note: Some(r#"{"slot":2}"#.into()),
                updated_epoch_ms: 42,
            },
        )
        .unwrap();
        let check_disk = || {
            let raw = fs::read_to_string(&json).unwrap();
            assert_eq!(
                serde_json::from_str::<serde_json::Value>(&raw).unwrap()["schema"],
                1
            );
            for token in ["private", "TOKEN", "context", "following", "🚀"] {
                assert!(!raw.contains(token));
            }
        };
        check_disk();
        fs::write(&path, after).unwrap();
        let current = doc(&fs::read_to_string(&path).unwrap());
        let store = PersistentMarkStore::discover_for_path(&path, &env).unwrap();
        let p = after.find(target).unwrap();
        for (base, unit, expected) in [
            (None, Bytes, p..p + target.len()),
            (
                Some(original.rope()),
                Chars,
                after[..p].chars().count()..after[..p].chars().count() + target.chars().count(),
            ),
        ] {
            let mut set = AnchorSet::new(current.version());
            let mark = restore_marks(&store, &old, current.rope(), base, unit, &mut set)
                .unwrap()
                .pop()
                .unwrap();
            assert_eq!(mark.record.id, id);
            assert_eq!(mark.resolution, ResolvedAnchor::Shifted(expected.clone()));
            let entry = set.get(mark.handle.unwrap()).unwrap();
            assert_eq!(
                (&entry.range, entry.unit, entry.bias),
                (&expected, unit, INNER)
            );
            if base.is_some() {
                assert!(
                    store
                        .update_fingerprint(&id, mark.refresh.unwrap())
                        .unwrap()
                );
            }
        }
        fs::rename(&path, root.join("renamed.txt")).unwrap();
        assert_eq!(rename_doc_marks(&store, &old, &new).unwrap(), 1);
        assert!(store.list(&old).unwrap().is_empty());
        let mut set = AnchorSet::new(current.version());
        let restored = restore_marks(&store, &new, current.rope(), None, Bytes, &mut set).unwrap();
        assert_eq!(restored.len(), 1);
        assert_eq!(
            restored[0].resolution,
            ResolvedAnchor::Exact(p..p + target.len())
        );
        assert!(restored[0].refresh.is_none());
        assert_eq!(restored[0].record.note.as_deref(), Some(r#"{"slot":2}"#));
        assert_eq!(restored[0].record.kind, StoredMarkKind::Bookmark);
        check_disk();
        MarkStore::remove(&store, &id).unwrap();
        assert!(store.list(&new).unwrap().is_empty());
    }
}
fn doc(s: &str) -> TextDocument {
    TextDocument::from_verbatim_str(s, Some("notes".into()), 100)
}
fn replace(doc: &mut TextDocument, r: Range<usize>, s: &str) {
    let p = SelectionSet::point(r.start);
    doc.replace_range(r, s, p.clone(), p, "edit");
}
#[test]
fn insertion_boundaries_utf8_and_crlf() {
    let mut d = doc("Я\r\n🚀!");
    replace(&mut d, 3..3, "ю😀");
    let e = d.edits_since(0).unwrap()[0];
    for (unit, a, c) in [(Bytes, 4, 10), (Chars, 3, 5)] {
        assert_eq!(shift(a..a, unit, INNER, &e), Live(c..c));
        assert_eq!(shift(a..a, unit, (Left, Right), &e), Live(a..a));
        assert_eq!(shift(a..a + 1, unit, INNER, &e), Live(c..c + 1));
        assert_eq!(shift(a..a + 1, unit, (Left, Right), &e), Live(a..c + 1));
        assert_eq!(shift(0..a, unit, INNER, &e), Live(0..a));
        assert_eq!(shift(0..a, unit, (Left, Right), &e), Live(0..c));
    }
}
#[test]
fn replacement_clips_and_detaches_including_same_size() {
    for s in ["", "XY", "xyz"] {
        let mut d = doc("01234567");
        replace(&mut d, 2..5, s);
        let e = d.edits_since(0).unwrap()[0];
        let c = 2 + s.len();
        let f = |r, b| shift(r, Chars, (b, b), &e);
        let gone = Deleted { at: 2, version: 1 };
        assert_eq!(f(0..1, Right), Live(0..1));
        assert_eq!(f(6..8, Left), Live(c + 1..c + 3));
        assert_eq!(f(1..4, Right), Live(1..2));
        assert_eq!(f(4..7, Left), Live(c..c + 2));
        assert_eq!(f(1..7, Left), Live(1..c + 2));
        assert_eq!(f(2..2, Left), Live(2..2));
        assert_eq!(f(2..2, Right), gone);
        assert_eq!(f(5..5, Left), gone);
        assert_eq!(f(5..5, Right), Live(c..c));
        assert_eq!(f(6..6, Left), Live(c + 1..c + 1));
        assert_eq!(f(3..3, Left), gone);
        assert_eq!(f(2..5, Left), gone);
        assert_eq!(f(3..4, Right), gone);
        let hint = MoveHint { from: 2..5, to: 0 };
        assert_eq!(
            shift(
                3..4,
                Bytes,
                INNER,
                &Edit {
                    moved: Some(&hint),
                    ..e
                }
            ),
            Live(1..2)
        );
    }
}
#[test]
fn undo_identity_tracks_each_application() {
    let mut d = doc("aЯ😀b");
    replace(&mut d, 0..0, "+");
    let mut reg = AnchorRegistry::new(1);
    let id = reg.insert(2..8, Bytes, INNER);
    replace(&mut d, 2..4, "");
    for version in [2, 4] {
        if version == 4 {
            d.redo().unwrap();
        }
        assert!(reg.sync(&d));
        assert_eq!(d.splice_undo_of(version), None);
        assert_eq!(
            reg.get(id).unwrap().state,
            AnchorState::Deleted { at: 2, version }
        );
        d.undo().unwrap();
        assert_eq!(d.splice_undo_of(version + 1), Some(version));
        assert!(reg.sync(&d));
        assert_eq!(reg.get(id).unwrap().state, AnchorState::Live);
        assert_eq!(reg.get(id).unwrap().range, 2..8);
    }
}
#[test]
fn missing_history_never_replays_a_suffix() {
    for count in [1, 65] {
        let mut d = doc("a");
        let mut reg = AnchorRegistry::default();
        let id = reg.insert(0..1, Chars, INNER);
        let s = "x".repeat(if count == 1 { 65537 } else { 1 });
        for _ in 0..count {
            replace(&mut d, 0..0, &s);
        }
        assert!(d.edits_since(0).is_none());
        assert!(!reg.sync(&d));
        replace(&mut d, 0..0, "a");
        assert!(reg.sync(&d));
        assert_eq!(reg.get(id).unwrap().state, AnchorState::NeedsRemap);
        assert_eq!(reg.get(id).unwrap().range, 0..1);
    }
}
#[test]
fn markdown_editor_unnamed_and_clone_match_file_journal() {
    let mut md = MarkdownEditor::new("", "", UiLang::En);
    let mut file = doc("");
    md.handle_paste("Я😀");
    replace(&mut file, 0..0, "Я😀");
    for d in [md.document(), md.clone().document(), &file] {
        let mut reg = AnchorRegistry::default();
        let id = reg.insert(0..0, Bytes, INNER);
        assert!(reg.sync(d));
        assert_eq!(reg.get(id).unwrap().range, 6..6);
    }
    md.undo();
    md.redo();
    md.undo();
    assert_eq!(md.document().splice_undo_of(4), Some(3));
}
#[test]
fn ten_thousand_line_shift_smoke() {
    let mut d = doc(&"x\n".repeat(10_000));
    replace(&mut d, 0..0, "🚀");
    let e = d.edits_since(0).unwrap()[0];
    let start = std::time::Instant::now();
    for i in 0..10_000 {
        let p = i * 2;
        assert_eq!(
            shift(p..p + 1, Bytes, INNER, std::hint::black_box(&e)),
            Live(p + 4..p + 5)
        );
    }
    assert!(start.elapsed().as_secs() < 5);
}
fn fp(text: &Rope, r: Range<usize>) -> AnchorFingerprint {
    compute_fingerprint(r, Chars, INNER, text, &FpCtx::default())
}
#[test]
fn exact_sha_and_structural_resolver_precede_scan() {
    let old = Rope::from_str("Я\r\n🚀");
    let f = compute_fingerprint(
        4..8,
        Bytes,
        INNER,
        &old,
        &FpCtx {
            struct_path: Some("node"),
            ..Default::default()
        },
    );
    assert!(f.snippet.is_none());
    assert_eq!(
        resolve_l3(&f, &old, Some(&|_, _| panic!()), None),
        ResolvedAnchor::Exact(4..8)
    );
    let new = Rope::from_str("Я\n🚀");
    assert_eq!(
        resolve_l3(
            &f,
            &new,
            None,
            Some(&|path, unit| {
                assert_eq!(path, "node");
                assert_eq!(unit, Bytes);
                Some(0..2)
            })
        ),
        ResolvedAnchor::Shifted(0..2)
    );
    assert_eq!(
        resolve_l3(&f, &new, None, None),
        ResolvedAnchor::Shifted(3..7)
    );
}
#[test]
fn l2_context_and_modified_blocks() {
    let old = Rope::from_str("a\nb\ntarget\nc");
    let f = fp(&old, 4..10);
    for (s, p) in [
        ("z\na\nb\ntarget\nc", 6),
        ("b\ntarget\nc", 2),
        ("z\ntarget\ny", 2),
    ] {
        let new = Rope::from_str(s);
        assert_eq!(
            resolve_l3(
                &f,
                &new,
                Some(&|sha, _| {
                    assert_eq!(sha, &f.file_sha256);
                    Some(old.clone())
                }),
                None
            ),
            ResolvedAnchor::Shifted(p..p + 6)
        );
    }
    assert!(matches!(
        remap_l2(&f, &old, &Rope::from_str("a\nb\nchange\nc")),
        ResolvedAnchor::Uncertain(_)
    ));
    assert_eq!(
        remap_l2(&f, &old, &Rope::from_str("a\nb\nc")),
        ResolvedAnchor::Lost { line_hint: 2 }
    );
}
#[test]
fn cold_start_distinguishes_duplicates_context_loss_and_large_files() {
    let old = Rope::from_str("a\ntarget\nc");
    let f = fp(&old, 2..8);
    let resolve = |s: &str| resolve_l3(&f, &Rope::from_str(s), None, None);
    assert_eq!(
        resolve("target\na\ntarget\nc"),
        ResolvedAnchor::Shifted(9..15)
    );
    assert!(matches!(
        resolve("target\nx\ntarget"),
        ResolvedAnchor::Uncertain(_)
    ));
    assert_eq!(resolve("a\nc"), ResolvedAnchor::Lost { line_hint: 1 });
    for prefix in ["a".repeat(512 * 1024), "x\n".repeat(10_001)] {
        let new = Rope::from_str(&format!("{prefix}\ntarget"));
        let p = prefix.len() + 1;
        assert_eq!(
            resolve_l3(&f, &new, Some(&|_, _| panic!()), None),
            ResolvedAnchor::Shifted(p..p + 6)
        );
    }
}
