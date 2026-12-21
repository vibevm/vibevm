#![deny(unsafe_code)]
use std::{
    collections::HashMap,
    fs,
    path::Path,
    process::{Command, Output},
    sync::Arc,
    time::{Duration, Instant},
};
use vibe_wt::git_client::{blame::*, blame_service::*};

fn git(root: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim_end().into()
}
fn repo() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    git(d.path(), &["init", "-b", "main"]);
    git(d.path(), &["config", "user.name", "A Writer"]);
    git(d.path(), &["config", "user.email", "secret@example.org"]);
    git(d.path(), &["config", "commit.gpgsign", "false"]);
    d
}
fn commit(root: &Path, name: &str, data: impl AsRef<[u8]>, msg: &str) -> String {
    fs::write(root.join(name), data).unwrap();
    git(root, &["add", "-A"]);
    git(root, &["commit", "-m", msg]);
    git(root, &["rev-parse", "HEAD"])
}
fn parity(root: &Path, path: &str, target: BlameTarget, w: bool) -> BlameReport {
    let r = blame(
        root,
        Path::new(path),
        &target,
        &BlameOptions {
            ignore_whitespace: w,
            ..Default::default()
        },
    )
    .unwrap();
    let mut args = vec!["blame", "--porcelain"];
    if w {
        args.push("-w");
    }
    let range;
    match &target {
        BlameTarget::Revision(rev) => args.push(rev),
        BlameTarget::ReverseRange { base, tip } => {
            range = format!("{base}..{tip}");
            args.extend(["--reverse", &range]);
        }
    }
    args.extend(["--", path]);
    let raw = git(root, &args);
    let mut metadata = HashMap::new();
    let mut rows = raw.lines();
    for line in &r.lines {
        let fields: Vec<_> = rows.next().unwrap().split_whitespace().collect();
        assert_eq!(fields[0], line.oid);
        assert_eq!(fields[1], line.origin_line.to_string());
        assert_eq!(fields[2], line.line.to_string());
        let info = metadata.entry(fields[0]).or_insert_with(HashMap::new);
        for row in rows.by_ref() {
            if row.starts_with('\t') {
                break;
            }
            if let Some((key, value)) = row.split_once(' ') {
                info.insert(key, value);
            }
        }
        let c = r.commits.iter().find(|c| c.oid == line.oid).unwrap();
        assert_eq!(info["author"], c.author);
        assert_eq!(info["author-time"], c.author_time.to_string());
        assert_eq!(info["summary"], c.summary);
    }
    assert!(rows.next().is_none());
    r
}
#[test]
fn ordinary_and_whitespace() {
    let d = repo();
    let p = d.path();
    commit(p, "x", "one\ntwo\nthree\nfour\n", "initial");
    commit(p, "x", "one\n2\nthree\nfour\n", "edit");
    let ws = commit(p, "x", "one\n 2\nthree\nfour\n", "space");
    assert_eq!(
        parity(p, "x", BlameTarget::default(), false).lines[1].oid,
        ws
    );
    assert_ne!(
        parity(p, "x", BlameTarget::default(), true).lines[1].oid,
        ws
    );
    assert_eq!(age_bucket(1, 1, 1), 1);
    assert_eq!(age_bucket(i64::MIN, i64::MIN, i64::MAX), 5);
}
#[test]
fn rename_and_unterminated_eof() {
    let d = repo();
    let p = d.path();
    let old = "é old";
    commit(p, old, "first\nsecond\nthird\nlast", "initial");
    git(p, &["mv", old, "new"]);
    commit(p, "new", "first\nsecond\nthird\nchanged", "edit");
    let r = parity(p, "new", BlameTarget::default(), false);
    assert_eq!(r.lines[0].origin_path_hex, "c3a9206f6c64");
    assert_eq!(r.lines[3].origin_path_hex, "6e6577");
}
#[test]
fn reverse_requires_verified_child_and_no_fork() {
    let d = repo();
    let p = d.path();
    let base = commit(p, "x", "first\nremoved\nlast\n", "initial");
    let tip = commit(p, "x", "first\nlast\n", "delete");
    let target = BlameTarget::ReverseRange {
        base: base.clone(),
        tip: "HEAD".into(),
    };
    let r = parity(p, "x", target.clone(), false);
    assert_eq!(r.lines[1].oid, base);
    assert_eq!(r.lines[1].deleted_by_oid.as_ref(), Some(&tip));
    assert_eq!(r.lines[0].deleted_by_oid, None);
    git(p, &["checkout", "-b", "side", &base]);
    commit(p, "x", "first\nlast\n", "also delete");
    git(p, &["checkout", "main"]);
    git(p, &["merge", "--no-edit", "side"]);
    let merged = parity(p, "x", target, false);
    assert_eq!(merged.lines[1].deleted_by_oid, None);
}
fn ready(service: &BlameService, t: BlameTicket) -> Arc<BlameReport> {
    let start = Instant::now();
    loop {
        match service.poll(t) {
            BlameProgress::Ready(r) => return r,
            BlameProgress::Pending { .. } if start.elapsed() < Duration::from_secs(15) => {
                std::thread::sleep(Duration::from_millis(2))
            }
            other => panic!("{other:?}"),
        }
    }
}
#[test]
fn cache_and_shared_subscriptions() {
    let d = repo();
    let p = d.path();
    let rev = commit(p, "x", "first\nlast\n", "initial");
    let s = BlameService::with_capacity(1);
    let mut req = BlameRequest::new(p, "x");
    req.target = BlameTarget::Revision(rev);
    let a = s.request(req.clone());
    let b = s.request(req.clone());
    s.cancel(a);
    assert!(matches!(s.poll(a), BlameProgress::Cancelled));
    let first = ready(&s, b);
    s.cancel(b);
    let t = s.request(req);
    assert!(matches!(s.poll(t),BlameProgress::Ready(r) if Arc::ptr_eq(&r,&first)));
    s.invalidate();
    assert!(matches!(s.poll(t), BlameProgress::Cancelled));
    assert_eq!(s.cache_len(), 0);
}
#[test]
fn cancel_during_stream_does_not_cache() {
    let d = repo();
    let p = d.path();
    commit(p, "x", "a\n".repeat(200_000), "large porcelain");
    let s = BlameService::new();
    let ticket = s.request(BlameRequest::new(p, "x"));
    let start = Instant::now();
    loop {
        assert!(start.elapsed() < Duration::from_secs(30));
        match s.poll(ticket) {
            BlameProgress::Pending { lines_parsed, .. } if lines_parsed > 0 => break,
            BlameProgress::Pending { .. } => std::thread::yield_now(),
            _ => panic!("expected a partial stream"),
        }
    }
    s.cancel(ticket);
    assert!(matches!(s.poll(ticket), BlameProgress::Cancelled));
    assert_eq!(s.cache_len(), 0);
}
fn cli(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_vwt"))
        .current_dir(root)
        .args(["blame", "--json"])
        .args(args)
        .output()
        .unwrap()
}
#[test]
fn copy_detection_and_chdir_coexist() {
    let d = repo();
    commit(d.path(), "x", "hello\n", "initial");
    let out = Command::new(env!("CARGO_BIN_EXE_vwt"))
        .arg("-C")
        .arg(d.path())
        .args(["blame", "-C", "--json", "--", "x"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["options"]["copies"], true);
}
#[test]
fn json_schema_and_errors() {
    let d = repo();
    let p = d.path();
    commit(p, "x", "one\nPRIVATE\nthree\nfour\n", "initial");
    let rev = commit(p, "x", "one\n PRIVATE\nthree\nfour\n", "space");
    let out = cli(p, &["--lines", "2:4", "--ignore-rev", &rev, "--", "x"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let data = String::from_utf8(out.stdout).unwrap();
    assert!(!data.contains("PRIVATE") && !data.contains("secret@example.org"));
    let v: serde_json::Value = serde_json::from_str(&data).unwrap();
    assert_eq!(v.as_object().unwrap().len(), 9);
    assert_eq!(v["schema"], 1);
    assert_eq!(v["path_bytes_hex"], "78");
    assert_eq!(v["rev_oid"], rev);
    assert_eq!(
        v["options"],
        serde_json::json!({"ignore_whitespace":false,"moves":false,"copies":false,"ignore_revs":[rev]})
    );
    assert_eq!(v["commits"][0].as_object().unwrap().len(), 5);
    assert_eq!(v["lines"][0].as_object().unwrap().len(), 8);
    assert_eq!(v["lines"].as_array().unwrap().len(), 3);
    assert_eq!(v["lines"][0]["line"], 2);
    commit(p, "binary", b"\0binary", "binary");
    commit(p, "huge", vec![b'a'; 8 * 1024 * 1024 + 1], "oversize");
    for args in [
        vec!["--rev", "HEAD", "--reverse", "HEAD~1..HEAD", "--", "x"],
        vec!["--", "missing"],
        vec!["--rev", "unknown", "--", "x"],
        vec!["--lines", "0:3", "--", "x"],
        vec!["--lines", "1:5", "--", "x"],
        vec!["--", "binary"],
        vec!["--", "huge"],
    ] {
        let out = cli(p, &args);
        assert!(
            !out.status.success() && out.stdout.is_empty() && !out.stderr.is_empty(),
            "{args:?}: {out:?}"
        );
    }
}
