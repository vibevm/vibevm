use serde_json::Value;
use std::{fs, path::Path, process::Command};
extern crate vibe_test_support;
fn git(p: &Path, args: &[&str]) {
    let out = Command::new("git")
        .current_dir(p)
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
}
fn host(p: &Path, args: &[&str], home: &Path) -> std::process::Output {
    let out = Command::new(env!("CARGO_BIN_EXE_vibe"))
        .current_dir(p)
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home)
        .env_remove("ORCA_TERMINAL_HANDLE")
        .args(["--offline", "wt"])
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{args:?}: {} {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    out
}
#[test]
fn p1b_hosted_vibe_wt_branch_and_switch_here_parity_json_and_human() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().join("repo");
    fs::create_dir(&root).unwrap();
    git(&root, &["init", "-qb", "main"]);
    git(&root, &["config", "user.name", "Tester"]);
    git(&root, &["config", "user.email", "t@example.invalid"]);
    fs::write(root.join(".gitignore"), "target/\n").unwrap();
    fs::write(root.join(".vwt.toml"), "[[resource]]\nname='db'\nup='echo up:$VWT_BRANCH >> target/resources'\ndown='echo down:$VWT_BRANCH >> target/resources'\n").unwrap();
    git(&root, &["add", "."]);
    git(&root, &["commit", "-qm", "fixture"]);
    fs::create_dir(root.join("target")).unwrap();
    let home = t.path().join("home");
    fs::create_dir(&home).unwrap();
    let listing = host(&root, &["branch", "--json"], &home);
    let listing: Value = serde_json::from_slice(&listing.stdout).unwrap();
    assert_eq!(listing["branches"][0]["name"], "main");
    let preview = host(&root, &["branch", "create", "a", "--dry-run"], &home);
    assert!(String::from_utf8_lossy(&preview.stdout).contains("Would create"));
    let result = host(&root, &["switch", "-c", "a", "--here", "--json"], &home);
    let report: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(report["in_place"], true);
    assert_eq!(report["branch_created"], true);
    assert!(report["project"].is_null());
    let switch = host(&root, &["switch", "main", "--in", "wt0"], &home);
    assert!(
        String::from_utf8_lossy(&switch.stdout).starts_with(&format!(
            "Switched place main (wt0) to branch main\n  path: {}\n",
            root.display()
        ))
    );
    let warning = String::from_utf8_lossy(&switch.stderr);
    assert_eq!(warning.lines().count(), 2, "{warning}");
    assert!(
        warning.starts_with("Warning: resources of slot 0 (db)"),
        "{warning}"
    );
    assert!(
        warning.ends_with("\n  recreate with: vibe wt resources recreate wt0\n"),
        "{warning}"
    );
    let status = host(&root, &["status"], &home);
    assert!(
        String::from_utf8_lossy(&status.stdout)
            .contains("Hooks:      0 active\nTrash:      0 ready\n")
    );
    assert!(!root.join("target/resources").exists());
    host(&root, &["resources", "recreate", "wt0", "--dry-run"], &home);
    assert!(!root.join("target/resources").exists());
    host(&root, &["-y", "resources", "recreate", "wt0"], &home);
    assert_eq!(
        fs::read_to_string(root.join("target/resources")).unwrap(),
        "down:main\nup:main\n"
    );
    host(&root, &["undo"], &home);
    let repo = vibe_wt::RepoContext::discover(&root).unwrap();
    vibe_wt::family::verify_family_invariants(&repo, &[]).unwrap();
}
