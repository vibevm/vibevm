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

#[test]
fn external_vibe_dir_uses_location_pointer_and_resolves_redirects() {
    let t = tempdir().unwrap();
    let base = t.path().canonicalize().unwrap();
    let repo = base.join("app-src");
    let external = base.join("private-specs/app-vibe");
    let settings = base.join("settings");
    seed(&repo);

    let out = run(
        &settings,
        &base,
        &[
            "init",
            "--stealth",
            "--alias",
            "ext-app",
            "--source-dir",
            repo.to_str().unwrap(),
            "--vibe-dir",
            external.to_str().unwrap(),
        ],
    );
    assert_eq!(
        out["root"].as_str().unwrap(),
        vibe_core::machine_json_path(&external)
    );
    assert!(external.join("vibe.toml").is_file());
    assert!(external.join("vibevm/vibespecs/boot").is_dir());
    clean(&repo);
    assert!(!repo.join("vibe.toml").exists());

    // Slot inside settings/project-overrides/<id> holds location.toml, NOT vibe.toml.
    let slot = fs::read_dir(settings.join("project-overrides"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    assert!(!slot.join("vibe.toml").exists());
    let ptr = fs::read_to_string(slot.join("location.toml")).unwrap();
    assert!(ptr.contains(&external.display().to_string()));

    // Lookup and materialize-local resolve straight to the external vibe project.
    assert_eq!(lookup(&settings, &repo).unwrap(), Some(external.clone()));
    run(
        &settings,
        &base,
        &["materialize-local", "--source-dir", repo.to_str().unwrap()],
    );
    let redirect = fs::read_to_string(repo.join("CLAUDE.local.md")).unwrap();
    assert!(
        redirect.contains(
            &external
                .join("vibevm/vibespecs/boot/SYSTEM.md")
                .display()
                .to_string()
        )
    );
    clean(&repo);
}

#[test]
fn vibe_init_stealth_and_agent_cli_overrides_work_end_to_end() {
    let t = tempdir().unwrap();
    let base = t.path().canonicalize().unwrap();
    let repo = base.join("service-src");
    let external = base.join("my-vibe-projects/service-vibe");
    let override_vibe = base.join("other-vibe");
    let settings = base.join("settings");
    seed(&repo);

    // 1. Initialize stealth project via `vibe init --stealth --source-dir ... --vibe-dir ...`
    ok(Command::new(env!("CARGO_BIN_EXE_vibe"))
        .env("VIBE_SETTINGS", &settings)
        .current_dir(&base)
        .args([
            "init",
            "--stealth",
            "--source-dir",
            repo.to_str().unwrap(),
            "--vibe-dir",
            external.to_str().unwrap(),
            "--stealth-alias",
            "svc",
            "--group",
            "org.demo",
            "--name",
            "service-vibe",
            "--license",
            "GPLv3",
        ])
        .output()
        .unwrap());

    clean(&repo);
    assert!(!repo.join("vibe.toml").exists());
    let manifest = fs::read_to_string(external.join("vibe.toml")).unwrap();
    assert!(manifest.contains("group = \"org.demo\""));
    assert!(manifest.contains("name = \"service-vibe\""));
    assert!(manifest.contains("license = \"GPLv3\""));
    assert_eq!(lookup(&settings, &repo).unwrap(), Some(external.clone()));

    // 2. Register a dummy agent launcher and verify both stealth auto-resolve and explicit --vibe-dir.
    fs::write(
        settings.join("agents.toml"),
        "[launchers.demo]\nkind = \"claude\"\ncommand = [\"echo\"]\n",
    )
    .unwrap();
    let auto_plan: Value = serde_json::from_slice(&ok(Command::new(env!("CARGO_BIN_EXE_vibe"))
        .env("VIBE_SETTINGS", &settings)
        .current_dir(&base)
        .args([
            "agent",
            "demo",
            "--source-dir",
            repo.to_str().unwrap(),
            "--dry-run",
            "--json",
        ])
        .output()
        .unwrap()))
    .unwrap();
    assert_eq!(auto_plan["source_kind"], "stealth-override");
    assert_eq!(auto_plan["delivery_mode"], "stealth-boot");
    assert!(
        auto_plan["argv"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v.as_str() == Some("--add-dir"))
    );
    assert_eq!(
        PathBuf::from(auto_plan["target_dir"].as_str().unwrap()),
        repo
    );
    assert_eq!(
        PathBuf::from(auto_plan["source_root"].as_str().unwrap()),
        external
    );

    // 2b. Actual launch without SYSTEM-TEMPLATE.md writes a checkout-specific boot lane and injects it.
    let launched = String::from_utf8(ok(Command::new(env!("CARGO_BIN_EXE_vibe"))
        .env("VIBE_SETTINGS", &settings)
        .current_dir(&base)
        .args(["agent", "demo", "--source-dir", repo.to_str().unwrap()])
        .output()
        .unwrap()))
    .unwrap();
    assert!(launched.contains("--append-system-prompt-file"));
    let key = vibe_workspace::user_project::stealth::checkout_key(&repo).unwrap();
    let lane = format!("STEALTH-BOOT-{key}.md");
    assert!(launched.contains(&lane));
    assert!(launched.contains("--add-dir"));
    assert!(launched.contains(&external.display().to_string()));
    assert!(
        external
            .join("vibevm/vibespecs/boot/local")
            .join(lane)
            .is_file()
    );
    clean(&repo);

    // 3. Explicit --vibe-dir overrides the bound stealth location on the fly.
    fs::create_dir_all(&override_vibe).unwrap();
    fs::write(
        override_vibe.join("vibe.toml"),
        "[project]\nname = \"override\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    let explicit_plan: Value =
        serde_json::from_slice(&ok(Command::new(env!("CARGO_BIN_EXE_vibe"))
            .env("VIBE_SETTINGS", &settings)
            .current_dir(&base)
            .args([
                "agent",
                "demo",
                "--source-dir",
                repo.to_str().unwrap(),
                "--vibe-dir",
                override_vibe.to_str().unwrap(),
                "--dry-run",
                "--json",
            ])
            .output()
            .unwrap()))
        .unwrap();
    assert_eq!(explicit_plan["source_kind"], "explicit-vibe-dir");
    assert_eq!(
        PathBuf::from(explicit_plan["target_dir"].as_str().unwrap()),
        repo
    );
    assert_eq!(
        PathBuf::from(explicit_plan["source_root"].as_str().unwrap()),
        override_vibe
    );
}
