#![deny(unsafe_code)]
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
};
fn run(p: &Path, bin: &str, args: &[&str], ok: bool) -> String {
    let home = p.parent().unwrap();
    let out = Command::new(bin)
        .current_dir(p)
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home)
        .env("VWT_OFFLINE", "1")
        .env_remove("ORCA_TERMINAL_HANDLE")
        .args(args)
        .output()
        .unwrap();
    assert_eq!(
        out.status.success(),
        ok,
        "{args:?}: {} {}",
        String::from_utf8_lossy(&out.stderr),
        String::from_utf8_lossy(&out.stdout)
    );
    String::from_utf8(if ok { out.stdout } else { out.stderr })
        .unwrap()
        .trim_end()
        .into()
}
fn git(p: &Path, args: &[&str]) -> String {
    run(p, "git", args, true)
}
fn vwt(p: &Path, args: &str, ok: bool) -> String {
    run(
        p,
        env!("CARGO_BIN_EXE_vwt"),
        &args.split_whitespace().collect::<Vec<_>>(),
        ok,
    )
}
fn json(p: &Path, args: &str) -> Value {
    serde_json::from_str(&vwt(p, &format!("{args} --json"), true)).unwrap()
}
fn repo() -> (tempfile::TempDir, PathBuf) {
    let t = tempfile::tempdir().unwrap();
    let p = t.path().canonicalize().unwrap().join("main");
    fs::create_dir(&p).unwrap();
    for args in [
        "init -qb main",
        "config user.name Test",
        "config user.email test@example.org",
        "commit --allow-empty -qm init",
    ] {
        git(&p, &args.split_whitespace().collect::<Vec<_>>());
    }
    fs::write(p.join(".git/info/exclude"),"cache_dir\n.env.local\n.env.vwt\nshared_cache\nexplicit_sym\nbad_sym_git_cfg\nparent_only_cache\nother_cache\n").unwrap();
    (t, p)
}
fn add(p: &Path, b: &str) -> PathBuf {
    let w = p.with_file_name(b);
    run(
        p,
        env!("CARGO_BIN_EXE_vwt"),
        &[
            "switch",
            "-c",
            &format!("feat/{b}"),
            "--child",
            "--no-cd",
            "--path",
            w.to_str().unwrap(),
        ],
        true,
    );
    w
}
fn change(w: &Path, n: &str) -> String {
    fs::write(w.join(n), n).unwrap();
    git(w, &["add", n]);
    git(w, &["commit", "-qm", n]);
    git(w, &["rev-parse", "HEAD"])
}
fn link(src: &Path, dst: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(src, dst).unwrap();
    #[cfg(windows)]
    if src.is_dir() {
        std::os::windows::fs::symlink_dir(src, dst).unwrap()
    } else {
        std::os::windows::fs::symlink_file(src, dst).unwrap()
    }
}
fn borrow(a: &Path, k: &Path, n: &str) {
    fs::create_dir_all(a.join(n)).unwrap();
    link(&a.join(n), &k.join(n))
}
fn snap(p: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut map = BTreeMap::new();
    let mut q = vec![p.to_owned()];
    while let Some(d) = q.pop() {
        for e in fs::read_dir(d).unwrap() {
            let f = e.unwrap().path();
            let bytes = if f.is_symlink() {
                fs::read_link(&f)
                    .unwrap()
                    .as_os_str()
                    .as_encoded_bytes()
                    .to_vec()
            } else if f.is_dir() {
                q.push(f.clone());
                vec![]
            } else {
                fs::read(&f).unwrap()
            };
            map.insert(f, bytes);
        }
    }
    map
}
fn has(out: &str, parts: &[&str]) {
    for part in parts {
        assert!(out.contains(part), "missing {part}: {out}")
    }
}
fn lease(p: &Path, k: &Path) -> vibe_wt::lease::ActiveAgentLease {
    vibe_wt::lease::acquire_agent_lease(&p.join(".git"), k, None, "fixture").unwrap()
}
#[test]
fn recursive_remove_handles_unmerged_subtree_per_d10_intra_subtree_symlinks_and_force_delete() {
    let (t, p) = repo();
    let a = add(&p, "a");
    change(&a, "a.txt");
    let kid = add(&a, "kid");
    let b = add(&a, "b");
    change(&b, "b.txt");
    borrow(&a, &kid, "cache_dir");
    fs::write(a.join(".env.local"), "kept").unwrap();
    let ext = add(&p, "ext");
    borrow(&a, &ext, "cache_dir");
    has(
        &vwt(&p, "remove feat/a", false),
        &[
            "--reparent",
            "--recursive",
            &format!("vwt -C {} init --force", ext.display()),
        ],
    );
    #[cfg(unix)]
    fs::remove_file(ext.join("cache_dir")).unwrap();
    #[cfg(windows)]
    fs::remove_dir(ext.join("cache_dir")).unwrap();
    has(
        &vwt(&p, "remove main --recursive", false),
        &["main-worktree"],
    );
    let before = snap(t.path());
    let preview = vwt(&p, "remove feat/a --recursive --dry-run", true);
    has(
        &preview,
        &[
            "\n  Would remove worktree",
            "kept until",
            "release slot",
            ".env.local",
            "keep branch",
            "delete branch",
            "Would remove 3 worktree(s), preserve 2 branch(es), delete 1 branch(es).",
        ],
    );
    has(
        &vwt(&p, "remove feat/a --recursive -D --dry-run", true),
        &["refs/vwt/backup/feat%2Fa/dry-run"],
    );
    assert_eq!(before, snap(t.path()));
    let live = vwt(&p, "remove feat/a --recursive", true);
    let ledger = vibe_wt::ops_trash::trash_status(&p.join(".git")).unwrap();
    let ms = ledger
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["branch"] == "feat/a")
        .unwrap()["retain_until_ms"]
        .as_u64()
        .unwrap();
    let ts = chrono::DateTime::from_timestamp((ms / 1000) as i64, 0)
        .unwrap()
        .format("%Y-%m-%d %H:%M UTC")
        .to_string();
    has(
        &live,
        &[
            &ts,
            "restore with: vwt undo or vwt trash restore",
            "no local tracking ref; push status unknown",
            "Removed 3 worktree(s), preserved 2 branch(es), deleted 1 branch(es).",
        ],
    );
    assert!(!a.exists() && !kid.exists() && !b.exists());
    let c = add(&p, "clean");
    let tip = change(&c, "clean.txt");
    let d = add(&c, "dirty");
    let old = change(&d, "old.txt");
    fs::write(d.join("dirty.txt"), "saved").unwrap();
    let r = json(&p, "remove feat/clean --recursive -D --force");
    let nodes = &r["removed_nodes"];
    let dirty = nodes[0]["backup_ref"].as_str().unwrap();
    assert_eq!(git(&p, &["rev-parse", &format!("{dirty}^1")]), old);
    assert_eq!(git(&p, &["show", &format!("{dirty}:dirty.txt")]), "saved");
    assert_eq!(
        git(&p, &["rev-parse", nodes[1]["backup_ref"].as_str().unwrap()]),
        tip
    );
    let k = add(&p, "keep");
    let tip = change(&k, "keep.txt");
    add(&k, "same");
    let args = "remove feat/keep --recursive --keep-branch";
    let dry = format!("{args} --dry-run");
    has(&vwt(&p, &dry, true), &["delete 0 branch(es)"]);
    for (cmd, key, field) in [
        (&dry[..], "nodes", "would_delete_branch"),
        (args, "removed_nodes", "branch_deleted"),
    ] {
        let r = json(&p, cmd);
        let list = r[key].as_array().unwrap();
        assert_eq!(list.len(), 2);
        assert!(list.iter().all(|n| n[field] == false));
    }
    for name in ["feat/keep", "feat/same"] {
        assert_eq!(git(&p, &["rev-parse", name]), tip)
    }
    let w = add(&p, "drift");
    let oid = change(&w, "drift.txt");
    git(&p, &["update-ref", "refs/remotes/origin/main", &oid]);
    fs::write(
        p.join(".vwt.toml"),
        "[hooks]\npre_remove = ['git update-ref refs/remotes/origin/main main']",
    )
    .unwrap();
    has(
        &vwt(&p, "remove feat/drift --recursive --yes", false),
        &["integration target changed"],
    );
    assert!(w.exists());
    assert_eq!(git(&p, &["rev-parse", "feat/drift"]), oid);
}
#[test]
fn recursive_remove_collects_all_obstacles_without_short_circuiting_or_mutating_and_never_mentions_toml()
 {
    let (t, p) = repo();
    let a = add(&p, "a");
    let one = add(&a, "child-1");
    let two = add(&a, "child-2");
    let three = add(&a, "child-3");
    let ext = add(&p, "ext");
    borrow(&a, &ext, "cache_dir");
    git(&p, &["worktree", "lock", one.to_str().unwrap()]);
    fs::write(one.join("dirty"), "keep").unwrap();
    let _l = lease(&p, &two);
    fs::write(three.join(".gitattributes"), "*.flt filter=marker\n").unwrap();
    fs::write(three.join("x.flt"), "content").unwrap();
    git(&three, &["add", ".gitattributes", "x.flt"]);
    git(&three, &["commit", "-qm", "filter"]);
    git(&p, &["config", "extensions.worktreeConfig", "true"]);
    git(
        &three,
        &[
            "config",
            "--worktree",
            "filter.marker.clean",
            "touch fired; cat",
        ],
    );
    let before = snap(t.path());
    for cmd in [
        "remove feat/a --recursive --dry-run",
        "remove feat/a --recursive",
    ] {
        let err = vwt(&p, cmd, false);
        has(
            &err,
            &[
                "locked",
                "uncommitted changes",
                "leased",
                "external-filter",
                "external symlink borrower",
                "init --force",
            ],
        );
        assert!(!err.contains("TOML") && !err.contains("failed to parse"));
        let after = snap(t.path());
        let changes = before
            .keys()
            .chain(after.keys())
            .filter(|p| before.get(*p) != after.get(*p))
            .collect::<Vec<_>>();
        assert!(changes.is_empty(), "{cmd}: {changes:?}")
    }
}
#[test]
fn reparent_remove_stages_rehydration_from_new_parent_unlinks_missing_and_matches_preview() {
    let (_t, p) = repo();
    let a = add(&p, "a");
    let k = add(&a, "kid");
    let mut cfg = String::new();
    for n in [
        "shared_cache",
        "explicit_sym",
        "bad_sym_git_cfg",
        "parent_only_cache",
    ] {
        borrow(&a, &k, n);
        if n == "parent_only_cache" {
            continue;
        }
        let d = p.join(n);
        fs::create_dir(&d).unwrap();
        fs::write(d.join("file"), "main").unwrap();
        if n != "explicit_sym" {
            link(&p.join(".git/config"), &d.join("sneaky_git"))
        }
        let mode = if n == "shared_cache" {
            "copy"
        } else {
            "symlink"
        };
        cfg.push_str(&format!("[[hydrate]]\npath = '{n}'\nmode = '{mode}'\n"));
    }
    fs::write(k.join(".vwt.toml"), cfg).unwrap();
    let before = snap(_t.path());
    let dry = json(&p, "remove feat/a --reparent --dry-run");
    assert_eq!(before, snap(_t.path()));
    let live = json(&p, "remove feat/a --reparent");
    for key in ["reparent_rehydrated", "reparent_missing"] {
        assert_eq!(dry[key], live[key])
    }
    assert_eq!(
        live["reparent_rehydrated"],
        serde_json::json!(["explicit_sym", "shared_cache"])
    );
    let missing = live["reparent_missing"].as_array().unwrap();
    assert_eq!(missing.len(), 2);
    for (m, name) in missing.iter().zip(["bad_sym_git_cfg", "parent_only_cache"]) {
        assert_eq!(m["rel_path"], name);
        assert!(fs::symlink_metadata(k.join(name)).is_err());
        has(m["remedy"].as_str().unwrap(), &["init"])
    }
    assert!(k.join("explicit_sym").is_symlink());
    assert!(!k.join("shared_cache").is_symlink());
    assert_eq!(
        fs::read_to_string(k.join("shared_cache/file")).unwrap(),
        "main"
    );
    assert!(fs::symlink_metadata(k.join("shared_cache/sneaky_git")).is_err());
    assert!(!a.exists());
}
#[test]
fn reparent_remove_refuses_leased_borrower_external_borrower_hook_drifts_and_quarantines_modified_rollbacks()
 {
    for mode in 0..4 {
        let (_t, p) = repo();
        let a = add(&p, "a");
        let k = add(&a, "kid");
        borrow(&a, &k, "shared_cache");
        let l = k.join("shared_cache");
        let other = a.join("other_cache");
        fs::create_dir(&other).unwrap();
        let _lease = (mode == 0).then(|| lease(&p, &k));
        if mode == 1 {
            borrow(&a, &add(&p, "outsider"), "shared_cache")
        }
        if mode >= 2 {
            let dst = l.display();
            let cmd = if mode == 2 {
                format!("rm {dst} && ln -s {} {dst}", other.display())
            } else {
                format!("rm {dst} && mkdir {dst} && echo precious > {dst}/precious.txt")
            };
            fs::write(
                p.join(".vwt.toml"),
                format!("[hooks]\npre_remove = ['{cmd}']"),
            )
            .unwrap();
        }
        let family = || fs::read(p.join(".git/vwt/family-store/family.json")).unwrap();
        let refs = || snap(&p.join(".git/refs"));
        let before = (family(), refs(), snap(&a));
        let err = vwt(&p, "remove feat/a --reparent --yes", false);
        assert_eq!(before, (family(), refs(), snap(&a)));
        match mode {
            0 => has(&err, &["leased"]),
            1 => has(&err, &["outsider", "init --force"]),
            2 => assert_eq!(fs::read_link(&l).unwrap(), other),
            _ => assert_eq!(
                fs::read_to_string(l.join("precious.txt")).unwrap().trim(),
                "precious"
            ),
        }
    }
}
