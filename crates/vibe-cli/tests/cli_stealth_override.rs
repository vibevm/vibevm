//! Real Git fixtures: verify both override storage and the worktree/index boundary.
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use tempfile::tempdir;
use vibe_workspace::user_project::stealth::resolve_stealth_override_for_path as lookup;

fn ok(out: Output) -> Vec<u8> {
    assert!(
        out.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
}
fn git(dir: &Path, args: &[&str]) -> Vec<u8> {
    ok(Command::new("git")
        .current_dir(dir)
        .args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
        ])
        .args(args)
        .output()
        .unwrap())
}
fn cli(settings: &Path, dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_vibe"))
        .env("VIBE_SETTINGS", settings)
        .current_dir(dir)
        .args(["--json", "user", "override"])
        .args(args)
        .output()
        .unwrap()
}
fn run(settings: &Path, dir: &Path, args: &[&str]) -> Value {
    serde_json::from_slice(&ok(cli(settings, dir, args))).unwrap()
}
fn clean(dir: &Path) {
    assert_eq!(git(dir, &["status", "--porcelain"]), b"");
}
fn seed(dir: &Path) {
    fs::create_dir(dir).unwrap();
    git(dir, &["init", "-b", "main"]);
    fs::write(dir.join("AGENTS.md"), b"tracked instructions\n").unwrap();
    git(dir, &["add", "AGENTS.md"]);
    git(dir, &["commit", "-m", "seed"]);
}
fn binding(settings: &Path, dir: &Path, args: &[&str]) -> PathBuf {
    let output = run(settings, dir, args);
    let root = lookup(settings, dir).unwrap().unwrap();
    assert_eq!(
        output["root"].as_str().unwrap(),
        vibe_core::machine_json_path(&root)
    );
    let id = root.file_name().unwrap().to_str().unwrap();
    assert_eq!(id.len(), 32);
    assert!(id.bytes().all(|b| b.is_ascii_hexdigit()));
    assert!(root.join("vibe.toml").is_file());
    assert!(root.join("vibevm/vibespecs/boot").is_dir());
    let text = fs::read_to_string(settings.join("override-bindings.toml")).unwrap();
    assert!(text.contains("stealth = true"));
    root
}
#[test]
fn normal_git_only_controls_and_local_round_trip() {
    let t = tempdir().unwrap();
    let repo = t.path().join("clone");
    let settings = t.path().join("settings");
    seed(&repo);
    let exclude = repo.join(".git/info/exclude");
    let before = b"# user-owned, no trailing newline";
    fs::write(&exclude, before).unwrap();
    let root = binding(
        &settings,
        &repo,
        &["init", "--stealth", "--alias", "client"],
    );
    clean(&repo);
    assert!(!repo.join("vibe.toml").exists());
    assert!(!repo.join("CLAUDE.local.md").exists());
    assert_eq!(run(&settings, &repo, &["status"])["alias"], "client");
    assert_eq!(run(&settings, &repo, &["disable"])["enabled"], false);
    assert_eq!(lookup(&settings, &repo).unwrap(), None);
    assert_eq!(run(&settings, &repo, &["enable"])["enabled"], true);
    assert_eq!(lookup(&settings, &repo).unwrap(), Some(root));
    let report = run(&settings, &repo, &["materialize-local"]);
    assert_eq!(report["skipped_tracked"], serde_json::json!(["AGENTS.md"]));
    assert_eq!(
        fs::read(repo.join("AGENTS.md")).unwrap(),
        b"tracked instructions\n"
    );
    assert!(
        fs::read_to_string(&exclude)
            .unwrap()
            .contains("# BEGIN VIBE STEALTH EXCLUDE")
    );
    for name in [
        "CLAUDE.local.md",
        "AGENTS.override.md",
        "QWEN.md",
        "GEMINI.md",
    ] {
        assert!(repo.join(name).is_file());
        git(&repo, &["check-ignore", "-q", name]);
    }
    clean(&repo);
    fs::write(repo.join("QWEN.md"), b"personal\n").unwrap();
    let report = run(&settings, &repo, &["materialize-local", "--remove"]);
    assert_eq!(report["skipped_unmanaged"], serde_json::json!(["QWEN.md"]));
    assert_eq!(fs::read(repo.join("QWEN.md")).unwrap(), b"personal\n");
    assert_eq!(fs::read(&exclude).unwrap(), before);
    fs::remove_file(repo.join("QWEN.md")).unwrap();
    clean(&repo);
}
#[test]
fn bare_database_and_two_worktrees_share_identity_not_pointers() {
    let temp = tempdir().unwrap();
    let dir = temp.path();
    let source = dir.join("seed");
    seed(&source);
    git(dir, &["clone", "--bare", "seed", ".bare"]);
    let bare = dir.join(".bare");
    let a = dir.join("wt-a");
    let b = dir.join("wt-b");
    git(
        &bare,
        &["worktree", "add", "-b", "topic-a", "../wt-a", "main"],
    );
    git(
        &bare,
        &["worktree", "add", "-b", "topic-b", "../wt-b", "main"],
    );
    let settings = dir.join("external");
    let root = binding(&settings, &bare, &["init", "--stealth"]);
    for wt in [&a, &b] {
        clean(wt);
        assert_eq!(lookup(&settings, wt).unwrap(), Some(root.clone()));
        assert!(!wt.join("vibe.toml").exists());
    }
    let refused = cli(&settings, &bare, &["materialize-local"]);
    assert!(!refused.status.success());
    assert!(
        format!(
            "{}{}",
            String::from_utf8_lossy(&refused.stdout),
            String::from_utf8_lossy(&refused.stderr)
        )
        .contains("linked-worktree")
    );
    let ignore = bare.join("info/exclude");
    let original = fs::read(&ignore).unwrap();
    for wt in [&a, &b] {
        let report = run(
            &settings,
            dir,
            &["materialize-local", "--path", wt.to_str().unwrap()],
        );
        assert_eq!(report["skipped_tracked"], serde_json::json!(["AGENTS.md"]));
        clean(wt);
        assert_eq!(
            fs::read(wt.join("AGENTS.md")).unwrap(),
            b"tracked instructions\n"
        );
    }
    assert!(!bare.join("CLAUDE.local.md").exists());
    run(&settings, &a, &["materialize-local", "--remove"]);
    assert!(!a.join("CLAUDE.local.md").exists());
    assert!(b.join("CLAUDE.local.md").is_file());
    clean(&a);
    clean(&b);
    run(&settings, &b, &["materialize-local", "--remove"]);
    clean(&a);
    clean(&b);
    assert_eq!(fs::read(ignore).unwrap(), original);
}
