#![deny(unsafe_code)]
use super::{SelectionSet, TextDocument, line_map::*, line_map_service::*};
use LineMapHunkKind::*;
use std::{
    fs,
    process::Command,
    time::{Duration, Instant},
};

fn map(old: &str, new: &str) -> LineMap {
    let base = CompareBase::default();
    let key = LineMapKey::new(1, 0, &base, 0);
    LineMap::compute(base, key, old, new, false)
}
#[test]
fn pairs_gaps_and_navigation() {
    let m = map("a\nb\nc\nd\ne\nf\n", "x\na\nB\nc\ne\n");
    assert_eq!(
        m.change_lines(),
        [
            (0, Added),
            (2, Modified),
            (3, DeletedBetween),
            (4, DeletedBetween)
        ]
    );
    assert_eq!(m.old_to_new(0), Some(1));
    assert_eq!(m.new_to_old(0), None);
    assert_eq!(m.old_to_new(1), Some(2));
    assert_eq!(m.new_to_old(2), Some(1));
    assert_eq!(m.old_to_new(3), None);
    assert_eq!(m.old_to_new_nearest(3), 3);
    assert_eq!(m.new_to_old_nearest(0), 0);
    assert_eq!(m.hunk_at_new_line(4).unwrap().new_bytes, 10..10);
    assert_eq!(m.next_hunk_line(2, true), Some(3));
    assert_eq!(m.next_hunk_line(2, false), Some(0));
    assert_eq!(m.next_hunk_line(4, true), None);
    assert_eq!(
        map("old\nkeep\n", "keep\n")
            .hunk_at_new_line(0)
            .unwrap()
            .new_lines,
        0..0
    );
}
#[test]
fn whitespace_crlf_and_final_lf() {
    let m = map("x\r\nα b\r\n", "x\r\nα\tb\r\n");
    assert_eq!(m.hunks[0].new_bytes, 3..9);
    assert_eq!(m.hunks[0].kind, WhitespaceOnly);
    assert!(m.hunks[0].whitespace_only);
    for (a, b) in [("a", "a\n"), ("a\n", "a")] {
        let m = map(a, b);
        assert_eq!(m.hunks[0].kind, Modified);
        assert_eq!(m.hunks[0].new_bytes, 0..b.len());
    }
}
#[test]
fn shift_without_recomputing() {
    let new = "a\nβeta\nc\nd\n";
    let mut m = map("a\nb\nc\nd\n", new);
    let mut doc = TextDocument::from_str(new, None);
    doc.set_splice_journal(true);
    for (range, text, lines, bytes, stale) in [
        (0..0, "z\n", 2..3, 4..10, false),
        (0..2, "", 1..2, 2..8, false),
        (9..9, "y\n", 1..2, 2..8, false),
        (9..11, "", 1..2, 2..8, false),
        (3..3, "\n", 1..3, 2..9, true),
        (3..4, "", 1..2, 2..8, true),
        (2..7, "", 1..1, 2..2, true),
    ] {
        let v = doc.version();
        let p = SelectionSet::point(range.start);
        doc.replace_range(range, text, p.clone(), p, "edit");
        m.apply_edit(&doc.edits_since(v).unwrap()[0], doc.rope());
        assert_eq!(m.hunks[0].new_lines, lines);
        assert_eq!(m.hunks[0].new_bytes, bytes);
        assert_eq!(m.has_stale(), stale);
    }
}
#[test]
fn limits_are_not_clean_maps() {
    use super::super::diff::HARD_DIFF_MAX_BYTES;
    assert_eq!(map("", "a\0b").status, LineMapStatus::Binary);
    for text in [
        "x".repeat(512 * 1024 + 1),
        "\n".repeat(10001),
        "x".repeat(HARD_DIFF_MAX_BYTES + 1),
    ] {
        let m = map("", &text);
        assert!(matches!(m.status, LineMapStatus::TooLarge { .. }));
        let forced = LineMap::compute(m.base, m.key, "", &text, true);
        assert_eq!(
            forced.status == LineMapStatus::Ready,
            text.len() <= HARD_DIFF_MAX_BYTES
        );
    }
}
#[test]
fn async_supersession_and_debounce() {
    let mut service = LineMapService::new(Duration::from_secs(1));
    let now = Instant::now();
    let base = CompareBase::default();
    let mut req = LineMapRequest {
        key: LineMapKey::new(1, 1, &base, 0),
        base,
        old_text: "a".into(),
        new_text: "b".into(),
        show_anyway: false,
    };
    service.request_immediate(req.clone());
    req.base = CompareBase::Disk { sha256: [1; 32] };
    req.key.base_id = req.base.identity();
    service.schedule(req.clone(), now);
    assert!(!service.flush_due(now));
    assert!(service.poll().is_none());
    assert!(service.flush_due(now + Duration::from_secs(1)));
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(result) = service.poll() {
            assert_eq!(result.key, req.key);
            assert_eq!(result.hunks.len(), 1);
            break;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    }
}
#[test]
fn git_diff_zero_context_head_parity() {
    for (old, new, rename) in [
        ("a\nb\nc\nd\ne\nf\n", "x\na\nB\nc\ne\nf\n", false),
        ("x\na\nb\nz\n", "a\nb\n", false),
        ("a\nb", "a\nB", false),
        ("a\nb", "a\nb\n", false),
        ("a\nb\n", "a\nb", false),
        ("a\nb\nc\nd\ne\nf\n", "a\nb\nC\nd\ne\nf\n", true),
    ] {
        let dir = tempfile::TempDir::new().unwrap();
        let git = |args: &[&str]| {
            let out = Command::new("git")
                .current_dir(dir.path())
                .env(
                    "GIT_CONFIG_GLOBAL",
                    std::path::Path::new(if cfg!(windows) { "NUL" } else { "/dev/null" }),
                )
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .args(args)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
            String::from_utf8(out.stdout).unwrap()
        };
        git(&["init", "-q"]);
        fs::write(dir.path().join("a.txt"), old).unwrap();
        git(&["add", "a.txt"]);
        git(&[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "commit",
            "-qm",
            "base",
        ]);
        if rename {
            git(&["mv", "a.txt", "b.txt"]);
        }
        fs::write(dir.path().join(if rename { "b.txt" } else { "a.txt" }), new).unwrap();
        let patch = git(&["diff", "-U0", "HEAD"]);
        if rename {
            assert!(patch.contains("rename from a.txt"));
        }
        let m = map(&git(&["show", "HEAD:a.txt"]), new);
        let headers: Vec<_> = patch.lines().filter(|l| l.starts_with("@@ ")).collect();
        assert!(!headers.is_empty());
        assert_eq!(headers.len(), m.hunks.len(), "{patch}");
        let header = |r: &std::ops::Range<usize>| match r.len() {
            0 => format!("{},0", r.start),
            1 => (r.start + 1).to_string(),
            n => format!("{},{n}", r.start + 1),
        };
        for (h, line) in m.hunks.iter().zip(headers) {
            assert!(
                line.starts_with(&format!(
                    "@@ -{} +{} @@",
                    header(&h.old_lines),
                    header(&h.new_lines)
                )),
                "{patch} {h:?}"
            );
        }
    }
}
