#![deny(unsafe_code)]
//! Differential CLI/library oracles for standalone package-skill projection.

mod common;

use std::fs;

use common::UserScratch;
use serde_json::{Value, json};
use vibe_mcp::agents::Scope;
use vibe_mcp::pkgskill::{DeclaredSkillFilter, prepare_declared_skill_projection};

fn project() -> tempfile::TempDir {
    project_with_include("include = [\"SKILL.md\", \"references/**\"]\n")
}

fn project_with_include(include: &str) -> tempfile::TempDir {
    let project = tempfile::tempdir().unwrap();
    fs::write(
        project.path().join("vibe.toml"),
        r#"[package]
group = "org.example"
name = "skill-cli"
kind = "tool"
version = "0.1.0"
authors = ["Fixture"]
license = "EULA"
description = "fixture"
keywords = ["fixture"]

[[skill]]
name = "demo"
path = "skills/demo"
description = "Demo skill"
"#
        .to_owned()
            + include,
    )
    .unwrap();
    let source = project.path().join("skills/demo");
    fs::create_dir_all(source.join("references")).unwrap();
    fs::write(source.join("SKILL.md"), "demo body").unwrap();
    fs::write(source.join("references/guide.md"), "guide").unwrap();
    fs::write(source.join("noise.txt"), "noise").unwrap();
    project
}

fn run_json(user: &UserScratch, args: &[&str], project: &std::path::Path) -> Value {
    let mut command = user.vibe();
    command
        .arg("--json")
        .arg("skill")
        .args(args)
        .arg("--path")
        .arg(project);
    if matches!(args.first(), Some(&"install" | &"uninstall")) && !args.contains(&"--dry-run") {
        let preview = user
            .vibe()
            .arg("--json")
            .arg("skill")
            .args(args)
            .arg("--path")
            .arg(project)
            .arg("--dry-run")
            .output()
            .unwrap();
        assert!(
            preview.status.success(),
            "{}",
            String::from_utf8_lossy(&preview.stdout)
        );
        let plan: Value = serde_json::from_slice(&preview.stdout).unwrap();
        command.args(["--apply", plan["plan_hash"].as_str().unwrap()]);
    }
    let output = command.output().unwrap();
    assert!(
        output.status.success(),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        output.stderr.is_empty(),
        "successful JSON command leaked stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn list_and_project_dry_run_keep_the_exact_json_contract_and_library_parity() {
    let user = UserScratch::new();
    let project = project();
    let source = project.path().join("skills/demo");

    let listed = run_json(&user, &["list"], project.path());
    assert_eq!(
        listed,
        json!({
            "ok": true,
            "command": "skill:list",
            "project": project.path().display().to_string(),
            "count": 1,
            "skills": [{
                "name": "demo",
                // The owning package's identity (added with managed skill
                // activation, 3d2a5d8a1), the coordinate enable/disable name.
                "package": "org.example/skill-cli",
                "origin": "project",
                "source": vibe_core::machine_json_path(&source),
                "description": "Demo skill",
                "agents": [],
            }],
        })
    );

    let mut cli = run_json(
        &user,
        &[
            "install",
            "--agent",
            "claude",
            "--scope",
            "project",
            "--dry-run",
        ],
        project.path(),
    );
    let direct = prepare_declared_skill_projection(
        project.path(),
        &DeclaredSkillFilter::new(&[], Some("claude")),
        Scope::Project,
    )
    .unwrap()
    .install(true)
    .unwrap();
    assert_eq!(cli["results"], serde_json::to_value(&direct).unwrap());
    for key in ["plan_hash", "apply_hint", "changes"] {
        cli.as_object_mut().unwrap().remove(key);
    }
    assert_eq!(
        cli,
        json!({
            "ok": true,
            "command": "skill:install",
            "unresolved_references": [],
            "project": project.path().display().to_string(),
            "count": 1,
            "results": [{
                "skill": "demo",
                "agent": "claude",
                "scope": "project",
                "path": vibe_core::machine_json_path(
                    &project.path().join(".claude/skills/demo")
                ),
                "status": "would-create",
                "note": null,
            }],
        })
    );
    assert!(!project.path().join(".claude").exists());
}

#[test]
fn install_warns_once_about_an_unshipped_script_reference_and_reports_it_in_json() {
    let user = UserScratch::new();
    let project = project_with_include("");
    let source = project.path().join("skills/demo");
    fs::create_dir_all(source.join("scripts")).unwrap();
    fs::write(source.join("scripts/run.sh"), "#!/bin/sh\n").unwrap();
    fs::write(
        source.join("SKILL.md"),
        "Run `scripts/run.sh` and `scripts/missing.sh`.\n",
    )
    .unwrap();

    let value = run_json(
        &user,
        &[
            "install",
            "--agent",
            "claude",
            "--scope",
            "project",
            "--dry-run",
        ],
        project.path(),
    );
    assert_eq!(
        value["unresolved_references"],
        json!([{"skill":"demo", "file":"SKILL.md", "reference":"scripts/missing.sh"}])
    );

    let output = user
        .vibe()
        .args([
            "skill", "install", "--agent", "claude", "--scope", "project", "--yes", "--path",
        ])
        .arg(project.path())
        .args(["--apply", value["plan_hash"].as_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    let warning =
        "warning: skill demo (SKILL.md) references scripts/missing.sh, which is not shipped";
    assert_eq!(stdout.matches(warning).count(), 1, "{stdout}");
    assert!(
        !stdout
            .lines()
            .any(|line| line.contains("warning:") && line.contains("scripts/run.sh")),
        "{stdout}"
    );
}

#[test]
fn apply_is_idempotent_and_uninstall_keeps_the_standalone_contract() {
    let user = UserScratch::new();
    let project = project();
    let args = [
        "install", "--agent", "claude", "--scope", "project", "--yes",
    ];
    let created = run_json(&user, &args, project.path());
    assert_eq!(created["results"][0]["status"], "created");
    let target = project.path().join(".claude/skills/demo");
    assert_eq!(
        fs::read_to_string(target.join("SKILL.md")).unwrap(),
        "demo body"
    );
    assert!(target.join("references/guide.md").is_file());
    assert!(!target.join("noise.txt").exists());

    let unchanged = run_json(&user, &args, project.path());
    assert_eq!(unchanged["results"][0]["status"], "unchanged");

    let removed = run_json(
        &user,
        &[
            "uninstall",
            "--skill",
            "demo",
            "--agent",
            "claude",
            "--scope",
            "project",
            "--yes",
        ],
        project.path(),
    );
    assert_eq!(removed["results"][0]["status"], "removed");
    assert!(!target.exists());
}

#[test]
fn explicit_user_and_both_scopes_remain_available_without_global_writes_in_dry_run() {
    let user = UserScratch::new();
    let project = project();

    let user_only = run_json(
        &user,
        &[
            "install",
            "--agent",
            "cursor",
            "--scope",
            "user",
            "--dry-run",
        ],
        project.path(),
    );
    assert_eq!(user_only["count"], 1);
    assert_eq!(user_only["results"][0]["scope"], "user");
    assert_eq!(user_only["results"][0]["status"], "skipped");

    let both = run_json(
        &user,
        &[
            "install",
            "--agent",
            "cursor",
            "--scope",
            "both",
            "--dry-run",
        ],
        project.path(),
    );
    assert_eq!(both["count"], 2);
    assert_eq!(both["results"][0]["scope"], "project");
    assert_eq!(both["results"][1]["scope"], "user");
    assert!(
        both["results"]
            .as_array()
            .unwrap()
            .iter()
            .all(|row| row["status"] == "skipped" && row["path"].is_null())
    );
    assert!(!project.path().join(".cursor").exists());
}

#[test]
fn foreign_skill_requires_exact_consent_and_rejects_stale_hash() {
    let user = UserScratch::new();
    let project = project();
    for extra in [
        vec![],
        vec!["--yes"],
        vec!["--assume-yes"],
        vec!["--unattended"],
    ] {
        let out = user
            .vibe()
            .args(["skill", "install", "--agent", "claude", "--json"])
            .arg("--path")
            .arg(project.path())
            .args(extra)
            .output()
            .unwrap();
        assert_eq!(
            out.status.code(),
            Some(8),
            "{}",
            String::from_utf8_lossy(&out.stdout)
        );
        let reply: Value = serde_json::from_slice(&out.stderr).unwrap();
        assert!(reply.to_string().contains("sha256:"));
        assert!(!project.path().join(".claude").exists());
    }
    let preview = run_json(
        &user,
        &["install", "--agent", "claude", "--dry-run"],
        project.path(),
    );
    let hash = preview["plan_hash"].as_str().unwrap();
    fs::write(
        project.path().join("skills/demo/SKILL.md"),
        "changed source",
    )
    .unwrap();
    let out = user
        .vibe()
        .args([
            "skill", "install", "--agent", "claude", "--json", "--apply", hash,
        ])
        .arg("--path")
        .arg(project.path())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(8));
    assert!(!project.path().join(".claude").exists());
    run_json(&user, &["install", "--agent", "claude"], project.path());
    assert_eq!(
        fs::read(project.path().join(".claude/skills/demo/SKILL.md")).unwrap(),
        b"changed source"
    );
}

#[test]
fn blank_skill_selector_is_an_error_even_with_valid_selector() {
    let user = UserScratch::new();
    let project = project();
    let out = user
        .vibe()
        .args([
            "skill",
            "install",
            "--skill",
            "demo",
            "--skill",
            "",
            "--dry-run",
            "--json",
        ])
        .arg("--path")
        .arg(project.path())
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("nonempty skill name"));
    assert!(!project.path().join(".claude").exists());
}

#[test]
fn discard_requires_its_own_exact_hash() {
    let user = UserScratch::new();
    let project = project();
    let ordinary = run_json(
        &user,
        &["install", "--agent", "claude", "--dry-run"],
        project.path(),
    );
    for approval in [
        vec![],
        vec!["--apply", ordinary["plan_hash"].as_str().unwrap()],
    ] {
        let out = user
            .vibe()
            .args([
                "skill",
                "install",
                "--agent",
                "claude",
                "--replace-and-discard-local",
                "--json",
                "--path",
            ])
            .arg(project.path())
            .args(approval)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(8));
    }
    assert!(!project.path().join(".claude").exists());
    run_json(
        &user,
        &[
            "install",
            "--agent",
            "claude",
            "--replace-and-discard-local",
        ],
        project.path(),
    );
}

#[test]
fn discard_without_tty_refuses_even_with_no_pending_changes() {
    let user = UserScratch::new();
    let project = project();
    run_json(&user, &["install", "--agent", "claude"], project.path());
    let out = user
        .vibe()
        .args([
            "skill",
            "install",
            "--agent",
            "claude",
            "--replace-and-discard-local",
            "--path",
        ])
        .arg(project.path())
        .write_stdin("")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(8), "{out:?}");
}

#[test]
fn uninstall_rejects_empty_oversized_and_duplicate_batches_before_discovery() {
    let user = UserScratch::new();
    let tmp = tempfile::tempdir().unwrap();
    for (count, reason) in [(513, "1 to 512"), (2, "duplicate")] {
        let mut cmd = user.vibe();
        cmd.args(["skill", "uninstall", "--dry-run", "--path"])
            .arg(tmp.path().join("missing"));
        for _ in 0..count {
            cmd.args(["--skill", "demo"]);
        }
        let out = cmd.output().unwrap();
        assert!(!out.status.success());
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.contains(reason), "{err}");
    }
    let empty = project();
    let manifest = empty.path().join("vibe.toml");
    let head = fs::read_to_string(&manifest).unwrap();
    fs::write(&manifest, head.split("[[skill]]").next().unwrap()).unwrap();
    let out = user
        .vibe()
        .args(["skill", "uninstall", "--dry-run", "--path"])
        .arg(empty.path())
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("no matching skills"));
}

fn batch_project() -> tempfile::TempDir {
    let p = project();
    let manifest = p.path().join("vibe.toml");
    let mut text = fs::read_to_string(&manifest).unwrap();
    text.push_str("\n[[skill]]\nname = \"second\"\npath = \"skills/second\"\ndescription = \"Second skill\"\n");
    fs::write(manifest, text).unwrap();
    let source = p.path().join("skills/second");
    fs::create_dir(&source).unwrap();
    fs::write(source.join("SKILL.md"), "second body").unwrap();
    p
}

const BATCH: [&str; 7] = [
    "uninstall",
    "--agent",
    "claude",
    "--skill",
    "demo",
    "--skill",
    "second",
];

#[test]
fn uninstall_multiple_explicit_targets_preserves_siblings() {
    let user = UserScratch::new();
    let p = batch_project();
    run_json(&user, &["install", "--agent", "claude"], p.path());
    let root = p.path().join(".claude/skills");
    fs::write(root.join("demo/local"), "mine").unwrap();
    let result = run_json(&user, &BATCH, p.path());
    assert_eq!(result["results"].as_array().unwrap().len(), 2);
    assert!(!root.join("demo/SKILL.md").exists());
    assert!(!root.join("second").exists());
    assert_eq!(fs::read(root.join("demo/local")).unwrap(), b"mine");
}

#[cfg(unix)]
#[test]
fn uninstall_refuses_redirected_provider_root() {
    let user = UserScratch::new();
    let p = project();
    let outside = tempfile::tempdir().unwrap();
    fs::create_dir(p.path().join(".agents")).unwrap();
    std::os::unix::fs::symlink(outside.path(), p.path().join(".agents/skills")).unwrap();
    let out = user
        .vibe()
        .args([
            "skill",
            "uninstall",
            "--skill",
            "demo",
            "--agent",
            "codex",
            "--dry-run",
            "--path",
        ])
        .arg(p.path())
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("symlink"),
        "{out:?}"
    );
    assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
}

#[cfg(unix)]
#[test]
fn later_unwritable_skill_rolls_back_first_skill_and_receipt() {
    use std::os::unix::fs::PermissionsExt;
    let user = UserScratch::new();
    let p = batch_project();
    run_json(&user, &["install", "--agent", "claude"], p.path());
    let root = p.path().join(".claude/skills");
    let receipt = p.path().join(".vibe/package-skills.toml");
    let original = fs::read(&receipt).unwrap();
    fs::write(root.join("demo/local"), "mine").unwrap();
    fs::write(root.join("second/local"), "also mine").unwrap();
    let second = root.join("second");
    let permissions = fs::metadata(&second).unwrap().permissions();
    fs::set_permissions(&second, fs::Permissions::from_mode(0o555)).unwrap();
    if fs::write(second.join("probe"), b"").is_ok() {
        fs::set_permissions(&second, permissions).unwrap();
        return;
    }
    let mut args = BATCH.to_vec();
    args.push("--dry-run");
    let preview = run_json(&user, &args, p.path());
    let out = user
        .vibe()
        .arg("skill")
        .args(BATCH)
        .arg("--path")
        .arg(p.path())
        .arg("--apply")
        .arg(preview["plan_hash"].as_str().unwrap())
        .output()
        .unwrap();
    fs::set_permissions(&second, permissions).unwrap();
    assert!(!out.status.success());
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("staging skill removal"),
        "{out:?}"
    );
    assert_eq!(fs::read(receipt).unwrap(), original);
    for (name, bytes) in [
        ("demo/SKILL.md", "demo body"),
        ("demo/references/guide.md", "guide"),
        ("demo/local", "mine"),
        ("second/SKILL.md", "second body"),
        ("second/local", "also mine"),
    ] {
        assert_eq!(fs::read(root.join(name)).unwrap(), bytes.as_bytes());
    }
    run_json(&user, &BATCH, p.path());
    assert_eq!(fs::read(second.join("local")).unwrap(), b"also mine");
}
