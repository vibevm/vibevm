#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};
use vibe_wt::git_client::{ChangelistStore, move_to_changelist};

fn run(root: &Path, bin: &str, args: &[&str], success: bool) -> String {
    let out = Command::new(bin)
        .current_dir(root)
        .args(args)
        .env("VWT_PLAIN", "1")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .unwrap();
    assert_eq!(out.status.success(), success, "{args:?}: {out:?}");
    String::from_utf8([out.stdout, out.stderr].concat()).unwrap()
}
fn git(root: &Path, args: &[&str]) -> String {
    run(root, "git", args, true)
}
fn repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    git(p, &["init", "-b", "main"]);
    git(p, &["config", "user.name", "Test"]);
    git(p, &["config", "user.email", "test@example.invalid"]);
    fs::write(p.join("a"), "one\n2\n3\n4\n5\n6\n7\n8\n9\nten\n").unwrap();
    fs::write(p.join("b"), "before\n").unwrap();
    git(p, &["add", "."]);
    git(p, &["commit", "-m", "base"]);
    fs::write(p.join("a"), "first\n2\n3\n4\n5\n6\n7\n8\n9\nlast\n").unwrap();
    dir
}
fn cli(p: &Path, args: &[&str]) -> String {
    run(p, env!("CARGO_BIN_EXE_vwt"), args, true)
}
fn json_cli(p: &Path, args: &[&str]) -> Value {
    let s = cli(p, &[&["--json"][..], args].concat());
    serde_json::from_str(&s).unwrap_or_else(|_| panic!("{s}"))
}
fn state(p: &Path) -> Vec<Vec<u8>> {
    [
        ".git/vwt/changelists.json",
        ".git/index",
        ".git/refs/heads/main",
        "a",
    ]
    .map(|f| fs::read(p.join(f)).unwrap())
    .to_vec()
}
fn refuse(p: &Path, args: &[&str]) -> String {
    let before = state(p);
    let s = run(
        p,
        env!("CARGO_BIN_EXE_vwt"),
        &[&["--json"][..], args].concat(),
        false,
    );
    let err: Value = serde_json::from_str(&s).unwrap_or_else(|_| panic!("{args:?}: {s}"));
    assert_eq!(err["ok"], false);
    assert!(err["error"].is_string() && !s.contains("vwt merge"), "{s}");
    assert_eq!(before, state(p));
    s
}

#[test]
fn shelf_show_preserves_line_breaks_and_escapes_controls() {
    let t = repo();
    let p = t.path();
    fs::write(p.join("a"), "first\nsecond\nthird\x1b[31m\n").unwrap();
    let saved = json_cli(p, &["shelf", "save", "--paths", "a"]);
    let text = cli(p, &["shelf", "show", saved["shelf_id"].as_str().unwrap()]);
    assert!(text.contains("+first\n+second\n"), "{text:?}");
    assert!(!text.contains("\\n") && !text.contains('\x1b'), "{text:?}");
}

#[cfg(unix)]
#[test]
fn commit_reports_index_and_unfiltered_sanitized_hook_lines() {
    use std::os::unix::fs::PermissionsExt;
    for json in [true, false] {
        let t = repo();
        let p = t.path();
        fs::write(p.join("b"), "staged\n").unwrap();
        git(p, &["add", "b"]);
        let hook = p.join(".git/hooks/pre-commit");
        fs::write(
            &hook,
            "#!/bin/sh\nprintf '[fake abcdef0] hook\\n1 file changed\\nunsafe\\033[31m\\n'\n",
        )
        .unwrap();
        fs::set_permissions(hook, fs::Permissions::from_mode(0o755)).unwrap();
        let args = ["commit", "--paths", "a", "-m", "subject"];
        let expected = "[fake abcdef0] hook\n1 file changed\nunsafe\\u{1b}[31m";
        if json {
            let r = json_cli(p, &args);
            assert_eq!(r["branch"], "main");
            assert_eq!(r["commit_oid"], git(p, &["rev-parse", "HEAD"]).trim());
            assert_eq!(r["committed_paths"], json!(["a"]));
            assert_eq!(r["preserved_paths"], json!(["b"]));
            assert_eq!(r["amended"], false);
            assert_eq!(r["hook_output"].as_str().unwrap().trim_end(), expected);
        } else {
            let out = cli(p, &args);
            assert!(out.starts_with("Committed ") && out.contains(&format!(" on main: subject (1 file)\n  a\nPreserved in index: 1 file\nHook output:\n{expected}\n")),"{out:?}");
        }
        assert_eq!(git(p, &["diff", "--cached", "--name-only"]), "b\n");
    }
}

const ALIASES: [&str; 3] = ["DeFaUlT", "cHaNgEs", "иЗмЕнЕнИя"];
#[test]
fn default_aliases_across_selectors_and_mutations() {
    for alias in ALIASES {
        let t = repo();
        let p = t.path();
        json_cli(p, &["changelist", "create", "Other", "--activate"]);
        for verb in ["set-active", "activate"] {
            assert_eq!(
                json_cli(p, &["changelist", verb, alias])["active_id"],
                "default"
            );
            json_cli(p, &["changelist", verb, "Other"]);
        }
        json_cli(p, &["changelist", "move", "Other", "a"]);
        assert_eq!(
            json_cli(p, &["changelist", "move", alias, "a"])["affected_list"]["id"],
            "default"
        );
        assert_eq!(
            json_cli(
                p,
                &["commit", "--changelist", alias, "-m", "test", "--dry-run"]
            )["committed_paths"],
            json!(["a"])
        );
        assert_eq!(
            json_cli(p, &["rollback", "--changelist", alias, "--dry-run"])["rolled_back_paths"],
            json!(["a"])
        );
        let saved = json_cli(p, &["shelf", "save", "--changelist", alias]);
        assert_eq!(saved["shelved_paths"], json!(["a"]));
        let id = saved["shelf_id"].as_str().unwrap();
        assert_eq!(
            json_cli(p, &["shelf", "unshelve", id, "--changelist", alias])["applied"],
            true
        );
        assert_eq!(
            json_cli(p, &["changelist", "list"])["lists"][0]["paths"],
            json!(["a"])
        );
        json_cli(p, &["changelist", "rename", "oThEr", "Renamed"]);
        json_cli(p, &["changelist", "delete", "rENAMED"]);
    }
}
#[test]
fn reserved_names_refuse_without_publication() {
    let t = repo();
    let p = t.path();
    json_cli(p, &["changelist", "create", "Other"]);
    for alias in ALIASES {
        for mut args in [
            vec!["changelist", "delete", alias],
            vec!["changelist", "rename", alias, "New"],
            vec!["changelist", "create", alias],
            vec!["changelist", "rename", "Other", alias],
        ] {
            refuse(p, &args);
            args.push("--dry-run");
            refuse(p, &args);
        }
    }
    let before = state(p);
    assert_eq!(
        json_cli(p, &["changelist", "rename", "Other", "New", "--dry-run"])["dry_run"],
        true
    );
    assert_eq!(state(p), before);
}
#[test]
fn legacy_reserved_collision_requires_disambiguation_before_writes() {
    let t = repo();
    let p = t.path();
    let saved = json_cli(p, &["shelf", "save", "--paths", "a", "--keep-local"]);
    let id = saved["shelf_id"].as_str().unwrap();
    let doc = p.join(".git/vwt/changelists.json");
    for alias in ALIASES {
        let legacy = json!({"schema":1,"revision":1,"places":{"wt0":{"active_id":"default","lists":[{"id":"default","name":"Default","paths":[]},{"id":"cl-old","name":alias.to_lowercase(),"paths":["a"]}]}}});
        fs::write(&doc, legacy.to_string()).unwrap();
        for args in [
            vec!["changelist", "activate", alias],
            vec!["changelist", "set-active", alias],
            vec!["changelist", "move", alias, "a"],
            vec!["changelist", "rename", alias, "New"],
            vec!["changelist", "delete", alias],
            vec!["commit", "--changelist", alias, "-m", "x"],
            vec!["rollback", "--changelist", alias],
            vec!["shelf", "save", "--changelist", alias],
            vec!["shelf", "unshelve", id, "--changelist", alias],
        ] {
            let err = refuse(p, &args);
            assert!(err.contains("cl-old") && err.contains("default"), "{err}");
        }
        assert!(!doc.with_file_name("changelists.json.v1.bak").exists());
    }
    json_cli(p, &["changelist", "rename", "cl-old", "Recovered"]);
}
#[test]
fn atomic_inline_move_untracked_batch_and_hunks() {
    let t = repo();
    let p = t.path();
    fs::write(p.join("new"), "new\n").unwrap();
    fs::write(p.join("b"), "changed\n").unwrap();
    let r = move_to_changelist(
        p,
        "wt0",
        "Other",
        Some("note"),
        &["new".into(), "b".into()],
        &[],
    )
    .unwrap();
    assert!(r.created);
    assert_eq!(r.revision, 1);
    let store = ChangelistStore::new(p.join(".git"));
    let view = store.read_place("wt0").unwrap();
    assert_eq!(view.lists[1].comment, "note");
    assert_eq!(
        json_cli(p, &["changelist", "list"])["lists"][1]["paths"],
        json!(["b", "new"])
    );
    let keys = &view.lists[0].hunks;
    assert_eq!(keys.len(), 2);
    let r = move_to_changelist(p, "wt0", &r.target_id, None, &[], &keys[..1]).unwrap();
    assert!(!r.created);
    assert_eq!(store.read_place("wt0").unwrap().lists[0].hunks.len(), 1);
    move_to_changelist(p, "wt0", "ИЗМЕНЕНИЯ", None, &[], keys).unwrap();
    assert_eq!(store.read_place("wt0").unwrap().lists[0].hunks.len(), 2);
    assert_eq!(
        json_cli(
            p,
            &["commit", "--changelist", "Other", "-m", "test", "--dry-run"]
        )["committed_paths"],
        json!(["b", "new"])
    );
    fs::write(p.join("a"), "different\n").unwrap();
    let before = state(p);
    assert!(move_to_changelist(p, "wt0", "Failed", Some(""), &["new".into()], keys).is_err());
    assert_eq!(state(p), before);
}

#[test]
fn split_list_matches_read_only_status_and_preview() {
    let t = repo();
    let p = t.path();
    cli(p, &["changelist", "create", "Other"]);
    cli(p, &["changelist", "move", "Other", "--hunks", "a:1"]);
    let before = state(p);
    let human = cli(p, &["changelist", "list", "--plain"]);
    assert!(human.contains("Changes · active (1 file)"), "{human}");
    assert_eq!(human.matches("  a · partial, 1 hunk").count(), 2);
    let list = json_cli(p, &["changelist", "list"]);
    let status = json_cli(p, &["status"]);
    let stage = json_cli(p, &["stage", "--dry-run", "a"]);
    assert!(list["generation"].is_number());
    assert_eq!(list["generation"], status["changelist_generation"]);
    assert_eq!(list["generation"], status["generation"]);
    for (i, j) in [(0, 1), (1, 0)] {
        let key = &list["lists"][i]["hunks"][0];
        assert!(key.is_object());
        assert_eq!(key, &status["files"][0]["hunks"][j]["hunk_key"]);
        assert_eq!(key, &stage["hunk_keys"][j]);
    }
    assert_eq!(state(p), before);
}
