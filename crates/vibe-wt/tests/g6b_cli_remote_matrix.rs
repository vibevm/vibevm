use clap::Parser;
use vibe_wt::cli::{FetchArgs, PullArgs, RemotePushArgs, WtCli};

#[test]
fn step0_api_surface_witness() {
    let _fetch = WtCli::try_parse_from(["vwt", "fetch", "--dry-run"]).unwrap();
    let _pull = WtCli::try_parse_from(["vwt", "pull", "--rebase", "--dry-run"]).unwrap();
    let _push = WtCli::try_parse_from(["vwt", "push", "--force-with-lease", "--dry-run"]).unwrap();
    let _: Option<(FetchArgs, PullArgs, RemotePushArgs)> = None;
}

specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};
fn git(p: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(p)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().into()
}
fn head(p: &Path) -> String {
    git(p, &["rev-parse", "HEAD"])
}
fn commit(p: &Path, file: &str, value: &str) -> String {
    fs::write(p.join(file), value).unwrap();
    git(p, &["add", file]);
    git(p, &["commit", "-qm", value]);
    head(p)
}
fn pair() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    let url = format!("file://{}/bare", root.display());
    git(root, &["init", "--bare", "-b", "main", "bare"]);
    for name in ["one", "two"] {
        git(root, &["clone", &url, name]);
        let p = root.join(name);
        git(&p, &["config", "user.name", "Tester"]);
        git(&p, &["config", "user.email", "tester@example.invalid"]);
        git(&p, &["config", "commit.gpgsign", "false"]);
        if name == "one" {
            commit(&p, "a", "base");
            git(&p, &["push", "-u", "origin", "main"]);
        }
    }
    let p = root.join("one");
    let q = root.join("two");
    (d, p, q)
}
fn advance(q: &Path, file: &str, value: &str) -> String {
    let oid = commit(q, file, value);
    git(q, &["push"]);
    oid
}
fn snapshot(p: &Path) -> std::collections::BTreeMap<PathBuf, Vec<u8>> {
    let mut map = std::collections::BTreeMap::new();
    for entry in fs::read_dir(p).unwrap() {
        let f = entry.unwrap().path();
        if f.is_dir() {
            map.extend(snapshot(&f));
            map.insert(f, vec![]);
        } else {
            map.insert(f.clone(), fs::read(f).unwrap());
        }
    }
    map
}

fn run(p: &Path, args: &[&str], success: bool) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_vwt"))
        .args(args)
        .current_dir(p)
        .env("GIT_EDITOR", "true")
        .output()
        .unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert_eq!(out.status.success(), success, "{args:?}: {stdout} {stderr}");
    assert!(!stderr.contains("panicked"));
    if success { stdout } else { stderr }
}
fn ok(p: &Path, args: &[&str]) -> String {
    run(p, args, true)
}
fn fail(p: &Path, args: &[&str]) -> String {
    run(p, args, false)
}
fn json(s: &str) -> serde_json::Value {
    serde_json::from_str(s).unwrap()
}

#[test]
fn cli_fetch_pull_push_dry_run_offline_and_url_redaction() {
    let (d, p, q) = pair();
    let tip = advance(&q, "a", "changed");
    let before = snapshot(d.path());
    for verb in ["fetch", "pull", "push"] {
        let text = ok(&p, &["--offline", verb, "--dry-run"]);
        assert!(text.starts_with(&format!("Would {verb} ")), "{text}");
        assert!(before == snapshot(d.path()), "{verb} preview wrote files");
        assert!(fail(&p, &["--offline", verb]).contains("offline"));
        assert!(before == snapshot(d.path()), "{verb} offline wrote files");
    }
    let text = ok(&p, &["fetch"]);
    assert!(
        text.starts_with("Fetched origin:")
            && text.contains(" updated")
            && text.contains("  origin/main"),
        "{text}"
    );
    assert_eq!(git(&p, &["rev-parse", "refs/remotes/origin/main"]), tip);
    assert_eq!(
        json(&ok(&p, &["fetch", "--json"]))["remote_observation_refreshed"],
        true
    );
    for (url, redacted) in [
        (
            "https://alice:s3cr3t@example.invalid/org/repo.git?token=tok123",
            "https://example.invalid/org/repo.git",
        ),
        (
            "git@example.invalid:org/repo.git#tok123",
            "git@example.invalid:org/repo.git",
        ),
        (
            "git:s3cr3t@example.invalid:org/repo.git",
            "git@example.invalid:org/repo.git",
        ),
    ] {
        git(&p, &["remote", "set-url", "origin", url]);
        let before = snapshot(&p);
        for verb in ["fetch", "push"] {
            let human = ok(&p, &["--offline", verb, "--dry-run"]);
            let output = ok(&p, &["--offline", verb, "--dry-run", "--json"]);
            for s in [&human, &output] {
                assert!(!s.contains("s3cr3t") && !s.contains("tok123"));
            }
            if verb == "fetch" {
                assert!(human.contains(redacted));
                assert_eq!(json(&output)["remote_url"], redacted);
            } else {
                assert_eq!(json(&output)["preview"]["remote_url"], redacted);
            }
        }
        assert!(before == snapshot(&p));
    }
}

#[test]
fn cli_pull_merge_rebase_conflict_and_undo() {
    let (_d, p, q) = pair();
    assert!(fail(&p, &["pull", "--merge", "--rebase"]).contains("cannot be used"));
    let before = head(&p);
    let after = advance(&q, "a", "upstream");
    let text = ok(&p, &["pull", "--merge"]);
    assert!(
        text.contains(&format!(
            "Pulled origin/main into main ({before:.7} → {after:.7}, merge)\nUndo: vwt undo"
        )),
        "{text}"
    );
    assert_eq!(head(&p), after);
    ok(&p, &["undo"]);
    assert_eq!(head(&p), before);
    assert!(git(&p, &["status", "--porcelain"]).is_empty());
    commit(&p, "a", "local");
    let text = ok(&p, &["pull", "--rebase"]);
    for part in [
        "Pull halted on conflict (rebase): conflict in a",
        "Resolve: vwt conflicts resolve a",
        "vwt conflicts continue",
        "vwt conflicts abort",
    ] {
        assert!(text.contains(part), "{text}");
    }
    ok(&p, &["conflicts", "resolve", "a", "--theirs"]);
    ok(&p, &["conflicts", "continue"]);
    assert_eq!(git(&p, &["rev-parse", "HEAD^"]), after);
    assert_eq!(git(&p, &["branch", "--show-current"]), "main");
    assert!(git(&p, &["status", "--porcelain"]).is_empty());
}

#[test]
fn cli_push_preview_live_and_strict_force_with_lease() {
    let (d, p, _q) = pair();
    let stale = head(&p);
    let published = commit(&p, "b", "outgoing subject");
    let text = ok(&p, &["push", "--dry-run"]);
    assert!(
        text.contains("Would push main → origin/main (1 commit)")
            && text.contains("outgoing subject"),
        "{text}"
    );
    let preview = json(&ok(&p, &["push", "--dry-run", "--json"]));
    assert_eq!(preview["preview"]["outgoing_commits"][0]["oid"], published);
    let text = ok(&p, &["push"]);
    assert!(text.contains("Pushed main → origin/main") && !text.contains("->"));
    git(&p, &["commit", "--amend", "-qm", "rewritten"]);
    let new_tip = head(&p);
    let before = snapshot(&p);
    for extra in [vec![], vec!["--dry-run"]] {
        let mut args = vec!["push", "--expected-oid", &published];
        args.extend_from_slice(&extra);
        assert!(fail(&p, &args).contains("--expected-oid requires --force-with-lease"));
        for invalid in ["", "abc", &"x".repeat(40)] {
            let mut args = vec!["push", "--force-with-lease", "--expected-oid", invalid];
            args.extend_from_slice(&extra);
            assert!(fail(&p, &args).contains("40 hexadecimal"));
        }
    }
    assert!(fail(&p, &["push", "--force-with-lease"]).contains("--expected-oid"));
    let text = ok(&p, &["push", "--dry-run"]);
    assert!(
        text.contains("Warning: remote origin/main is ahead by 1")
            && text.contains("--force-with-lease")
    );
    let text = ok(&p, &["push", "--force-with-lease", "--dry-run"]);
    assert!(text.contains(&format!("Lease target: {published:.7}")));
    let text = ok(
        &p,
        &[
            "push",
            "--force-with-lease",
            "--expected-oid",
            &stale,
            "--dry-run",
        ],
    );
    assert!(text.contains(&format!("Lease target: {stale:.7}")));
    assert!(before == snapshot(&p));
    let refs = git(&p, &["show-ref"]);
    assert!(fail(&p, &["push"]).contains("non-fast-forward"));
    assert_eq!(git(&p, &["show-ref"]), refs);
    assert_eq!(head(&p), new_tip);
    assert!(git(&p, &["status", "--porcelain"]).is_empty());
    fail(
        &p,
        &["push", "--force-with-lease", "--expected-oid", &stale],
    );
    assert_eq!(head(&d.path().join("bare")), published);
    let text = ok(
        &p,
        &["push", "--force-with-lease", "--expected-oid", &published],
    );
    assert!(text.contains("(force-with-lease)"));
    assert_eq!(head(&d.path().join("bare")), new_tip);
    git(&p, &["switch", "-c", "fresh"]);
    let text = ok(&p, &["push", "--force-with-lease", "--dry-run"]);
    assert!(
        text.contains("[new upstream]") && text.contains("Lease target: unavailable"),
        "{text}"
    );
}

#[test]
fn cli_quiet_mode_and_shell_completion() {
    use vibe_wt::shell::{ShellKind, complete};
    let (_d, p, _q) = pair();
    let options = complete(None, ShellKind::Fish, 0, &[]);
    for verb in ["fetch", "pull", "push"] {
        assert!(options.lines().any(|s| s == verb));
        assert_eq!(ok(&p, &["--quiet", verb, "--dry-run"]), "");
        assert_eq!(ok(&p, &["--quiet", verb]), "");
    }
}
