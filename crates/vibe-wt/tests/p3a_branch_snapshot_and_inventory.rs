specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);

#[test]
fn p3a1_step0_branch_snapshot_and_inventory_compile_red() {
    let _list = vibe_wt::list_branch_snapshot_dir;
    let _read = vibe_wt::read_branch_snapshot_file;
    let _inv = vibe_wt::inspect_branch_tree_inventory;
    let _: Option<vibe_wt::BranchSnapshotListing> = None;
    let _: Option<vibe_wt::BranchSnapshotFile> = None;
    let _: Option<vibe_wt::BranchTreeInventory> = None;
}

use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use vibe_wt::{family::*, *};

fn git(root: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(root)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim_end().into()
}
fn put(root: &Path, name: &str, bytes: impl AsRef<[u8]>) {
    let path = root.join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}
fn commit(root: &Path) {
    git(root, &["add", "."]);
    git(root, &["commit", "-qm", "fixture"]);
}
fn repo() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    git(tmp.path(), &["init", "-qb", "main"]);
    git(tmp.path(), &["config", "user.name", "Tester"]);
    git(tmp.path(), &["config", "user.email", "tester@example.com"]);
    git(tmp.path(), &["config", "commit.gpgsign", "false"]);
    put(tmp.path(), "src/app.rs", "main-v1");
    put(tmp.path(), "README.md", "readme");
    commit(tmp.path());
    tmp
}
fn digests(root: &Path) -> BTreeMap<PathBuf, String> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<PathBuf, String>) {
        if !dir.exists() {
            return;
        }
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                out.insert(
                    path.strip_prefix(root).unwrap().into(),
                    format!("{:x}", Sha256::digest(fs::read(path).unwrap())),
                );
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}
fn state(root: &Path, checkouts: &[&Path]) -> (String, Vec<String>, BTreeMap<PathBuf, String>) {
    (
        git(root, &["for-each-ref"]),
        checkouts
            .iter()
            .map(|p| git(p, &["status", "--porcelain", "-uall"]))
            .collect(),
        digests(&root.join(".git/vwt")),
    )
}
fn invalid<T: std::fmt::Debug>(result: WtResult<T>) {
    assert!(
        matches!(result, Err(WtError::InvalidInput { .. })),
        "{result:?}"
    );
}

#[test]
fn d4_snapshot_reads_shelved_deferred_and_remote_without_foreign_worktree_leak() {
    let tmp = repo();
    let root = tmp.path();
    git(root, &["switch", "-c", "feat/dormant"]);
    put(root, "src/app.rs", "dormant-v2");
    put(root, "src/only_dormant.rs", "dormant-content");
    put(root, "src/with\ttab\nand space", "exact-name");
    commit(root);
    git(root, &["switch", "main"]);
    git(root, &["branch", "feat/deferred", "feat/dormant"]);
    let wt = tmp.path().join("../").join(format!(
        "{}-wt1",
        root.file_name().unwrap().to_string_lossy()
    ));
    // Keep the linked checkout under a separate temporary owner for automatic cleanup.
    let checkout = tempfile::tempdir().unwrap();
    let wt = checkout.path().join(wt.file_name().unwrap());
    git(
        root,
        &["worktree", "add", wt.to_str().unwrap(), "feat/deferred"],
    );
    let store = FamilyStore::new(&root.join(".git"));
    reconcile(&store).unwrap();
    git(&wt, &["switch", "-c", "hotfix/other"]);
    put(&wt, "src/app.rs", "FOREIGN-DIRTY-SECRET");
    put(&wt, "leak.txt", "SECRET");
    git(
        root,
        &[
            "update-ref",
            "refs/remotes/origin/remote-only",
            "feat/dormant",
        ],
    );
    let before = state(root, &[root, &wt]);
    for full_ref in [
        "refs/heads/feat/dormant",
        "refs/heads/feat/deferred",
        "refs/remotes/origin/remote-only",
    ] {
        let listing = list_branch_snapshot_dir(&wt, full_ref, "").unwrap();
        assert!(listing.read_only);
        assert_eq!(
            listing
                .entries
                .iter()
                .map(|e| e.name.as_str())
                .collect::<Vec<_>>(),
            ["src", "README.md"]
        );
        assert_eq!(listing.entries[0].kind, BranchSnapshotEntryKind::Tree);
        let src = list_branch_snapshot_dir(root, full_ref, "src/").unwrap();
        assert_eq!(
            src.entries
                .iter()
                .map(|e| e.name.as_str())
                .collect::<Vec<_>>(),
            ["app.rs", "only_dormant.rs", "with\ttab\nand space"]
        );
        for (path, expected) in [
            ("src/app.rs", "dormant-v2"),
            ("src/only_dormant.rs", "dormant-content"),
            ("src/with\ttab\nand space", "exact-name"),
        ] {
            assert_eq!(
                read_branch_snapshot_file(&wt, full_ref, path, 100)
                    .unwrap()
                    .content,
                expected.as_bytes()
            );
        }
        invalid(read_branch_snapshot_file(&wt, full_ref, "leak.txt", 100));
    }
    let inv = inspect_branch_tree_inventory(&wt, &WtEnv::empty()).unwrap();
    let deferred = inv
        .nodes
        .iter()
        .find(|n| n.name == "feat/deferred")
        .unwrap();
    assert!(matches!(deferred.home, BranchHome::Deferred { .. }));
    assert_eq!(deferred.dirty_count, None);
    assert_eq!(state(root, &[root, &wt]), before);
}

#[test]
fn d4_snapshot_rejects_traversal_flags_dirs_and_handles_binary_and_truncation() {
    let tmp = repo();
    let root = tmp.path();
    let reference = "refs/heads/main";
    put(root, "bin/data.bin", b"\x00\x01PNG\xff");
    put(root, "docs/big.txt", vec![b'x'; 4096]);
    #[cfg(unix)]
    std::os::unix::fs::symlink("docs/big.txt", root.join("link")).unwrap();
    commit(root);
    for max in [1024, 0] {
        assert!(
            read_branch_snapshot_file(root, reference, "bin/data.bin", max)
                .unwrap()
                .is_binary
        );
    }
    let file = read_branch_snapshot_file(root, reference, "docs/big.txt", 128).unwrap();
    assert!(file.truncated);
    assert_eq!(file.total_bytes, 4096);
    assert_eq!(file.content.len(), 128);
    for path in [
        "../etc",
        "/abs",
        "./docs",
        "docs/big.txt",
        "missing",
        "a//b",
        "docs//",
        "C:/docs",
        "docs\\big.txt",
        "docs/../bin",
        "docs\0",
    ] {
        invalid(list_branch_snapshot_dir(root, reference, path));
    }
    for reference in [
        "--all",
        "HEAD~1",
        "refs/heads/main~1",
        "refs/heads/main^{commit}",
        "refs/heads/../main",
        "refs/heads/main@{0}",
        "refs/heads/main ",
        "refs/tags/main",
    ] {
        invalid(list_branch_snapshot_dir(root, reference, ""));
    }
    for path in ["docs", "../x", "", ":(glob)*.txt"] {
        invalid(read_branch_snapshot_file(root, reference, path, 10));
    }
    #[cfg(unix)]
    {
        assert_eq!(
            read_branch_snapshot_file(root, reference, "link", 100)
                .unwrap()
                .content,
            b"docs/big.txt"
        );
        let listing = list_branch_snapshot_dir(root, reference, "").unwrap();
        assert_eq!(
            listing
                .entries
                .iter()
                .find(|e| e.name == "link")
                .unwrap()
                .kind,
            BranchSnapshotEntryKind::Symlink
        );
    }
    let unborn = tempfile::tempdir().unwrap();
    git(unborn.path(), &["init", "-qb", "main"]);
    invalid(list_branch_snapshot_dir(unborn.path(), reference, ""));
    assert!(
        inspect_branch_tree_inventory(unborn.path(), &WtEnv::empty())
            .unwrap()
            .nodes
            .iter()
            .all(|n| n.tip_oid.is_none() && !n.integrated)
    );
}

#[test]
fn offline_branch_inventory_builds_logical_tree_where_glyphs_and_integration() {
    let tmp = repo();
    let root = tmp.path();
    git(root, &["switch", "-c", "feat/merged"]);
    put(root, "merged", "merged");
    commit(root);
    git(root, &["switch", "main"]);
    git(root, &["merge", "--ff-only", "feat/merged"]);
    git(root, &["switch", "-c", "feat/unmerged"]);
    put(root, "unmerged", "own");
    commit(root);
    git(root, &["switch", "main"]);
    let checkout = tempfile::tempdir().unwrap();
    let wt = checkout.path().join("wt1");
    git(
        root,
        &["worktree", "add", "-b", "feat/base", wt.to_str().unwrap()],
    );
    git(root, &["branch", "feat/child", "feat/base"]);
    git(
        root,
        &["update-ref", "refs/remotes/origin/server-only", "main"],
    );
    git(root, &["update-ref", "refs/remotes/origin/main", "main"]);
    git(
        root,
        &["update-ref", "refs/remotes/origin/nested/HEAD", "main"],
    );
    git(
        root,
        &[
            "symbolic-ref",
            "refs/remotes/origin/HEAD",
            "refs/remotes/origin/main",
        ],
    );
    let store = FamilyStore::new(&root.join(".git"));
    reconcile(&store).unwrap();
    record_branch_target_or_adopt(
        &store,
        "refs/heads/feat/child",
        Some(Some("refs/heads/feat/base".into())),
        None,
        None,
    )
    .unwrap();
    // Exercise the real --here shelf transition rather than fabricating a manifest.
    let switch = |target: &str| {
        run_switch_in_place(
            &wt,
            &WtEnv::empty(),
            &InPlaceSwitchOptions {
                target: target.into(),
                in_place: None,
                create: false,
                base: None,
                execute: vec![],
                no_cd: true,
                yes: true,
                is_tty: false,
            },
        )
        .unwrap()
    };
    switch("feat/child");
    put(&wt, "staged.txt", "staged work");
    git(&wt, &["add", "staged.txt"]);
    switch("feat/base");
    put(&wt, "src/app.rs", "dirty");
    git(
        root,
        &[
            "remote",
            "add",
            "origin",
            "https://invalid.invalid/no-network",
        ],
    );
    let before = state(root, &[root, &wt]);
    let inv = inspect_branch_tree_inventory(root, &WtEnv::empty()).unwrap();
    let index = |name| inv.nodes.iter().position(|n| n.name == name).unwrap();
    let main = &inv.nodes[index("main")];
    assert!(main.is_default);
    assert_eq!(inv.roots[0], index("main"));
    let base = &inv.nodes[index("feat/base")];
    assert_eq!(base.status_glyph, BranchStatusGlyph::Dirty);
    assert!(base.where_label.starts_with("open in wt1"));
    assert_eq!(base.place_path.as_deref(), Some(wt.as_path()));
    assert!(base.dirty_count.unwrap() > 0);
    let child = &inv.nodes[index("feat/child")];
    assert_eq!(child.parent_index, Some(index("feat/base")));
    assert!(base.children.contains(&index("feat/child")));
    assert!(child.has_shelf);
    assert_eq!(child.status_glyph, BranchStatusGlyph::Dirty);
    assert!(child.shelf_summary.as_deref().unwrap().contains("staged"));
    let merged = &inv.nodes[index("feat/merged")];
    assert!(merged.integrated);
    assert_eq!(merged.ahead_of_target, 0);
    let unmerged = &inv.nodes[index("feat/unmerged")];
    assert!(!unmerged.integrated);
    assert_eq!(unmerged.ahead_of_target, 1);
    assert!(unmerged.has_own_commits);
    assert_eq!(unmerged.where_label, "shelved");
    let remote = &inv.nodes[index("origin/server-only")];
    assert!(remote.is_remote);
    assert_eq!(remote.status_glyph, BranchStatusGlyph::RemoteOnly);
    assert_eq!(remote.where_label, "remote (origin)");
    assert!(remote.place_path.is_none());
    assert!(inv.nodes[index("origin/nested/HEAD")].is_remote);
    assert!(
        !inv.nodes
            .iter()
            .any(|n| n.name == "origin/main" || n.name == "origin/HEAD")
    );
    assert_eq!(state(root, &[root, &wt]), before);
}
