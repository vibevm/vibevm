#![deny(unsafe_code)]
use std::{fs, process::Command};

#[test]
fn step0_red_vwt_cli_errors_strip_internal_spec_uris_and_render_why_fix() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = tmp.path().join("repo");
    fs::create_dir_all(&repo).unwrap();
    assert!(
        Command::new("git")
            .current_dir(&repo)
            .args(["init", "-b", "main"])
            .status()
            .unwrap()
            .success()
    );
    let vwt = env!("CARGO_BIN_EXE_vwt");
    let out = Command::new(vwt)
        .current_dir(&repo)
        .args(["remove", "missing-wt"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !stderr.contains("spec://") && stderr.contains("Why:") && stderr.contains("Fix:"),
        "unexpected stderr: {stderr}"
    );
}

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    process::Output,
};
use vibe_wt::{
    WtEnv,
    cli::print_bare_tty_summary,
    ops_inspect::run_status,
    ops_journal::{JournalEntry, JournalVerb, append_entry},
};
fn git(p: &Path, args: &[&str]) -> String {
    let o = Command::new("git")
        .current_dir(p)
        .args(args)
        .output()
        .unwrap();
    assert!(
        o.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8(o.stdout).unwrap().trim().into()
}
fn repo(tmp: &Path) -> PathBuf {
    let p = tmp.join("repo");
    fs::create_dir(&p).unwrap();
    git(&p, &["init", "-b", "main"]);
    git(&p, &["config", "user.name", "T"]);
    git(&p, &["config", "user.email", "t@e.st"]);
    p.canonicalize().unwrap()
}
fn commit(p: &Path, file: &str) {
    fs::write(p.join(file), file).unwrap();
    git(p, &["add", "-A"]);
    git(p, &["commit", "-m", file]);
}
fn env() -> WtEnv {
    let mut e = WtEnv::empty();
    e.offline = true;
    e
}

fn vwt(p: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_vwt"))
        .current_dir(p)
        .env("VWT_CONFIG_PATH", p.parent().unwrap().join("absent"))
        .args(args)
        .output()
        .unwrap()
}
fn ok(p: &Path, args: &[&str]) -> Output {
    let o = vwt(p, args);
    assert!(o.status.success(), "{args:?}: {o:?}");
    o
}
fn error(p: &Path, args: &[&str]) -> String {
    let o = vwt(p, args);
    assert!(!o.status.success(), "{args:?}");
    let msg = String::from_utf8(o.stderr).unwrap();
    assert!(
        !msg.contains("spec://") && msg.contains("Why:") && msg.contains("Fix:"),
        "{msg}"
    );
    msg
}
fn switch(p: &Path, args: &[&str]) -> PathBuf {
    let o = ok(p, &[&["switch", "--json", "-c"][..], args].concat());
    let j: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    PathBuf::from(j["target_path"].as_str().unwrap())
}
#[test]
fn vwt_human_and_json_errors_render_what_why_fix_with_zero_spec_uris_and_relocate_remedy() {
    let t = tempfile::tempdir().unwrap();
    let p = repo(t.path());
    commit(&p, "base");
    assert!(error(&p, &["remove", "missing-wt"]).contains("missing-wt"));
    let j: serde_json::Value =
        serde_json::from_str(&error(&p, &["--json", "remove", "missing-wt"])).unwrap();
    assert_eq!(j["ok"], false);
    assert!(j["error"].as_str().unwrap().contains("missing-wt"));
    git(&p, &["branch", "feat/unopened"]);
    let m = error(&p, &["remove", "feat/unopened"]);
    for s in [
        "has no open worktree folder",
        "git branch -d feat/unopened",
        "vwt switch feat/unopened",
    ] {
        assert!(m.contains(s), "{m}");
    }
    let m = error(&p, &["remove", "."]);
    assert!(m.contains("main-worktree"), "{m}");
    let a = switch(&p, &["feat/a"]);
    git(&a, &["switch", "-c", "feat/b"]);
    let m = error(&p, &["switch", "feat/a"]);
    assert!(
        m.contains("vwt relocate ") && !m.contains("vwt move"),
        "{m}"
    );
    let o = vwt(&p, &[]);
    assert_eq!(o.status.code(), Some(2));
    let banner = String::from_utf8(o.stderr).unwrap();
    for s in ["relocate", "status", "undo"] {
        assert!(banner.contains(s), "{banner}");
    }
}
#[cfg(unix)]
fn tty(p: &Path) -> String {
    let script = r#"
import os,pty,sys,subprocess,errno
master,slave=pty.openpty()
child=subprocess.Popen([sys.argv[1]],stdin=slave,stdout=slave,stderr=slave)
os.close(slave)
while True:
    try: data=os.read(master,4096)
    except OSError as e:
        if e.errno==errno.EIO: break
        raise
    if not data: break
    sys.stdout.buffer.write(data)
sys.exit(child.wait())
"#;
    let out = Command::new("python3")
        .args(["-I", "-c", script, env!("CARGO_BIN_EXE_vwt")])
        .current_dir(p)
        .env("VWT_CONFIG_PATH", p.parent().unwrap().join("absent"))
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap().replace("\r\n", "\n")
}
#[cfg(unix)]
fn snapshot(root: &Path) -> BTreeMap<PathBuf, (&'static str, Vec<u8>)> {
    let mut files = BTreeMap::new();
    let mut todo = vec![root.to_owned()];
    while let Some(dir) = todo.pop() {
        for entry in fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            let ty = entry.file_type().unwrap();
            let value = if ty.is_dir() {
                todo.push(path.clone());
                ("dir", vec![])
            } else if ty.is_symlink() {
                (
                    "link",
                    fs::read_link(&path)
                        .unwrap()
                        .into_os_string()
                        .into_encoded_bytes(),
                )
            } else {
                ("file", fs::read(&path).unwrap())
            };
            files.insert(path.strip_prefix(root).unwrap().to_owned(), value);
        }
    }
    files
}
#[cfg(unix)]
fn hooks(common: &Path, p: &Path) {
    use serde_json::json;
    let id = "run-0123456789abcdef";
    let h = common.join("vwt/hooks");
    let run = h.join("runs").join(id);
    fs::create_dir_all(&run).unwrap();
    fs::write(h.join("index.json"),json!({"schema":1,"worktrees":{(p.to_str().unwrap()):{"latest":id,"active":[id],"state":"running"}}}).to_string()).unwrap();
    fs::write(run.join("status.json"),json!({"schema":1,"run_id":id,"worktree":p,"state":"running","phase":"post-switch","digest":"abc","updated":1,"command":0,"lost_bytes":0}).to_string()).unwrap();
}
#[cfg(unix)]
#[test]
fn bare_vwt_tty_summary_renders_family_lease_hooks_trash_recent_undo_and_leaves_repo_untouched() {
    let t = tempfile::tempdir().unwrap();
    print_bare_tty_summary(Some(t.path()), &env()).unwrap();
    assert!(tty(t.path()).contains("Not inside a Git repository."));
    let p = repo(t.path());
    commit(&p, "base");
    let common = p.join(".git");
    assert!(!common.join("vwt").exists());
    let before = snapshot(&p);
    print_bare_tty_summary(Some(&p), &env()).unwrap();
    let plain = |text: String| {
        regex::Regex::new(r"\x1b\[[0-9;]*m")
            .unwrap()
            .replace_all(&text, "")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    let primary = plain(tty(&p));
    assert!(
        primary.contains("(primary)")
            && primary.contains("main")
            && primary.contains("slot 0")
            && primary.contains("Changes: clean"),
        "{primary}"
    );
    for label in ["Lifetime:", "Sleep: awake (0 B reclaimable)", "Build:"] {
        assert!(primary.contains(label), "{primary}")
    }
    assert_eq!(before, snapshot(&p));
    assert!(!common.join("vwt").exists());
    switch(&p, &["sibling"]);
    ok(&p, &["--yes", "remove", "sibling", "--foreground"]);
    let child = switch(&p, &["--child", "feat/child"]);
    commit(&child, "ahead");
    let sleep = serde_json::json!({"schema":1,"entries":[{"worktree_path":child,"branch":"feat/child","slept_at_epoch_secs":1,"reclaimed_bytes":42,"evicted_dirs":["target"],"evicted_symlinks":[]}]});
    fs::write(common.join("vwt/sleep.json"), sleep.to_string()).unwrap();
    vibe_wt::hooks::unreleased::record_unreleased(&common,serde_json::from_value(serde_json::json!({"id":"db","name":"db","revision_nonce":1,"repo_name":"repo","repo_root":p,"worktree_path":child,"branch":"feat/child","slot":1,"raw_down_template":"false","failed_at_epoch_secs":1,"error_detail":"failed"})).unwrap()).unwrap();
    let _holder = vibe_wt::lease::acquire_agent_lease(&common, &child, None, "tester").unwrap();
    hooks(&common, &child);
    let entry = JournalEntry::new(JournalVerb::Squash, true, "squash child");
    let id = append_entry(&common, &entry).unwrap();
    append_entry(
        &common,
        &JournalEntry::new(JournalVerb::Publish, false, "publish"),
    )
    .unwrap();
    let s = run_status(&child, &env(), None).unwrap();
    let text = plain(tty(&child));
    for expected in [
        "Sleep: sleeping (",
        "Resources: 1 unreleased; run `vwt resources status`",
        "Family: wt",
        ", parent main, 0 children",
        "Target: main (1 ahead, 0 behind)",
        "Lease: tester (PID ",
        "UTC",
        "Hooks: 1 active",
        "Trash: 1 ready",
        &format!("Recent undo: squash child ({id})"),
        &format!("Hint: {}", s.next_step_hint),
    ] {
        assert!(text.contains(expected), "missing {expected}: {text}");
    }
    assert!(!text.contains(&s.active_lease.unwrap().acquired_at_epoch_secs.to_string()));
}
#[test]
fn r9_creation_wording_matches_wave3_contract() {
    let t = tempfile::tempdir().unwrap();
    let p = repo(t.path());
    fs::create_dir(p.join("src")).unwrap();
    fs::write(
        p.join("Cargo.toml"),
        "[package]\nname='fixture'\nversion='0.1.0'\n",
    )
    .unwrap();
    fs::write(p.join(".vwt.toml"), "sync_source_mtime=true\n").unwrap();
    commit(&p, "src/lib.rs");
    fs::create_dir(p.join("target")).unwrap();
    fs::write(
        p.join("target/CACHEDIR.TAG"),
        "Signature: 8a477f597d28d172789f06886806bc55\n",
    )
    .unwrap();
    fs::File::open(p.join("src/lib.rs"))
        .unwrap()
        .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1700000000))
        .unwrap();
    let msg = String::from_utf8(ok(&p, &["switch", "-c", "feat/r9"]).stderr).unwrap();
    assert!(
        msg.contains("Preserved build timestamps on ") && !msg.contains("Synced donor timestamps"),
        "{msg}"
    );
}

#[test]
fn h7_cli_diagnostics_and_help_cover_dirty_borrowers_children_holders_and_d3_backup_help() {
    let t = tempfile::tempdir().unwrap();
    let p = repo(t.path());
    commit(&p, "base");
    let help_rm = String::from_utf8(ok(&p, &["remove", "--help"]).stdout).unwrap();
    let help_mg = String::from_utf8(ok(&p, &["merge", "--help"]).stdout).unwrap();
    for h in [&help_rm, &help_mg] {
        assert!(
            h.contains("refs/vwt/backup/<branch>/<ts>") && !h.contains("refs/vwt-backup"),
            "{h}"
        );
    }
    let parent = switch(&p, &["feat/p"]);
    let _child = switch(&parent, &["--child", "feat/c"]);
    let m = error(&p, &["remove", "feat/p"]);
    for s in [
        "cannot remove `feat/p` because it has living children (`feat/c`)",
        "or `--recursive` to remove the whole subtree",
    ] {
        assert!(m.contains(s), "{m}");
    }
    fs::write(parent.join("f"), "dirty").unwrap();
    let m = error(&p, &["remove", "feat/p", "--reparent"]);
    assert!(
        m.contains("has uncommitted changes") && m.contains("Why: modified or untracked: "),
        "{m}"
    );
    fs::remove_file(parent.join("f")).unwrap();
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&parent, p.join("ext_borrow")).unwrap();
        let m = error(&p, &["remove", "feat/p", "--reparent"]);
        assert!(
            m.contains("Why: other worktrees hold symlinks here: "),
            "{m}"
        );
        fs::remove_file(p.join("ext_borrow")).unwrap();
        let raw_git = fs::read_to_string(parent.join(".git")).unwrap();
        let gitdir = PathBuf::from(raw_git.trim().strip_prefix("gitdir: ").unwrap());
        fs::write(gitdir.join("index.lock"), b"").unwrap();
        let controls = Some(vibe_wt::ops_remove::RemovalControls {
            kill_holders: true,
            ..Default::default()
        });
        let opts = vibe_wt::RemoveOptions {
            target: Some("feat/p".into()),
            reparent: true,
            ..Default::default()
        };
        let err = vibe_wt::ops_remove::run_remove_with_controls(
            &p,
            &env(),
            &opts,
            controls,
            false,
            true,
            None,
        )
        .unwrap_err()
        .to_string();
        assert!(
            err.contains("cannot safely clear holders")
                && err.contains("manual release required")
                && err.contains("index.lock"),
            "{err}"
        );
    }
}
