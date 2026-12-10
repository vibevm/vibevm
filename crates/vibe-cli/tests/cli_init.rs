//! Integration tests for `vibe init`.
//!
//! Spec: `VIBEVM-SPEC.md` §11.1 and the M0 acceptance checklist in §16.
//!
//! Every command here is built by [`common::UserScratch`], never by a
//! local builder. `vibe init` resolves its author `--author` →
//! `<settings>/config.toml` `[init] last_author` → `git config user.name`
//! and writes the result back to that same file when it differs, so a
//! command pointed at the real home both *reads* the developer's name and
//! — on a machine where `last_author` is unset — *writes* into their
//! `~/.vibe/config.toml`. That was F-056, and it existed because this file
//! carried a builder of its own that set `VIBE_NO_DEFAULT_REGISTRY` and
//! stopped there.

use std::fs;

use predicates::prelude::*;

mod common;

#[path = "cli_init/init_gitignore.rs"]
mod init_gitignore;
#[cfg(test)]
#[path = "cli_init/init_package_host_format.rs"]
mod init_package_host_format;
#[path = "cli_init/init_root_roles.rs"]
mod init_root_roles;

use common::UserScratch;

#[test]
fn init_creates_expected_layout() {
    let user = UserScratch::new();
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("demo-project");
    fs::create_dir(&project).unwrap();
    let path = project.as_path();

    user.vibe()
        .arg("init")
        .arg("--path")
        .arg(path)
        .assert()
        .success();

    for rel in [
        "CLAUDE.md".to_string(),
        "AGENTS.md".to_string(),
        "GEMINI.md".to_string(),
        common::boot_rel("00-core.md"),
        common::boot_rel("90-user.md"),
        common::index_rel(),
        "vibe.toml".to_string(),
        "vibe.lock".to_string(),
        ".vibe/.gitignore".to_string(),
        ".gitignore".to_string(),
    ] {
        assert!(
            path.join(&rel).exists(),
            "expected `{rel}` to exist after init"
        );
    }
    // The WAL file is NOT created by default — WAL discipline is a
    // project convention, not part of the package manager's contract.
    // Operators who want the WAL protocol install it explicitly via
    // `vibe install org.vibevm/wal` or write the file themselves.
    let wal_rel = vibe_core::machine_json_path(&vibe_core::layout::current_wal_md());
    assert!(
        !path.join(&wal_rel).exists(),
        "`{wal_rel}` must NOT be created by default; it's a project convention, not part of the package manager"
    );

    // CLAUDE.md / AGENTS.md / GEMINI.md each carry vibevm's managed
    // `<vibevm>` block (PROP-012), identical in all three.
    let claude = fs::read_to_string(path.join("CLAUDE.md")).unwrap();
    let agents = fs::read_to_string(path.join("AGENTS.md")).unwrap();
    let gemini = fs::read_to_string(path.join("GEMINI.md")).unwrap();
    assert_eq!(claude, agents);
    assert_eq!(agents, gemini);
    assert!(
        claude.contains("<vibevm>") && claude.contains("</vibevm>"),
        "CLAUDE.md must carry the managed <vibevm> block: {claude}"
    );
    assert!(claude.contains(&common::index_rel()));

    // vibe.toml should parse as a valid Manifest.
    let manifest_text = fs::read_to_string(path.join("vibe.toml")).unwrap();
    let parsed = vibe_core::manifest::Manifest::parse_str(&manifest_text).unwrap();
    assert_eq!(parsed.require_project().unwrap().version, "0.0.1");
    assert!(
        parsed
            .require_project()
            .unwrap()
            .name
            .ends_with(path.file_name().unwrap().to_str().unwrap())
            || parsed.require_project().unwrap().name
                == path.file_name().unwrap().to_str().unwrap()
    );

    // Empty lockfile parses back and carries the expected metadata.
    let lock_text = fs::read_to_string(path.join("vibe.lock")).unwrap();
    let lock: vibe_core::manifest::Lockfile = toml::from_str(&lock_text).unwrap();
    assert!(lock.packages.is_empty());
    assert!(lock.meta.generated_by.starts_with("vibe "));
}

#[test]
fn init_is_idempotent() {
    let user = UserScratch::new();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();

    // First run.
    user.vibe()
        .arg("init")
        .arg("--path")
        .arg(path)
        .assert()
        .success();

    // Mark boot/00-core.md with a user edit, then re-init.
    let user_marker = "# EDITED BY USER\n";
    let core_path = path.join(common::spec_rel("boot/00-core.md"));
    fs::write(&core_path, user_marker).unwrap();

    user.vibe()
        .arg("init")
        .arg("--path")
        .arg(path)
        .assert()
        .success()
        .stdout(predicate::str::contains("kept"));

    // Second run must NOT overwrite the user's edit.
    let after = fs::read_to_string(&core_path).unwrap();
    assert_eq!(after, user_marker, "00-core.md must be preserved");
}

#[test]
fn init_stack_flag_sets_active_stack() {
    let user = UserScratch::new();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    let registry = tempfile::tempdir().unwrap();
    let stack = registry
        .path()
        .join("org.example")
        .join("rust-cli")
        .join("v1.0.0");
    fs::create_dir_all(&stack).unwrap();
    fs::write(
        stack.join("vibe.toml"),
        "[package]\ngroup = \"org.example\"\nname = \"rust-cli\"\nkind = \"stack\"\nversion = \"1.0.0\"\nepoch = 1\n",
    )
    .unwrap();

    // `--stack` writes the requested activation into the new manifest, but
    // strict world admission cannot accept it until that stack is installed.
    user.vibe()
        .arg("init")
        .arg("--path")
        .arg(path)
        .arg("--stack")
        .arg("rust-cli")
        .assert()
        .failure()
        .stderr(predicate::str::contains("names no installed stack"));
    user.vibe()
        .arg("install")
        .arg("org.example/rust-cli@=1.0.0")
        .arg("--path")
        .arg(path)
        .arg("--registry")
        .arg(registry.path())
        .arg("--assume-yes")
        .assert()
        .success();

    user.vibe()
        .arg("init")
        .arg("--path")
        .arg(path)
        .arg("--stack")
        .arg("rust-cli")
        .assert()
        .success();

    let manifest_text = fs::read_to_string(path.join("vibe.toml")).unwrap();
    let parsed = vibe_core::manifest::Manifest::parse_str(&manifest_text).unwrap();
    assert_eq!(
        parsed.active.as_ref().and_then(|a| a.stack.as_deref()),
        Some("rust-cli")
    );
}

#[test]
fn init_custom_name() {
    let user = UserScratch::new();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();

    user.vibe()
        .arg("init")
        .arg("--path")
        .arg(path)
        .arg("--name")
        .arg("my-special-project")
        .assert()
        .success();

    let manifest_text = fs::read_to_string(path.join("vibe.toml")).unwrap();
    let parsed = vibe_core::manifest::Manifest::parse_str(&manifest_text).unwrap();
    assert_eq!(parsed.require_project().unwrap().name, "my-special-project");
}

#[test]
fn init_json_output_parses() {
    let user = UserScratch::new();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();

    let out = user
        .vibe()
        .arg("--json")
        .arg("init")
        .arg("--path")
        .arg(path)
        .output()
        .unwrap();
    assert!(out.status.success());

    let stdout = String::from_utf8(out.stdout).unwrap();
    let v: serde_json::Value = serde_json::from_str(&stdout).expect("stdout must be valid JSON");
    assert_eq!(v["ok"], true);
    assert_eq!(v["command"], "init");
    // 11 files created by default: the two boot snippets, vibe.toml,
    // vibe.lock (manifest + lockfile), .vibe/.gitignore, .gitignore
    // (root), and the 4 generated boot artifacts — the boot manifest
    // plus the managed `<vibevm>` block in CLAUDE.md / AGENTS.md /
    // GEMINI.md (PROP-009 / PROP-012). The WAL is NOT created — it's a
    // project convention. The publication owner's coordination file is
    // also part of the actual written footprint, and must be reported.
    assert_eq!(v["created"], 11);
    assert_eq!(v["kept"], 0);
    let lock = common::boot_rel(vibe_core::layout::BOOT_ARTIFACTS_LOCK);
    let rows = v["outcomes"].as_array().unwrap();
    assert_eq!(rows.len(), 11);
    assert_eq!(rows.iter().filter(|row| row["path"] == lock).count(), 1);
    assert!(path.join(lock).is_file());
}

#[test]
fn init_quiet_emits_single_line() {
    let user = UserScratch::new();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();

    let out = user
        .vibe()
        .arg("--quiet")
        .arg("init")
        .arg("--path")
        .arg(path)
        .output()
        .unwrap();
    assert!(out.status.success());

    let stdout = String::from_utf8(out.stdout).unwrap();
    let trimmed = stdout.trim();
    assert!(
        !trimmed.contains('\n'),
        "quiet output must be single line: {trimmed:?}"
    );
    assert!(trimmed.contains("vibe init:"));
}

#[test]
fn init_version() {
    let user = UserScratch::new();
    user.vibe().arg("version").assert().success();
    user.vibe().arg("--version").assert().success();
}

/// `vibe init package <group>/<name>` scaffolds a boot snippet whose
/// provenance marker names the package by its OWN coordinate. The marker used
/// to be formatted as `org.{group}/{name}`, so the group `org.example` was
/// written `org.org.example/my-skills` — a coordinate that addresses nothing —
/// and a group outside the `org.` convention was renamed in the same line.
/// Both spellings are pinned here: the `org.`-prefixed group and one without.
#[test]
fn init_package_boot_snippet_names_the_group_once() {
    let user = UserScratch::new();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();

    // A group must be a reverse-FQDN, so "one that does not start with `org.`"
    // is `com.acme`, not a bare word.
    for (group, name) in [("org.example", "my-skills"), ("com.acme", "house-rules")] {
        user.vibe()
            .arg("init")
            .arg("package")
            .arg(format!("{group}/{name}"))
            .arg("--kind")
            .arg("flow")
            .arg("--path")
            .arg(path)
            .assert()
            .success();

        let snippet = path
            .join(common::pack_rel(&format!("{group}/{name}/v0.1.0")))
            .join(common::boot_rel(&format!("10-flow-{name}.md")));
        let body = fs::read_to_string(&snippet)
            .unwrap_or_else(|e| panic!("reading the scaffolded snippet {snippet:?}: {e}"));
        assert!(
            body.contains(&format!(
                "<!-- vibe:static {group}/{name} — boot snippet -->"
            )),
            "the marker must name `{group}/{name}` verbatim; got:\n{body}"
        );
        assert!(
            !body.contains(&format!("org.{group}/")),
            "the marker must not prefix the group with a second `org.`; got:\n{body}"
        );
    }
}

#[test]
fn init_default_has_no_project_registries() {
    // Since the default pair (vibespecs GitHub + GitVerse) moved from
    // the project `vibe.toml` to the machine-global `~/.vibe/registry.toml`
    // (seeded by `ensure_default_global_registry`), a default `vibe init`
    // produces a project `vibe.toml` with NO `[[registry]]` sections.
    // The project stays clean of registry boilerplate; a project only
    // carries `[[registry]]` entries it needs *beyond* the machine default.
    let user = UserScratch::new();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();

    user.vibe()
        .arg("init")
        .arg("--path")
        .arg(path)
        .assert()
        .success();

    let manifest_text = fs::read_to_string(path.join("vibe.toml")).unwrap();
    let parsed = vibe_core::manifest::Manifest::parse_str(&manifest_text).unwrap();
    assert_eq!(
        parsed.registries.len(),
        0,
        "default `vibe init` writes no [[registry]] blocks (they live in \
         ~/.vibe/registry.toml now); got: {manifest_text}"
    );
    assert!(
        !manifest_text.contains("[[registry]]"),
        "project vibe.toml must not contain [[registry]]: {manifest_text}"
    );
}

#[test]
fn init_no_registry_flag_omits_section() {
    let user = UserScratch::new();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();

    user.vibe()
        .arg("init")
        .arg("--path")
        .arg(path)
        .arg("--no-registry")
        .assert()
        .success();

    let manifest_text = fs::read_to_string(path.join("vibe.toml")).unwrap();
    let parsed = vibe_core::manifest::Manifest::parse_str(&manifest_text).unwrap();
    assert!(
        parsed.registries.is_empty(),
        "[[registry]] must be absent after --no-registry: {manifest_text}"
    );
    assert!(!manifest_text.contains("[[registry]]"));
    assert!(!manifest_text.contains("[registry]"));
}

#[test]
fn init_registry_url_override() {
    // `--registry-url` replaces both default registries with a single
    // operator-controlled one. The GitVerse fall-through default is
    // intentionally dropped — the operator who supplied a custom URL
    // is asking for an explicit, single-source layout.
    let user = UserScratch::new();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();

    user.vibe()
        .arg("init")
        .arg("--path")
        .arg(path)
        .arg("--registry-url")
        .arg("git+https://example.test/registry.git")
        .arg("--registry-ref")
        .arg("develop")
        .assert()
        .success();

    let manifest_text = fs::read_to_string(path.join("vibe.toml")).unwrap();
    let parsed = vibe_core::manifest::Manifest::parse_str(&manifest_text).unwrap();
    assert_eq!(
        parsed.registries.len(),
        1,
        "--registry-url replaces defaults with a single entry; got: {manifest_text}"
    );
    let reg = parsed
        .primary_registry()
        .expect("[[registry]] should exist");
    assert_eq!(reg.url, "git+https://example.test/registry.git");
    assert_eq!(reg.r#ref, "develop");
    // A custom registry inherits the project-wide `fqdn` default.
    assert_eq!(reg.naming, vibe_core::manifest::NamingConvention::Fqdn);
    // Non-default ref must be serialized.
    assert!(manifest_text.contains("develop"));
    // GitVerse default must NOT appear when the operator supplied their own URL.
    assert!(!manifest_text.contains(vibe_core::manifest::DEFAULT_REGISTRY_GITVERSE_URL));
}

#[test]
fn init_registry_url_and_no_registry_conflict() {
    let user = UserScratch::new();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();

    user.vibe()
        .arg("init")
        .arg("--path")
        .arg(path)
        .arg("--registry-url")
        .arg("git+file:///whatever")
        .arg("--no-registry")
        .assert()
        .failure();
}

/// Regenerated artifacts have their own count and the trailer records the full root.
#[test]
fn init_package_counts_regenerated_files() {
    let user = UserScratch::new();
    let private = tempfile::tempdir().unwrap();
    let home = private.path().join("home");
    let settings = private.path().join("settings");
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&settings).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let out = user
        .vibe()
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("VIBE_SETTINGS", &settings)
        .current_dir(dir.path())
        .args([
            "init",
            "package",
            "org.demo/app1",
            "--kind",
            "app",
            "--unattended",
            "--no-registry",
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("── creating package org.demo/app1 (app, recipe) in "),
        "{stdout}"
    );
    assert!(
        stdout.contains("\n✓ updated  CLAUDE.md · regenerated\n"),
        "{stdout}"
    );
    assert!(
        stdout
            .contains("\n○ kept     vibevm/vibespecs/boot/.vibe-boot-artifacts.lock · retained\n"),
        "{stdout}"
    );
    assert!(stdout.contains("\n  edit the package manifest next\n  vibevm/vibepacks/org.demo/app1/v0.1.0/vibe.toml\n"), "{stdout}");
    let trailer = stdout.lines().last().unwrap();
    assert!(
        trailer.starts_with(
            "✻ initialized package org.demo/app1 · 12 files created · 4 regenerated · "
        ),
        "{stdout}"
    );
    let root = dir.path().canonicalize().unwrap();
    assert!(
        trailer.ends_with(&format!(" · {}", root.display())),
        "{stdout}"
    );
}

fn append_manifest_extension(path: &std::path::Path, declaration: &str) {
    let manifest_path = path.join("vibe.toml");
    let mut manifest = fs::read_to_string(&manifest_path).unwrap();
    manifest.push('\n');
    manifest.push_str(declaration);
    fs::write(manifest_path, manifest).unwrap();
}

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-054#CONTRIB-GRAMMAR")]
fn vibe_check_accepts_a_valid_builtin_log_extension() {
    let user = UserScratch::new();
    let project = tempfile::tempdir().unwrap();
    user.init_project(project.path());
    append_manifest_extension(
        project.path(),
        r#"[[extension]]
id = "announce"
point = "phase:build"
handler = { kind = "builtin", name = "log" }
config = { message = "hello from {phase}" }
"#,
    );

    user.vibe()
        .args(["check", "--path"])
        .arg(project.path())
        .assert()
        .success()
        .stdout(predicate::str::contains("manifest_validity").not())
        .stderr(predicate::str::contains("manifest_validity").not());
}

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-054#CONTRIB-GRAMMAR")]
fn vibe_check_rejects_and_names_an_unknown_nested_extension_field() {
    let user = UserScratch::new();
    let project = tempfile::tempdir().unwrap();
    user.init_project(project.path());
    append_manifest_extension(
        project.path(),
        r#"[[extension]]
id = "announce"
point = "phase:build"
handler = { kind = "builtin", name = "log", mystery = true }
"#,
    );

    user.vibe()
        .args(["check", "--path"])
        .arg(project.path())
        .assert()
        .failure()
        .stdout(predicate::str::contains("unknown field").and(predicate::str::contains("mystery")));
}
