//! Real process witnesses at the checkout/mirror authority boundary.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#UNIFIED-SPECDOC-IN-DIALECTS");
mod common;
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};
const SOURCE: &str = "openspec/specs/session/spec.md";
const SPEC: &str = "# Session\n\n## Purpose\n\nSessions keep a signed-in user recognised between requests for a limited time.\n\n## Requirements\n\n### Requirement: Idle timeout\n\nThe system SHALL end idle sessions.\n\n#### Scenario: Idle\n\n- **WHEN** a session is idle\n- **THEN** the session ends\n";
const URI: &str = "spec://org.acme/demo/openspec/session#Idle_timeout";
fn write(root: &Path, rel: &str, bytes: &str) {
    let file = root.join(rel);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, bytes).unwrap();
}
fn ok(out: Output) -> Vec<u8> {
    assert!(
        out.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
}
fn git(root: &Path, args: &[&str]) {
    ok(Command::new("git")
        .current_dir(root)
        .args([
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=test@example.invalid",
        ])
        .args(args)
        .output()
        .unwrap());
}
struct Fixture {
    tmp: tempfile::TempDir,
    host: PathBuf,
    target: PathBuf,
    user: common::UserScratch,
}
impl Fixture {
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let target = tmp.path().join("checkout");
        let host = tmp.path().join("vibe");
        write(&target, SOURCE, SPEC);
        git(&target, &["init", "-b", "main"]);
        git(&target, &["add", "."]);
        git(&target, &["commit", "-m", "fixture"]);
        let f = Self {
            tmp,
            host,
            target,
            user: common::UserScratch::new(),
        };
        ok(f.run(
            &f.target,
            &[
                "init",
                "--process-mode",
                "openspec",
                "--stealth",
                "--stealth-specs",
                "overlay",
                "--vibe-dir",
                f.host.to_str().unwrap(),
                "--group",
                "org.acme",
                "--name",
                "demo",
            ],
        ));
        f
    }
    fn run(&self, cwd: &Path, args: &[&str]) -> Output {
        self.user
            .vibe()
            .current_dir(cwd)
            .args(args)
            .output()
            .unwrap()
    }
    fn paired(&self, target: &Path, command: &[&str], trailing: &[&str]) -> Output {
        let mut args = command.to_vec();
        args.extend([
            "--vibe-dir",
            self.host.to_str().unwrap(),
            "--source-dir",
            target.to_str().unwrap(),
        ]);
        args.extend(trailing);
        self.run(self.tmp.path(), &args)
    }
    fn json(&self, target: &Path, start: &[&str], end: &[&str]) -> Value {
        serde_json::from_slice(&ok(self.paired(target, start, end))).unwrap()
    }
    fn mirror(&self, target: &Path) -> PathBuf {
        self.host
            .join(".vibe/mirrors")
            .join(vibe_workspace::user_project::stealth::checkout_key(target).unwrap())
            .join("openspec/session.xml")
    }
}
#[test]
fn dialect_facts_sync_fails_closed_on_missing_target_or_absent_mount_preserving_mixed_registry_bytes()
 {
    let f = Fixture::new();
    let native = "spec://org.acme/demo/common/RULE#RULE";
    write(
        &f.host,
        &common::spec_rel("common/RULE.md"),
        "# Rule {#root}\n\n@fact:RULE A rule. @status:impl/done\n",
    );
    for addr in [native, URI] {
        ok(f.paired(&f.target, &["facts"], &["set", addr, "spec/work"]));
    }
    let registry = f.host.join(common::facts_rel("spec.toml"));
    let bytes = fs::read(&registry).unwrap();
    let unbound = common::UserScratch::new()
        .vibe()
        .current_dir(&f.host)
        .args(["facts", "sync", "--write"])
        .output()
        .unwrap();
    assert!(!unbound.status.success());
    assert_eq!(fs::read(&registry).unwrap(), bytes);
    let absent = f.tmp.path().join("empty");
    fs::create_dir(&absent).unwrap();
    assert!(
        !f.paired(&absent, &["facts"], &["sync", "--write"])
            .status
            .success()
    );
    assert_eq!(fs::read(&registry).unwrap(), bytes);
    ok(f.paired(&f.target, &["facts"], &["sync", "--write"]));
    assert_ne!(fs::read(&registry).unwrap(), bytes);
}
#[test]
fn where_resolves_dialect_section_uri_to_editable_file_and_lines_across_worktrees() {
    let f = Fixture::new();
    let other = f.tmp.path().join("other");
    git(
        &f.target,
        &["worktree", "add", "--detach", other.to_str().unwrap()],
    );
    write(&other, SOURCE, &format!("\n\n{SPEC}"));
    ok(f.paired(&other, &["dialect", "sync"], &[]));
    for (target, line) in [(&f.target, 9), (&other, 11)] {
        for query in [URI, "#Idle_timeout"] {
            let report = f.json(target, &["where", query], &["--json"]);
            assert_eq!(report["state"], "unique", "{report}");
            let hit = &report["hits"][0];
            assert_eq!(hit["spec_uri"], URI);
            assert_eq!(
                hit["editable_source_path"],
                target.join(SOURCE).to_str().unwrap()
            );
            assert_eq!(hit["authored_lines"][0], line);
            let end = hit["authored_lines"][1].as_u64().unwrap();
            let text = ok(f.paired(target, &["where", query], &[]));
            assert!(String::from_utf8_lossy(&text).contains(&format!(":{line}-{end}")));
        }
    }
    write(&other, SOURCE, &format!("\n{SPEC}"));
    assert!(
        f.json(&other, &["where", URI], &["--json"])["hits"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    fs::write(f.mirror(&f.target), "tampered").unwrap();
    assert!(
        f.json(&f.target, &["where", URI], &["--json"])["hits"]
            .as_array()
            .unwrap()
            .is_empty()
    );
}
#[test]
fn coverage_resolves_overlay_stealth_target_units_and_code_edges_with_conservative_provenance() {
    let f = Fixture::new();
    ok(f.paired(&f.target, &["install"], &["--offline"]));
    write(
        &f.target,
        "crates/session/src/lib.rs",
        &format!("#[spec(verifies = \"{URI}\")]\nfn verifies_idle_timeout() {{}}\n"),
    );
    let query = || f.json(&f.target, &["coverage", "--prefix", URI], &["--json"]);
    let report = query();
    assert!(report["head"].is_null());
    assert_eq!(report["snapshot"]["map_state"], "unknown");
    let row = &report["rows"][0];
    assert_eq!(row["address"], URI, "{report}");
    assert_eq!(
        row["coverage_state"], "edge-present-run-not-observed",
        "{report}"
    );
    assert_eq!(row["edges"][0]["symbol"], "session::verifies_idle_timeout");
    fs::write(f.mirror(&f.target), "tampered").unwrap();
    assert_eq!(
        query()["rows"][0]["coverage_state"],
        "target-missing-from-map"
    );
}
