//! Subprocess witnesses for authored dialect locations, statuses and changes.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#UNIFIED-SPECDOC-IN-DIALECTS");
mod common;

use assert_cmd::Command;
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
};

const SESSION: &str = "openspec/specs/session/spec.md";
const FEATURE: &str = "specs/001-checkout/spec.md";
const PLAN: &str = "specs/001-checkout/plan.md";
const SESSION_DOC: &str = "spec://org.acme/demo/openspec/session";
const FEATURE_DOC: &str = "spec://org.acme/demo/speckit/001-checkout/spec";
const PLAN_DOC: &str = "spec://org.acme/demo/speckit/001-checkout/plan";
const OPEN: &str = r#"# Session

## Purpose

Sessions keep a signed-in user recognised between requests for a limited time.

## Architecture {#arch kind=req key="session.arch"}

@fact:ARCH_TOKEN Session tokens are opaque 256-bit values. @impl/done

## Requirements

### Requirement: Idle timeout
@status:spec/done
@relates:references spec://org.acme/demo/openspec/session#arch

The system SHALL end idle sessions.

@fact:IDLE_CLOCK Idle timers use monotonic clocks. @impl/done

@fact/code:IDLE_SCHEMA
```sql
CREATE TABLE idle_clock (deadline INTEGER);
```

#### Scenario: Idle expiry

- **WHEN** a session is idle
- **THEN** the session ends
"#;
const KIT: &str = "# Feature Specification: Checkout

## Context

### Operational Risks {#op-risks kind=guide}

@fact:RISK_RETRY Idempotent retries never double-charge. @spec/done

## User Scenarios & Testing

### User Story 1 - Fast Checkout (Priority: P1)

A shopper can complete checkout without waiting for a receipt.

## Requirements

### Functional Requirements

- **FR-001**: @status:impl/done
  System MUST persist payment intents atomically.

  @fact/code:FR001_DDL
  ```sql
  CREATE TABLE payment_intents (id INTEGER PRIMARY KEY);
  ```
";
const KIT_PLAN: &str = "# Checkout implementation plan

## Latency Budget {#latency kind=prop}

@fact:P99_BUDGET Checkout P99 stays under 150ms. @impl/done
";

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn run(cmd: &mut Command) -> String {
    let out = cmd.output().unwrap();
    assert!(
        out.status.success(),
        "{cmd:?}: {}\n{}\n{}",
        out.status,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

fn git(dir: &Path, args: &[&str]) {
    run(Command::new("git")
        .current_dir(dir)
        .args([
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=test@example.invalid",
        ])
        .args(args));
}

struct Overlay {
    tmp: tempfile::TempDir,
    target: PathBuf,
    host: PathBuf,
    user: common::UserScratch,
}

impl Overlay {
    fn new(mode: &str, files: &[(&str, &str)]) -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let f = Self {
            target: tmp.path().join("checkout"),
            host: tmp.path().join("host"),
            tmp,
            user: common::UserScratch::new(),
        };
        for (rel, text) in files {
            write(&f.target, rel, text);
        }
        git(&f.target, &["init", "-b", "main"]);
        git(&f.target, &["add", "."]);
        git(&f.target, &["commit", "-m", "baseline"]);
        run(f
            .user
            .vibe()
            .current_dir(&f.target)
            .args([
                "init",
                "--process-mode",
                mode,
                "--stealth",
                "--stealth-specs",
                "overlay",
                "--vibe-dir",
            ])
            .arg(&f.host)
            .args(["--group", "org.acme", "--name", "demo"]));
        f.cli(&f.target, &["install", "--offline"]);
        f
    }

    fn cli(&self, checkout: &Path, args: &[&str]) -> String {
        // `facts` owns the path flags; the other commands take them at the leaf.
        let split = if args[0] == "facts" { 1 } else { args.len() };
        run(self
            .user
            .vibe()
            .current_dir(self.tmp.path())
            .args(&args[..split])
            .arg("--vibe-dir")
            .arg(&self.host)
            .arg("--source-dir")
            .arg(checkout)
            .args(&args[split..]))
    }

    fn dialect(&self, checkout: &Path) {
        self.cli(checkout, &["dialect", "check"]);
        self.cli(checkout, &["dialect", "sync"]);
    }

    fn location(&self, checkout: &Path, address: &str, rel: &str, start: usize, end: usize) {
        let report: Value =
            serde_json::from_str(&self.cli(checkout, &["where", address, "--json"])).unwrap();
        assert_eq!(report["state"], "unique", "{report}");
        let hit = &report["hits"][0];
        assert_eq!(hit["spec_uri"], address);
        assert_eq!(
            hit["editable_source_path"],
            checkout.join(rel).to_str().unwrap()
        );
        assert_eq!(hit["authored_lines"], json!([start, end]), "{report}");
    }

    // Sync reconciles statuses of registered citations; seed with a different value.
    fn register(&self, doc: &str, ids: &[&str]) {
        for id in ids {
            self.cli(
                &self.target,
                &["facts", "set", &format!("{doc}#{id}"), "spec/work"],
            );
        }
    }

    fn sync_and_check(&self) {
        self.cli(&self.target, &["facts", "sync", "--write"]);
        self.cli(&self.target, &["check"]);
    }

    fn status(&self, doc: &str, id: &str, status: &str) {
        let bytes = fs::read_to_string(self.host.join(common::facts_rel("spec.toml"))).unwrap();
        let registry: toml::Value = toml::from_str(&bytes).unwrap();
        let address = format!("{doc}#{id}");
        let entry = registry["fact"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["address"].as_str() == Some(&address))
            .unwrap_or_else(|| panic!("missing {address} in {bytes}"));
        assert_eq!(entry["status"].as_str(), Some(status), "{address}");
    }
}

fn line(text: &str, marker: &str) -> usize {
    text.lines()
        .position(|s| s.trim().starts_with(marker))
        .unwrap()
        + 1
}

#[test]
fn openspec_rich_facts_where_sync_coverage_and_fold_across_overlay_worktrees() {
    let f = Overlay::new("openspec", &[(SESSION, OPEN)]);
    let other = f.tmp.path().join("linked");
    git(
        &f.target,
        &["worktree", "add", "--detach", other.to_str().unwrap()],
    );
    write(
        &other,
        SESSION,
        &format!("\n<!-- linked checkout -->\n\n{OPEN}"),
    );
    let clock = format!("{SESSION_DOC}#IDLE_CLOCK");
    let clock_line = line(OPEN, "@fact:IDLE_CLOCK");
    let schema = line(OPEN, "@fact/code:IDLE_SCHEMA");
    let end = line(OPEN, "CREATE TABLE idle_clock") + 1;
    assert!(clock_line > line(OPEN, "### Requirement: Idle timeout") && schema > clock_line);
    for (checkout, delta) in [(&f.target, 0), (&other, 3)] {
        f.dialect(checkout);
        f.location(
            checkout,
            &clock,
            SESSION,
            clock_line + delta,
            clock_line + delta,
        );
        f.location(
            checkout,
            &format!("{SESSION_DOC}#IDLE_SCHEMA"),
            SESSION,
            schema + delta,
            end + delta,
        );
    }
    f.register(SESSION_DOC, &["ARCH_TOKEN", "Idle_timeout", "IDLE_CLOCK"]);
    f.sync_and_check();
    for (id, status) in [
        ("ARCH_TOKEN", "impl/done"),
        ("Idle_timeout", "spec/done"),
        ("IDLE_CLOCK", "impl/done"),
    ] {
        f.status(SESSION_DOC, id, status);
    }

    // Coverage counts live requirements, not their individual body facts.
    let arch = format!("{SESSION_DOC}#arch");
    write(
        &f.target,
        "crates/session/src/lib.rs",
        &format!("#[spec(verifies = \"{arch}\")]\nfn verifies_architecture() {{}}\n"),
    );
    let coverage: Value =
        serde_json::from_str(&f.cli(&f.target, &["coverage", "--prefix", &arch, "--json"]))
            .unwrap();
    assert_eq!(coverage["rows"][0]["address"], arch, "{coverage}");
    assert_eq!(
        coverage["rows"][0]["coverage_state"], "edge-present-run-not-observed",
        "{coverage}"
    );

    write(
        &f.target,
        "openspec/changes/tighten-idle/proposal.md",
        "# Tighten idle timeout\n\n## Why\nOperators need to audit session expiry.\n\n## What Changes\nRecord the reason when a session expires.\n",
    );
    let (_, req) = OPEN.split_once("## Requirements\n").unwrap();
    let delta = req.replace(
        "#### Scenario:",
        "@fact:IDLE_AUDIT Audit events record session expiry reason. @spec/done\n\n#### Scenario:",
    );
    write(
        &f.target,
        "openspec/changes/tighten-idle/specs/session/spec.md",
        &format!("## MODIFIED Requirements\n{delta}"),
    );
    f.cli(&f.target, &["change", "pin", "tighten-idle"]);
    f.cli(&f.target, &["change", "apply", "tighten-idle"]);
    let folded = fs::read_to_string(f.target.join(SESSION)).unwrap();
    for marker in ["@fact:IDLE_CLOCK", "@fact:IDLE_AUDIT"] {
        assert!(folded.contains(marker), "{folded}");
    }
    f.cli(&f.target, &["dialect", "sync"]);
    f.register(SESSION_DOC, &["IDLE_AUDIT"]);
    f.sync_and_check();
    f.status(SESSION_DOC, "IDLE_AUDIT", "spec/done");
}

#[test]
fn speckit_rich_facts_where_sync_and_check_end_to_end() {
    let f = Overlay::new("speckit", &[(FEATURE, KIT), (PLAN, KIT_PLAN)]);
    f.dialect(&f.target);
    f.register(FEATURE_DOC, &["RISK_RETRY", "FR-001"]);
    f.register(PLAN_DOC, &["P99_BUDGET"]);
    f.sync_and_check();
    for (doc, id, rel, text, marker, span) in [
        (
            FEATURE_DOC,
            "RISK_RETRY",
            FEATURE,
            KIT,
            "@fact:RISK_RETRY",
            0,
        ),
        (
            FEATURE_DOC,
            "FR001_DDL",
            FEATURE,
            KIT,
            "@fact/code:FR001_DDL",
            3,
        ),
        (
            PLAN_DOC,
            "P99_BUDGET",
            PLAN,
            KIT_PLAN,
            "@fact:P99_BUDGET",
            0,
        ),
    ] {
        let start = line(text, marker);
        f.location(&f.target, &format!("{doc}#{id}"), rel, start, start + span);
    }
    f.status(FEATURE_DOC, "RISK_RETRY", "spec/done");
    f.status(FEATURE_DOC, "FR-001", "impl/done");
    f.status(PLAN_DOC, "P99_BUDGET", "impl/done");
}
