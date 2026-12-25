#![deny(unsafe_code)]
//! End-to-end tests for the `mcp` package kind (PROP-027; VIBEVM-SPEC
//! §4.1): the kind installs like any other, its slot carries the
//! `mcp-` prefix, and — the load-bearing law — its exact `=X.Y.Z` pin
//! selects EXACTLY the pinned version of the package it serves, even
//! when the registry offers a newer one. The fixture pair
//! `org.vibevm/pin-server` (kind = mcp, pins `=1.0.0`) and
//! `org.vibevm/pin-stack` (v1.0.0 AND v1.1.0 published) exists for
//! exactly this test.

mod common;
mod foreign_consent;
use foreign_consent::ConsentCommand;

use std::fs;

use common::{UserScratch, fixture_registry};
use specmark::verifies;

#[test]
#[verifies("spec://org.vibevm.core/vibevm/modules/vibe-mcp/PROP-027#kind")]
#[verifies("spec://org.vibevm.core/vibevm/modules/vibe-mcp/PROP-027#exact-pin")]
fn mcp_kind_installs_and_its_exact_pin_selects_the_pinned_stack() {
    let user = UserScratch::new();
    let project = tempfile::tempdir().unwrap();
    user.init_project(project.path());

    user.vibe()
        .arg("install")
        .arg("mcp:org.vibevm/pin-server")
        .arg("--path")
        .arg(project.path())
        .arg("--registry")
        .arg(fixture_registry())
        .arg("--assume-yes")
        .assert()
        .success();

    // The mcp slot materialises under the kind-prefixed dir, tree verbatim
    // (the [[mcp_server]]-referenced binary crate included).
    let slot_dir = common::slot_dir("org.vibevm.pin-server", "1.0.0");
    let mcp_slot = project.path().join(&slot_dir);
    for rel in ["vibe.toml", "crates/pin-server-mcp/src/main.rs"] {
        assert!(
            mcp_slot.join(rel).is_file(),
            "expected `{slot_dir}/{rel}` after install"
        );
    }

    // The exact pin resolved pin-stack at 1.0.0 — NOT the newer 1.1.0 the
    // fixture registry deliberately offers (PROP-027 §2.3: one version
    // set, held by the resolver).
    assert!(
        project
            .path()
            .join(common::slot_rel(
                "org.vibevm.pin-stack",
                "1.0.0",
                "vibe.toml"
            ))
            .is_file(),
        "the pinned stack version must be materialised"
    );
    assert!(
        !project
            .path()
            .join(common::slot_dir("org.vibevm.pin-stack", "1.1.0"))
            .exists(),
        "the newer stack version must NOT be selected over the exact pin"
    );

    // The lockfile records the mcp kind.
    let lock = fs::read_to_string(project.path().join("vibe.lock")).unwrap();
    assert!(lock.contains("kind = \"mcp\""), "{lock}");
    assert!(lock.contains("name = \"pin-server\""), "{lock}");

    // The check gate accepts the resulting project.
    user.vibe()
        .arg("check")
        .arg("--path")
        .arg(project.path())
        .arg("--quiet")
        .assert()
        .success();
}

#[test]
#[verifies("spec://org.vibevm.core/vibevm/modules/vibe-mcp/PROP-027#registration")]
#[verifies("spec://org.vibevm.core/vibevm/modules/vibe-mcp/PROP-027#consent")]
fn mcp_install_registers_and_uninstall_removes_package_servers() {
    let user = UserScratch::new();
    let project = tempfile::tempdir().unwrap();
    user.init_project(project.path());
    user.vibe()
        .arg("install")
        .arg("mcp:org.vibevm/pin-server")
        .arg("--path")
        .arg(project.path())
        .arg("--registry")
        .arg(fixture_registry())
        .arg("--assume-yes")
        .assert()
        .success();

    // Registration: the fixture's server lands in the project's
    // .mcp.json as a DIRECT slot-artifact launch entry (no vibe in the
    // command line), args substituted, marked vibevm-managed. The
    // org.vibevm group rides the consent allowlist.
    user.vibe()
        .arg("mcp")
        .arg("install")
        .arg("--path")
        .arg(project.path())
        .arg("--agent")
        .arg("claude")
        .arg("--scope")
        .arg("project")
        .arg("--what")
        .arg("mcp")
        .arg("--yes")
        .arg("--force")
        .approve()
        .assert()
        .success();
    let cfg_path = project.path().join(".mcp.json");
    let doc: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&cfg_path).unwrap()).unwrap();
    let entry = &doc["mcpServers"]["pin-server"];
    let command = entry["command"].as_str().expect("command string");
    assert!(
        command.contains(&common::slot_dir("org.vibevm.pin-server", "1.0.0"))
            || command.contains(&common::slot_dir("mcp-pin-server", "1.0.0").replace('/', "\\")),
        "command launches the slot artifact directly: {command}"
    );
    assert!(
        !command.contains("vibe.exe") && !command.ends_with("vibe"),
        "no vibe in the runtime path: {command}"
    );
    assert_eq!(entry["args"][0], "--path");
    assert_eq!(
        entry["args"][1].as_str().expect("substituted root"),
        doc["mcpServers"]["pin-server"]["args"][1].as_str().unwrap(),
    );
    assert!(
        entry["args"][1]
            .as_str()
            .unwrap()
            .contains(&*project.path().file_name().unwrap().to_string_lossy()),
        "{{project_root}} substituted to the real root"
    );
    assert_eq!(doc["vibevm"]["managed"][0], "pin-server");
    // vibevm's own product entry rides the same install.
    assert!(doc["mcpServers"]["vibevm"].is_object());

    // A pre-receipt installation carried only the JSON managed marker.
    // A selected reinstall must adopt it even though the payload is unchanged.
    let receipt = project.path().join(".mcp.json.vibevm-mcp.json");
    fs::remove_file(&receipt).unwrap();
    user.vibe()
        .args(["mcp", "install", "mcp:org.vibevm/pin-server", "--path"])
        .arg(project.path())
        .args(["--agent", "claude", "--scope", "project", "--yes"])
        .approve()
        .assert()
        .success();
    assert!(
        receipt.exists(),
        "selected install adopts the legacy marker"
    );

    // Uninstall removes the managed entry AND the sidecar, leaving
    // operator-owned keys (none here beyond vibevm's own) intact.
    user.vibe()
        .arg("mcp")
        .arg("uninstall")
        .arg("--path")
        .arg(project.path())
        .arg("--agent")
        .arg("claude")
        .arg("--scope")
        .arg("project")
        .arg("--config-only")
        .arg("--yes")
        .approve()
        .assert()
        .success();
    let doc: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&cfg_path).unwrap()).unwrap();
    assert!(doc["mcpServers"].get("pin-server").is_none());
    assert!(doc.get("vibevm").is_none(), "sidecar removed whole");
}

#[test]
fn selected_mcp_package_registers_and_removes_codex_project_entry() {
    let user = UserScratch::new();
    let project = tempfile::tempdir().unwrap();
    user.init_project(project.path());
    user.vibe()
        .args(["install", "mcp:org.vibevm/pin-server", "--path"])
        .arg(project.path())
        .arg("--registry")
        .arg(fixture_registry())
        .arg("--assume-yes")
        .assert()
        .success();

    let installed = user
        .vibe()
        .args([
            "mcp",
            "install",
            "mcp:org.vibevm/pin-server@=1.0.0",
            "--path",
        ])
        .arg(project.path())
        .args(["--agent", "codex", "--scope", "project", "--yes", "--quiet"])
        .approve()
        .output()
        .unwrap();
    assert!(
        installed.status.success(),
        "{}",
        String::from_utf8_lossy(&installed.stderr)
    );
    assert!(String::from_utf8_lossy(&installed.stdout).contains("vibe mcp install:"));
    let config = project.path().join(".codex/config.toml");
    let text = fs::read_to_string(&config).unwrap();
    assert!(text.contains("pin-server"), "{text}");
    assert!(text.contains("command"), "{text}");

    let removed = user
        .vibe()
        .args(["mcp", "uninstall", "mcp:org.vibevm/pin-server", "--path"])
        .arg(project.path())
        .args(["--agent", "codex", "--scope", "project", "--yes", "--quiet"])
        .approve()
        .output()
        .unwrap();
    assert!(
        removed.status.success(),
        "{}",
        String::from_utf8_lossy(&removed.stderr)
    );
    assert!(String::from_utf8_lossy(&removed.stdout).contains("vibe mcp uninstall:"));
    let text = fs::read_to_string(config).unwrap();
    assert!(!text.contains("pin-server"), "{text}");
}

#[test]
fn builtin_mcp_requires_exact_plan_consent_and_preserves_foreign_bytes() {
    let user = UserScratch::new();
    let project = tempfile::tempdir().unwrap();
    user.init_project(project.path());
    let config = project.path().join(".mcp.json");
    fs::write(&config, b"{\"foreign\":true}\n").unwrap();
    let run = |verb: &str, extra: &[&str]| {
        let mut cmd = user.vibe();
        cmd.args([
            "mcp", verb, "--agent", "claude", "--scope", "project", "--json",
        ])
        .arg("--path")
        .arg(project.path());
        if verb == "install" {
            cmd.args(["--force", "--what", "both"]);
        }
        cmd.args(extra).output().unwrap()
    };
    for flag in [
        &[][..],
        &["--yes"][..],
        &["--assume-yes"][..],
        &["--unattended"][..],
    ] {
        let output = run("install", flag);
        assert_eq!(
            output.status.code(),
            Some(8),
            "{}",
            String::from_utf8_lossy(&output.stdout)
        );
        let value: serde_json::Value = serde_json::from_slice(&output.stderr).unwrap();
        assert_eq!(value["plan_hash"].as_str().unwrap().len(), 71);
        assert!(
            value["apply_hint"]
                .as_str()
                .unwrap()
                .contains("--apply sha256:")
        );
        assert_eq!(fs::read(&config).unwrap(), b"{\"foreign\":true}\n");
        assert!(!project.path().join(".claude/skills/vibevm").exists());
        assert!(!project.path().join(".mcp.json.vibevm-mcp.json").exists());
    }
    let preview = run("install", &["--dry-run"]);
    assert!(preview.status.success());
    let plan: serde_json::Value = serde_json::from_slice(&preview.stdout).unwrap();
    for entry in plan["changes"]["entries"].as_array().unwrap() {
        assert!(entry.get("before").is_none());
        assert!(entry.get("desired").is_none());
    }
    let hash = plan["plan_hash"].as_str().unwrap();
    assert_eq!(
        run("install", &["--apply", "sha256:wrong"]).status.code(),
        Some(8)
    );
    assert!(run("install", &["--apply", hash]).status.success());
    let before = fs::read(&config).unwrap();
    assert_eq!(run("uninstall", &["--yes"]).status.code(), Some(8));
    assert_eq!(fs::read(&config).unwrap(), before);
    let preview = run("uninstall", &["--dry-run"]);
    let plan: serde_json::Value = serde_json::from_slice(&preview.stdout).unwrap();
    fs::write(
        &config,
        String::from_utf8(before.clone())
            .unwrap()
            .replace("true", "false"),
    )
    .unwrap();
    assert_eq!(
        run(
            "uninstall",
            &["--apply", plan["plan_hash"].as_str().unwrap()]
        )
        .status
        .code(),
        Some(8)
    );
    fs::write(&config, before).unwrap();
    assert!(
        run(
            "uninstall",
            &["--apply", plan["plan_hash"].as_str().unwrap()]
        )
        .status
        .success()
    );
    let final_config: serde_json::Value =
        serde_json::from_slice(&fs::read(config).unwrap()).unwrap();
    assert_eq!(final_config["foreign"], true);
}
