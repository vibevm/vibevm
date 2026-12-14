//! End-to-end witnesses for family relations and guarded Git mutations.
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};
const VWT: &str = env!("CARGO_BIN_EXE_vwt");
fn text(b: &[u8]) -> String {
    String::from_utf8(b.to_vec()).unwrap()
}
fn ok(o: Output) -> String {
    assert!(
        o.status.success(),
        "{} {}",
        text(&o.stderr),
        text(&o.stdout)
    );
    text(&o.stdout)
}
fn fail(o: Output) -> String {
    assert!(!o.status.success(), "{}", text(&o.stdout));
    text(&o.stderr)
}
fn git(p: &Path, args: &[&str]) -> String {
    ok(Command::new("git")
        .current_dir(p)
        .args(args)
        .output()
        .unwrap())
    .trim_end()
    .into()
}
struct Fixture {
    _tmp: tempfile::TempDir,
    home: PathBuf,
    root: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("primary");
        let home = tmp.path().join("home");
        fs::create_dir(&root).unwrap();
        fs::create_dir(&home).unwrap();
        git(&root, &["init", "-q", "-b", "main"]);
        git(&root, &["config", "user.name", "Tester"]);
        git(&root, &["config", "user.email", "tester@example.invalid"]);
        git(&root, &["commit", "--allow-empty", "-qm", "base"]);
        Self {
            _tmp: tmp,
            home,
            root,
        }
    }
    fn cmd(&self, p: &Path, args: &[&str]) -> Output {
        Command::new(VWT)
            .current_dir(p)
            .env("HOME", &self.home)
            .env("XDG_CONFIG_HOME", &self.home)
            .args(args)
            .output()
            .unwrap()
    }
    fn at(&self, p: &Path, args: &[&str]) -> String {
        ok(self.cmd(p, args))
    }
    fn run(&self, args: &[&str]) -> String {
        self.at(&self.root, args)
    }
    fn add(&self, name: &str, dir: &str, base: &str) -> PathBuf {
        let p = self._tmp.path().join(dir);
        git(
            &self.root,
            &["worktree", "add", "-qb", name, p.to_str().unwrap(), base],
        );
        p
    }
    fn edge(&self, n: &str, p: &str) {
        self.run(&["family", "reparent", n, "--onto", p]);
    }
    fn rows(&self) -> Vec<Value> {
        self.run(&["family", "--format", "json"])
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }
    fn id(&self, branch: &str) -> String {
        self.run(&["family", "lineage", &format!("branch:{branch}")])
            .lines()
            .last()
            .unwrap()
            .into()
    }
}
#[test]
fn wtf_family_tree_pairs_tsv_jsonl_percent_encoding_and_grep_invariants() {
    let f = Fixture::new();
    for i in 1..=10 {
        let dir = if i == 1 && cfg!(unix) {
            "a %\t=folder".into()
        } else {
            format!("d{i}")
        };
        f.add(&format!("b{i}"), &dir, "main");
    }
    let pairs = f.run(&["family", "tree", "--flat"]);
    assert!(pairs.ends_with('\n'));
    assert!(!pairs.contains('\x1b'));
    let lines: Vec<_> = pairs.lines().collect();
    assert_eq!(lines.len(), 11);
    for (i, l) in lines.iter().enumerate() {
        assert!(l.starts_with(&format!("id=wt{i} ")));
        assert_eq!(
            l.split(' ')
                .map(|s| s.split_once('=').unwrap().0)
                .collect::<Vec<_>>(),
            [
                "id", "parent", "depth", "slot", "state", "ahead", "locks", "path"
            ]
        );
        if i > 0 {
            assert!(l.contains(" parent=wt0 "))
        }
    }
    if cfg!(unix) {
        assert!(pairs.contains("a%20%25%09%3Dfolder"))
    }
    let tree = f.run(&["family", "--format", "pairs"]);
    assert!(tree.contains("\n|- id=wt1 "));
    assert!(tree.contains("\n`- id=wt10 "));
    let tsv = f.run(&["family", "--format", "tsv"]);
    for (l, t) in lines.iter().zip(tsv.lines()) {
        assert_eq!(
            l.split(' ')
                .map(|s| s.split_once('=').unwrap().1)
                .collect::<Vec<_>>(),
            t.split('\t').collect::<Vec<_>>()
        )
    }
    let rows = f.rows();
    assert!(rows[0]["parent"].is_null());
    assert!(rows[0]["ahead"].is_null());
    for r in &rows {
        assert_eq!(r.as_object().unwrap().len(), 8);
        assert!(r["depth"].is_u64());
        assert!(Path::new(r["path"].as_str().unwrap()).exists())
    }
    assert_eq!(rows[0]["slot"], serde_json::json!(0));
    assert!(rows[1..].iter().all(|r| r["slot"].is_null()));
    let d1 = &rows[1]["path"];
    f.at(Path::new(d1.as_str().unwrap()), &["init"]);
    assert_eq!(
        f.rows().iter().find(|r| r["path"] == *d1).unwrap()["slot"],
        1
    );
    assert_eq!(
        f.run(&["--json", "family"]),
        f.run(&["family", "tree", "--format", "json"])
    );
    for fmt in ["pairs", "tsv", "human"] {
        let o = f.cmd(&f.root, &["--json", "family", "--format", fmt]);
        assert_eq!(o.status.code(), Some(2));
        assert!(o.stdout.is_empty());
    }
}
#[test]
fn wtf_family_queries_parent_children_siblings_root_lineage_and_reparent() {
    let f = Fixture::new();
    let a = f.add("alpha", "alpha", "main");
    let b = f.add("wt0", "beta", "main");
    let c = f.add("gamma", "gamma", "main");
    let ids = f.rows();
    let aid = f.id("alpha");
    let bid = f.id("wt0");
    let cid = f.id("gamma");
    assert_eq!(f.run(&["family", "parent"]), "");
    f.edge("branch:wt0", "alpha");
    f.edge("gamma", "alpha");
    assert_eq!(
        f.at(&a, &["family", "children", "--id"]),
        format!("{bid}\n{cid}\n")
    );
    assert_eq!(
        f.at(&b, &["family", "siblings", "--path"]),
        format!("{}\n", c.display())
    );
    assert_eq!(
        f.at(&c, &["family", "lineage", "--branch"]),
        "main\nalpha\ngamma\n"
    );
    assert_eq!(f.at(&c, &["family", "root"]), "wt0\n");
    assert_eq!(f.at(&c, &["family", "parent", "@"]), format!("{aid}\n"));
    assert_eq!(f.at(&b, &["family", "children", "--json"]), "");
    assert_eq!(
        f.run(&["family", "children", "id:wt0", "--recursive"])
            .lines()
            .count(),
        3
    );
    assert!(fail(f.cmd(&a, &["family", "root", "wt0"])).contains("ambiguous"));
    fail(f.cmd(&a, &["family", "reparent", "alpha", "--onto", "gamma"]));
    for r in f.rows() {
        let old = ids.iter().find(|row| row["id"] == r["id"]).unwrap();
        assert_eq!(old["slot"], r["slot"]);
        assert_eq!(old["path"], r["path"])
    }
}
#[cfg(unix)]
#[test]
fn wtf_family_readonly_recovery_and_mutating_reparent() {
    let f = Fixture::new();
    f.add("feature", "feature", "main");
    for (args, readonly) in [
        (vec!["family", "root"], true),
        (vec!["syncdb"], false),
        (
            vec!["family", "reparent", "feature", "--onto", "main"],
            false,
        ),
    ] {
        let p = f.root.join("gone");
        fs::create_dir(&p).unwrap();
        let o = Command::new("sh")
            .current_dir(&p)
            .env("HOME", &f.home)
            .env("PWD", &p)
            .args(["-c", "rmdir \"$PWD\" && exec \"$@\"", "sh", VWT])
            .args(args)
            .output()
            .unwrap();
        if readonly {
            assert_eq!(ok(o), "wt0\n")
        } else {
            assert!(text(&o.stderr).contains("command not run"));
            assert!(o.stdout.is_empty())
        }
    }
}
#[test]
fn wtf_merge_defaults_to_linked_family_parent_and_retains_nonleaf_source() {
    let f = Fixture::new();
    let p = f.add("parent", "p", "main");
    let s = f.add("source", "s", "parent");
    let _c = f.add("child", "c", "source");
    f.edge("source", "parent");
    f.edge("child", "source");
    git(&s, &["commit", "--allow-empty", "-qm", "work"]);
    let head = git(&s, &["rev-parse", "HEAD"]);
    let main = git(&f.root, &["rev-parse", "HEAD"]);
    let opts = vibe_wt::MergeOptions {
        expected_target_oid: Some(head.clone()),
        ..Default::default()
    };
    let e = vibe_wt::run_merge(&s, &vibe_wt::WtEnv::empty(), &opts).unwrap_err();
    assert!(e.to_string().contains("target OID"));
    assert_eq!(git(&p, &["rev-parse", "HEAD"]), main);
    assert!(
        f.at(&s, &["merge"])
            .contains("merged; source worktree retained (has living children)")
    );
    assert_eq!(git(&p, &["rev-parse", "HEAD"]), head);
    assert_eq!(git(&f.root, &["rev-parse", "HEAD"]), main);
    assert!(s.exists());
    fail(f.cmd(&s, &["merge", "main", "--target", "parent"]));
}
#[test]
fn wtf_merge_detached_or_missing_parent_requires_explicit_target() {
    let f = Fixture::new();
    let p = f.add("parent", "p", "main");
    let s = f.add("source", "s", "parent");
    f.edge("source", "parent");
    git(&p, &["checkout", "--detach", "-q"]);
    assert!(fail(f.cmd(&s, &["merge"])).contains("explicit --target"));
    assert!(s.is_dir());
    f.at(&s, &["merge", "--target", "main", "--keep"]);
    git(&f.root, &["worktree", "remove", p.to_str().unwrap()]);
    let report = f.at(&s, &["--json", "merge", "--keep"]);
    assert_eq!(
        serde_json::from_str::<Value>(&report).unwrap()["target_branch"],
        "main"
    );
}
#[test]
fn wtf_prune_skips_nonleaf() {
    let f = Fixture::new();
    let p = f.add("parent", "p", "main");
    f.add("child", "c", "parent");
    f.edge("child", "parent");
    let result: Value =
        serde_json::from_str(&f.run(&["--json", "prune", "--dry-run", "--min-age", "0s"])).unwrap();
    assert!(
        result["skipped"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["branch"] == "parent"
                && r["reason"].as_str().unwrap().contains("living children"))
    );
    assert!(p.is_dir());
}
#[test]
fn wtf_recursive_preflight_execution_and_drift() {
    let f = Fixture::new();
    let p = f.add("parent", "parent", "main");
    git(
        &p,
        &["commit", "--allow-empty", "-qm", "parent ahead of main"],
    );
    let root = f.add("sub", "sub", "parent");
    let a = f.add("alpha", "alpha", "parent");
    let b = f.add("beta", "beta", "parent");
    f.edge("sub", "parent");
    f.edge("alpha", "sub");
    f.edge("beta", "sub");
    for flag in ["--reparent"] {
        fail(f.cmd(&p, &["remove", "sub", "--recursive", flag]));
    }
    let aid = f.id("alpha");
    let bid = f.id("beta");
    let rid = f.id("sub");
    fs::write(b.join("dirty"), "untracked").unwrap();
    git(&p, &["worktree", "lock", a.to_str().unwrap()]);
    let opts = ["remove", "sub", "--recursive", "--foreground"];
    let why = fail(f.cmd(&p, &opts));
    assert!(why.contains(&aid) && why.contains(&bid), "{why}");
    assert!(root.exists() && a.exists() && b.exists());
    git(&p, &["worktree", "unlock", a.to_str().unwrap()]);
    fs::remove_file(b.join("dirty")).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // An ignored self-link makes the holder probe unable to inspect its cargo-lock markers.
        fs::write(f.root.join(".git/info/exclude"), "target\n").unwrap();
        std::os::unix::fs::symlink("target", b.join("target")).unwrap();
        let why = fail(f.cmd(&p, &opts));
        assert!(why.contains(&bid) && why.contains("Partial"), "{why}");
        assert!(root.is_dir() && a.is_dir() && b.is_dir());
        fs::remove_file(b.join("target")).unwrap();
        let hook = f.root.join(".git/hooks/reference-transaction");
        fs::write(&hook,format!("#!/bin/sh\nif [ \"$1\" = committed ] && grep -q 'refs/heads/alpha$'; then touch '{}'; fi\n",b.join("changed").display())).unwrap();
        fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
        let why = fail(f.cmd(&p, &opts));
        assert!(
            why.contains(&format!("removed=[\"{aid}\"]"))
                && why.contains(&format!("retained=[\"{bid}\"]"))
                && why.contains(&format!("unattempted=[\"{rid}\"]")),
            "{why}"
        );
        assert!(!a.exists() && b.exists() && root.exists());
        fs::remove_file(hook).unwrap();
        fs::remove_file(b.join("changed")).unwrap();
    }
    f.at(&p, &opts);
    assert!(!root.exists() && !a.exists() && !b.exists());
    for branch in ["alpha", "beta", "sub"] {
        assert!(git(&f.root, &["branch", "--list", branch]).is_empty())
    }
    assert!(p.is_dir());
}
#[test]
fn wtf_remove_parent_names_child_branches_and_remedies() {
    let f = Fixture::new();
    let _billing = f.add("feat/billing", "billing", "main");
    let _api = f.add("feat/billing-api", "billing-api", "feat/billing");
    let ui = f.add("feat/billing-ui", "billing-ui", "feat/billing");
    f.edge("feat/billing-api", "feat/billing");
    f.edge("feat/billing-ui", "feat/billing");
    let msg = fail(f.cmd(&f.root, &["remove", "feat/billing"]));
    assert!(
        msg.contains("cannot remove `feat/billing` because it has living children (`feat/billing-api`, `feat/billing-ui`)")
            && msg.contains("pass `--reparent` to attach them to `main`")
            && msg.contains("or `--recursive` to remove the whole subtree")
            && !msg.contains("failed to parse")
            && !msg.contains("malformed file"),
        "{msg}"
    );
    let err = vibe_wt::family::reserve_remove(
        &vibe_wt::family::FamilyStore::new(&f.root.join(".git")),
        &f.id("feat/billing"),
        false,
    )
    .unwrap_err();
    assert!(
        matches!(err, vibe_wt::WtError::LivingChildren { target, children, reparent_to }
        if target == "feat/billing" && children == "`feat/billing-api`, `feat/billing-ui`" && reparent_to == "main")
    );

    git(&ui, &["checkout", "--detach", "-q"]);
    let msg = fail(f.cmd(&f.root, &["remove", "feat/billing"]));
    assert!(
        msg.contains(&format!(
            "living children (`feat/billing-api`, `{}`)",
            ui.display()
        )) && !msg.contains("feat/billing-ui"),
        "{msg}"
    );
}
#[test]
fn wtf_reparent_remove_preserves_children() {
    let f = Fixture::new();
    let p = f.add("p", "parent", "main");
    let c = f.add("c", "child", "main");
    f.edge("c", "p");
    let id = f.id("c");
    let msg = fail(f.cmd(&f.root, &["remove", "p"]));
    assert!(
        msg.contains("living children (`c`)") && !msg.contains("failed to parse"),
        "{msg}"
    );
    fs::write(p.join("dirty"), "no").unwrap();
    fail(f.cmd(&f.root, &["remove", "p", "--reparent"]));
    assert_eq!(f.at(&c, &["family", "parent", "--branch"]), "p\n");
    fs::remove_file(p.join("dirty")).unwrap();
    f.run(&["remove", "p", "--reparent", "--foreground"]);
    assert_eq!(f.at(&c, &["family", "parent"]), "wt0\n");
    assert_eq!(f.id("c"), id);
}

#[cfg(unix)]
fn tty(p: &Path) -> String {
    let script = r#"
import os,pty,sys,subprocess,errno
master,slave=pty.openpty()
child=subprocess.Popen([sys.argv[1], "family"],stdin=slave,stdout=slave,stderr=slave)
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
        .env("LC_ALL", "C.UTF-8")
        .env("HOME", p.parent().unwrap().join("home"))
        .env("VWT_CONFIG_PATH", p.parent().unwrap().join("absent"))
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap().replace("\r\n", "\n")
}

#[test]
fn human_family_tree_and_undo_remedy() {
    let f = Fixture::new();
    f.add("a", "a", "main");
    f.add("b", "b", "main");
    let ascii = f.run(&["family"]);
    assert!(
        ascii.contains("wt0  main (primary, slot 0, clean"),
        "{ascii}"
    );
    assert!(
        ascii.contains("|- wt1  ") && ascii.contains("`- wt2  "),
        "{ascii}"
    );
    assert_eq!(ascii, f.run(&["family", "tree", "--format", "human"]));
    #[cfg(unix)]
    {
        let unicode = tty(&f.root);
        assert!(
            unicode.contains("├─ wt1  ") && unicode.contains("└─ wt2  "),
            "{unicode}"
        );
    }
    let err = fail(f.cmd(&f.root, &["undo", "nonexistent-op"]));
    assert!(
        err.contains("cannot undo operation")
            && err.contains("Fix: run `vwt undo --list` and `vwt status`"),
        "{err}"
    );
}
