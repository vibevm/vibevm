mod w2b2_support;
use w2b2_support::*;
#[test]
fn canonical_verbs_human_default_and_legacy_step_json_compat() {
    let r = Repo::new();
    let m = &r.1;
    let home = r.0.path();
    let initial = r.git(m, &["rev-parse", "main"]);
    let origin = home.join("origin.git");
    r.git(m, &["init", "--bare", origin.to_str().unwrap()]);
    r.git(m, &["remote", "add", "origin", origin.to_str().unwrap()]);
    r.git(m, &["push", "origin", "main"]);
    r.git(
        m,
        &[
            "remote",
            "add",
            "broken",
            home.join("missing-broken-remote.git").to_str().unwrap(),
        ],
    );
    let f = &r.linked("feat");
    r.commit(f, "feat.txt", "v1\n");
    r.commit(f, "feat.txt", "v2\n");
    let out = r.run(f, &["advance", "--dry-run"]);
    eprintln!("exit: {:?}", out.status.code());
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(initial, r.git(m, &["rev-parse", "main"]));
    assert!(!m.join("feat.txt").exists());
    human(ok(out));
    assert_eq!(r.wt(f, &["diff", "main", "--files"]), "feat.txt\n");
    for prefix in ["--json", "step"] {
        assert_eq!(
            json(&r.wt(f, &[prefix, "diff", "main", "--files"]))["diff"],
            "feat.txt\n"
        );
    }
    assert_eq!(r.wt(f, &["diff", "HEAD"]), "");
    human(r.wt(f, &["squash", "main", "-m", "squashed feat"]));
    assert_eq!(r.git(f, &["rev-list", "--count", "main..HEAD"]), "1");
    r.commit(m, "main_only.txt", "from-main\n");
    human(r.wt(f, &["rebase", "main"]));
    let note = m.join(".env.local");
    fs::write(&note, "MAIN_NOTE=keep\n").unwrap();
    human(r.wt(f, &["advance"]));
    let oid = |branch: &str| r.git(m, &["rev-parse", branch]);
    assert_eq!(oid("main"), oid("feat"));
    assert_eq!(fs::read(m.join("feat.txt")).unwrap(), b"v2\n");
    assert_eq!(fs::read(note).unwrap(), b"MAIN_NOTE=keep\n");
    r.commit(f, "only_on_feat.txt", "ahead\n");
    let main = oid("main");
    let feat = oid("feat");
    assert_ne!(feat, main);
    let tree = r.wt(m, &["--json", "family", "tree"]);
    let row = tree
        .lines()
        .map(json)
        .find(|v| v["path"] == f.canonicalize().unwrap().to_str().unwrap())
        .unwrap_or_else(|| panic!("{tree}"));
    let id = format!("id:{}", row["id"].as_str().unwrap());
    assert!(id.starts_with("id:wt"));
    human(r.wt(
        m,
        &[
            "publish",
            &id,
            "--remote",
            "origin",
            "--to",
            "published-feat",
        ],
    ));
    assert_eq!(
        r.git(&origin, &["rev-parse", "refs/heads/published-feat"]),
        feat
    );
    assert_eq!(oid("HEAD"), main);
    r.wt(f, &["publish", "--remote", "broken", "--dry-run"]);
    assert!(!home.join("missing-broken-remote.git").exists());
    fail(r.run(f, &["--offline", "publish"]));
    let branch = |p: &Path| r.git(p, &["branch", "--show-current"]);
    for sel in [&id[..], "branch:feat"] {
        human(r.wt(m, &["swap", sel, "--dry-run"]));
        assert_eq!(oid("HEAD"), main);
        assert_eq!(r.git(f, &["rev-parse", "HEAD"]), feat);
        assert_eq!(branch(m), "main");
        assert_eq!(branch(f), "feat");
        assert!(!m.join("only_on_feat.txt").exists());
    }
    for (a, b) in [("feat", "main"), ("main", "feat")] {
        human(r.wt(m, &["swap", &id]));
        assert_eq!(branch(m), a);
        assert_eq!(branch(f), b);
    }
    let help = r.wt(m, &["move", "--help"]);
    assert!(help.contains("Move a subtree") && help.contains("--to"));
    assert_eq!(
        r.run(
            m,
            &["move", &id, "--to", "../moved", "--ownership-released"]
        )
        .status
        .code(),
        Some(2)
    );
    let moved = home.join("moved");
    human(r.wt(
        m,
        &[
            "relocate",
            &id,
            "--to",
            moved.to_str().unwrap(),
            "--ownership-released",
        ],
    ));
    assert!(!f.exists() && moved.join("only_on_feat.txt").exists());
    assert_eq!(r.run(m, &["relocate", "--force"]).status.code(), Some(2));
    std::fs::write(moved.join(".orca-worktree"), "").unwrap();
    for dry in [true, false] {
        let mut args = vec!["step", "relocate", moved.to_str().unwrap(), "--force"];
        if dry {
            args.push("--dry-run")
        }
        args.extend(["--to", "x"]);
        assert!(fail(r.run(m, &args)).contains("--ownership-released"));
        assert!(!m.join("x").exists());
    }
}
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Output, Stdio},
    thread,
    time::{Duration, Instant},
};
const LIMIT: Duration = Duration::from_secs(5);
fn human(s: String) {
    assert!(
        !s.is_empty() && serde_json::from_str::<Value>(&s).is_err(),
        "{s}"
    );
}
fn json(s: &str) -> Value {
    serde_json::from_str(s).unwrap_or_else(|_| panic!("{s}"))
}
fn fail(o: Output) -> String {
    assert!(!o.status.success(), "{o:?}");
    String::from_utf8(o.stderr).unwrap()
}
fn groups(s: &str) {
    for label in [
        "Worktrees:",
        "Changes & Integration:",
        "Inspection & Recovery:",
        "Agents & Maintenance:",
    ] {
        assert!(s.contains(label), "{s}")
    }
}
#[test]
fn group_subcommands_orthogonal_flags_and_hidden_synonyms() {
    let r = Repo::new();
    let m = &r.1;
    let home = r.0.path();
    let wt = |a: &[&str]| r.wt(m, a);
    let help = wt(&["--help"]);
    groups(&help);
    for name in [
        "advance", "squash", "rebase", "publish", "swap", "relocate", "status", "undo",
    ] {
        assert!(
            help.lines()
                .any(|l| l.split_whitespace().next() == Some(name)),
            "{help}"
        )
    }
    for hidden in [
        "CoW",
        "6-tier",
        "CAS",
        "step",
        "shell-init",
        "approvals",
        "syncdb",
    ] {
        assert!(!help.contains(hidden), "{help}")
    }
    for (cmd, flags) in [
        ("remove", "--confirm-kill --wait-holders"),
        ("switch", "--hooks --wait-hooks"),
        ("merge", "--hooks --wait-hooks"),
        ("trash empty", "--wait-trash"),
    ] {
        let mut a: Vec<_> = cmd.split_whitespace().collect();
        a.push("--help");
        let h = wt(&a);
        for flag in flags.split_whitespace() {
            assert!(h.contains(flag), "{h}")
        }
        for hidden in ["--wait", "--foreground", "--reap"] {
            assert!(!h.split_whitespace().any(|s| s == hidden), "{h}")
        }
    }
    wt(&["trash", "empty", "--dry-run", "--wait"]);
    assert_eq!(wt(&["shell", "init", "bash"]), wt(&["shell-init", "bash"]));
    wt(&["family", "sync"]);
    assert_eq!(wt(&["-q", "family"]), "");
    assert_eq!(wt(&["-q", "family", "--format", "json"]), "");
    envelope(
        r.run(m, &["--json", "family", "tree", "--format", "tsv"]),
        2,
    );
    let cfg = m.join(".vwt.toml");
    fs::write(&cfg, "[hooks]\npost_init = ['echo one', 'echo two']\n").unwrap();
    fail(r.run(m, &["hooks", "approve"]));
    assert!(!home.join("xdg/vwt/approvals.toml").exists());
    wt(&["-y", "hooks", "approve"]);
    human(wt(&["hooks", "approved"]));
    let projects = || json(&wt(&["--json", "hooks", "approved"]))["projects"].clone();
    let key = m.join(".git").canonicalize().unwrap();
    let key = key.to_str().unwrap();
    let both = json!(["echo one", "echo two"]);
    assert_eq!(projects()[key], both);
    let outside = home.join("non_repo");
    fs::create_dir(&outside).unwrap();
    let all =
        || json(&r.wt(&outside, &["--json", "hooks", "approved", "--all"]))["projects"].clone();
    let store = all();
    let entries = store.as_object().unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries.values().next().unwrap(), &both);
    wt(&["hooks", "revoke", "echo one"]);
    assert_eq!(projects()[key], json!(["echo two"]));
    wt(&["hooks", "revoke"]);
    assert_eq!(projects(), json!({}));
    wt(&["approvals", "add"]);
    assert_eq!(all(), store);
    assert_eq!(
        json(&r.wt(&outside, &["--json", "hooks", "revoke", "--all"]))["projects"],
        json!({})
    );
    assert_eq!(all(), json!({}));
    assert_eq!(
        r.run(m, &["switch", "--hooks", "background", "--foreground"])
            .status
            .code(),
        Some(2)
    );
    background(&r, &cfg);
    merge_hooks();
    trash_and_capture();
}
fn background(r: &Repo, cfg: &Path) {
    let home = r.0.path();
    let marker = home.join("hook.started");
    let release = home.join("hook.release");
    for p in [&marker, &release] {
        assert!(
            !p.to_str()
                .unwrap()
                .contains(|c: char| c.is_whitespace() || "'\"\\$".contains(c))
        )
    }
    struct Release(PathBuf);
    impl Drop for Release {
        fn drop(&mut self) {
            let _ = fs::write(&self.0, "");
        }
    }
    let _release = Release(release.clone());
    fs::write(cfg,format!("[hooks]\npost_switch = ['i=0; : > \"{}\"; while [ ! -f \"{}\" ]; do i=$((i+1)); [ \"$i\" -lt 250 ] || exit 9; sleep 0.02; done; echo hook-done']\n",marker.display(),release.display())).unwrap();
    r.wt(&r.1, &["-y", "hooks", "approve"]);
    r.wt(
        &r.1,
        &["switch", "-c", "bg-wt", "--no-cd", "--hooks", "background"],
    );
    let start = Instant::now();
    while !marker.exists() {
        assert!(start.elapsed() < Duration::from_secs(3));
        thread::sleep(Duration::from_millis(15));
    }
    let bg = r.path("bg-wt").canonicalize().unwrap();
    let index = json(&r.wt(&bg, &["--json", "hooks", "status"]));
    let active = index["worktrees"][bg.to_str().unwrap()]["active"]
        .as_array()
        .unwrap();
    assert_eq!(active.len(), 1);
    let mut waiter = Guard(
        vwt_cmd(home, &bg)
            .args(["--json", "hooks", "status", "--wait"])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    thread::sleep(Duration::from_millis(80));
    assert!(waiter.0.try_wait().unwrap().is_none());
    fs::write(release, "").unwrap();
    let result = json(&ok(collect(waiter, LIMIT)));
    assert_eq!(result["run_id"], active[0]);
    assert_eq!(result["state"], "succeeded");
}
fn merge_hooks() {
    let r = Repo::new();
    for (i, flags) in [
        vec!["merge", "--hooks", "wait"],
        vec!["merge", "--wait-hooks"],
    ]
    .iter()
    .enumerate()
    {
        let marker = r.0.path().join(format!("merged-{i}"));
        r.commit(
            &r.1,
            ".vwt.toml",
            &format!(
                "[hooks]\npost_merge = ['echo merged > \"{}\"']\n",
                marker.display()
            ),
        );
        r.wt(&r.1, &["-y", "hooks", "approve"]);
        let f = r.linked(&format!("merge-wt-{}", i + 1));
        r.commit(&f, "change", &i.to_string());
        r.wt(&f, flags);
        assert!(marker.exists());
    }
}
fn trash_and_capture() {
    let r = Repo::new();
    let m = &r.1;
    let v = r.linked("victim");
    let wt = |a: &[&str]| r.wt(m, a);
    let local = v.join(".env.local");
    fs::write(&local, "SECRET=1\n").unwrap();
    let slot = fs::read(v.join(".env.vwt")).unwrap();
    r.wt(&v, &["remove", "--dry-run", "--wait", "1s"]);
    let snapshot = || {
        let branch = r.git(m, &["branch", "--list", "victim", "--format=%(objectname)"]);
        let state = fs::read(m.join(".git/vwt/state.toml")).unwrap();
        (
            branch,
            state,
            fs::read(&local).ok(),
            files(&m.join(".git/vwt/trash")),
        )
    };
    let before = snapshot();
    assert!(
        fail(r.run(m, &["remove", "victim", "--kill-holders", "-y"])).contains("--confirm-kill")
    );
    assert_eq!(snapshot(), before);
    wt(&["remove", "victim"]);
    human(wt(&["trash", "status"]));
    assert_eq!(
        json(&wt(&["--json", "trash", "status"]))
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let removed = snapshot();
    assert!(removed.0.is_empty());
    assert!(removed.3.len() > 1);
    human(wt(&["trash", "restore", "--dry-run"]));
    assert!(!v.exists());
    assert_eq!(snapshot(), removed);
    wt(&["trash", "restore"]);
    assert_eq!(r.git(&v, &["branch", "--show-current"]), "victim");
    assert_eq!(fs::read(v.join(".env.vwt")).unwrap(), slot);
    assert_eq!(fs::read(local).unwrap(), b"SECRET=1\n");
    wt(&["remove", "victim"]);
    assert!(
        wt(&["trash", "empty", "--wait-trash"]).contains("Emptied trash: 1 removed, 0 blocked")
    );
    let out = r.run(
        m,
        &[
            "--json",
            "for-each",
            "--capture-output",
            "--",
            "python3",
            "-c",
            "import sys; sys.stdout.write('A'*270000); sys.stderr.write('B'*270000)",
        ],
    );
    assert!(out.stderr.is_empty());
    let report = json(&ok(out));
    let row = &report["results"][0];
    for stream in ["stdout", "stderr"] {
        assert_eq!(row[stream].as_str().unwrap().len(), 262144);
        assert_eq!(row[format!("{stream}_truncated")], true)
    }
    let h = wt(&[
        "for-each",
        "--capture-output",
        "--",
        "sh",
        "-c",
        "echo cap-out",
    ]);
    assert!(h.contains("[0]") && h.contains("stdout: cap-out"));
}
fn envelope(o: Output, code: i32) -> String {
    assert_eq!(o.status.code(), Some(code), "{o:?}");
    let v = json(&fail(o));
    assert_eq!(v["ok"], false);
    v["error"].as_str().unwrap().into()
}
#[test]
fn bare_vwt_json_quiet_conflict_json_error_envelope_and_standalone_net_proxy() {
    let r = Repo::new();
    let m = &r.1;
    let home = r.0.path();
    let run = |a: &[&str]| r.run(m, a);
    let bare = run(&[]);
    assert_eq!(bare.status.code(), Some(2));
    groups(&fail(bare));
    let q = run(&["-q"]);
    assert_eq!(q.status.code(), Some(2));
    assert!(q.stdout.is_empty() && q.stderr.is_empty());
    for args in ["--json", "--json --quiet list", "--json -q", "--json -C"] {
        envelope(run(&args.split_whitespace().collect::<Vec<_>>()), 2);
    }
    for args in ["-C", "--config", "-C a -C b", "--no-color"] {
        assert_eq!(
            run(&args.split_whitespace().collect::<Vec<_>>())
                .status
                .code(),
            Some(2)
        )
    }
    let bin = home.join("isolated_vwt_bin");
    fs::create_dir(&bin).unwrap();
    let exe = bin.join("vwt");
    fs::copy(env!("CARGO_BIN_EXE_vwt"), &exe).unwrap();
    let isolated =
        |a: &[&str]| run_bounded(clean_cmd(&exe, home, m).env("PATH", "").args(a), LIMIT);
    let plain = fail(isolated(&["agent", "claude", "--", "--json"]));
    assert!(plain.starts_with("vwt error:"));
    for s in [plain, envelope(isolated(&["--json", "agent", "claude"]), 1)] {
        assert!(s.contains("no distinct executable vibe sibling found"))
    }
    envelope(run(&["--json", "switch", "missing-branch-xyz"]), 1);
    #[cfg(target_os = "linux")]
    {
        if !Path::new("/usr/bin/script").exists()
            || !run_bounded(clean_cmd("script", home, m).arg("--version"), LIMIT)
                .status
                .success()
        {
            eprintln!("SKIP: script unavailable")
        } else {
            let tty = |suffix: &str| {
                run_bounded(
                    clean_cmd("script", home, m)
                        .env("VWT_TEST_EXE", env!("CARGO_BIN_EXE_vwt"))
                        .args([
                            "-qefc",
                            &format!("stty -onlcr; exec \"$VWT_TEST_EXE\"{suffix}"),
                            "/dev/null",
                        ]),
                    LIMIT,
                )
            };
            let s = ok(tty(""));
            for text in ["main", "slot 0", "vwt switch"] {
                assert!(s.contains(text), "{s}")
            }
            fail(tty(" --no-color"));
        }
    }
    #[cfg(feature = "forge-http")]
    proxy(&r);
}
