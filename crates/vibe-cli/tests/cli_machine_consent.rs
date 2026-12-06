//! End-to-end tests for `R-2=B` ("Machine Mode ≠ Consent"):
//!
//! 1. The 4 destructive wipe surfaces (`vibe clean`, `vibe cache clean --all`,
//!    `vibe uninstall`, and clean-prefixed lifecycle `vibe clean <phase>`)
//!    refuse bare `--json` without `--assume-yes` or `--unattended`, leaving
//!    all state untouched, and succeed when `--assume-yes` or `--unattended`
//!    is supplied.
//! 2. Remaining legacy non-wipe commands emit a single-line deprecation
//!    warning strictly to `stderr` under bare `--json`, keep `stdout` 100%
//!    valid parseable JSON, and stay silent on `stderr` when `--assume-yes`
//!    or `--unattended` is passed explicitly.

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::{UserScratch, fixture_registry};

fn project_with_fixture_registry(user: &UserScratch) -> tempfile::TempDir {
    let project = tempfile::tempdir().unwrap();
    user.init_project(project.path());
    let url = format!(
        "file:///{}",
        fixture_registry().display().to_string().replace('\\', "/")
    );
    let manifest_path = project.path().join("vibe.toml");
    let mut manifest = fs::read_to_string(&manifest_path).unwrap();
    manifest.push_str(&format!(
        "\n[[registry]]\nname = \"fixture\"\nurl = \"{url}\"\n"
    ));
    fs::write(&manifest_path, manifest).unwrap();
    project
}

fn install_alpha(user: &UserScratch, project: &Path) {
    user.vibe()
        .args([
            "install",
            "flow:org.vibevm/integration-alpha",
            "--assume-yes",
            "--path",
        ])
        .arg(project)
        .assert()
        .success();
}

fn alpha_slot(project: &Path) -> PathBuf {
    project.join(common::slot_dir("org.vibevm.integration-alpha", "1.0.0"))
}

fn parse_json_documents(stdout: &[u8]) -> Vec<serde_json::Value> {
    let docs = serde_json::Deserializer::from_slice(stdout)
        .into_iter::<serde_json::Value>()
        .collect::<Result<Vec<_>, _>>()
        .unwrap_or_else(|err| {
            panic!(
                "stdout must be valid JSON ({err}):\n{}",
                String::from_utf8_lossy(stdout)
            )
        });
    assert!(
        !docs.is_empty(),
        "expected at least one JSON document on stdout"
    );
    docs
}

fn assert_refused_json_names_consent_flags(output: &std::process::Output) {
    assert!(
        !output.status.success(),
        "bare `--json` must refuse without explicit consent; stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    if !output.stdout.is_empty() {
        let _ = parse_json_documents(&output.stdout);
    }
    let docs = parse_json_documents(&output.stderr);
    let err = docs
        .last()
        .unwrap()
        .get("error")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_else(|| panic!("JSON refusal envelope must carry `error`: {docs:?}"));
    assert_eq!(docs.last().unwrap()["ok"], serde_json::Value::Bool(false));
    assert!(
        err.contains("--assume-yes") && err.contains("--unattended"),
        "refusal error must direct caller to `--assume-yes` or `--unattended`; got: {err}"
    );
}

#[test]
fn clean_refuses_bare_json_and_succeeds_with_explicit_consent() {
    let user = UserScratch::new();
    let project = project_with_fixture_registry(&user);
    install_alpha(&user, project.path());
    let slot = alpha_slot(project.path());
    let index = project.path().join(common::index_rel());
    assert!(slot.is_dir() && index.is_file());

    // Bare `--json` refuses and leaves all files intact.
    let refused = user
        .vibe()
        .args(["clean", "--json", "--path"])
        .arg(project.path())
        .output()
        .unwrap();
    assert_refused_json_names_consent_flags(&refused);
    assert!(slot.is_dir(), "refused clean must preserve dependency slot");
    assert!(
        index.is_file(),
        "refused clean must preserve generated boot artifact"
    );

    // `--json --assume-yes` succeeds and wipes derived state.
    let accepted = user
        .vibe()
        .args(["clean", "--json", "--assume-yes", "--path"])
        .arg(project.path())
        .output()
        .unwrap();
    assert!(
        accepted.status.success(),
        "stderr:\n{}",
        String::from_utf8_lossy(&accepted.stderr)
    );
    let docs = parse_json_documents(&accepted.stdout);
    assert_eq!(docs.last().unwrap()["ok"], serde_json::Value::Bool(true));
    assert!(!slot.exists(), "accepted clean must wipe dependency slot");
    assert!(
        !index.exists(),
        "accepted clean must wipe generated boot artifact"
    );

    // Re-install and verify `--json --unattended` also succeeds.
    install_alpha(&user, project.path());
    assert!(slot.is_dir());
    let unattended = user
        .vibe()
        .args(["clean", "--json", "--unattended", "--path"])
        .arg(project.path())
        .output()
        .unwrap();
    assert!(
        unattended.status.success(),
        "stderr:\n{}",
        String::from_utf8_lossy(&unattended.stderr)
    );
    let docs = parse_json_documents(&unattended.stdout);
    assert_eq!(docs.last().unwrap()["ok"], serde_json::Value::Bool(true));
    assert!(!slot.exists());
}

#[test]
fn cache_clean_all_refuses_bare_json_and_succeeds_with_explicit_consent() {
    let user = UserScratch::new();
    let store = user.settings.join("cache");
    let seed = |store: &Path| {
        let entry = store.join("org.example/wal/v0.1.0");
        fs::create_dir_all(&entry).unwrap();
        fs::write(entry.join("vibe.toml"), "seeded\n").unwrap();
        entry
    };
    let entry = seed(&store);

    // Bare `--json` refuses and preserves the store entry.
    let refused = user
        .vibe()
        .args(["cache", "clean", "--all", "--json"])
        .output()
        .unwrap();
    assert_refused_json_names_consent_flags(&refused);
    assert!(
        entry.is_dir(),
        "refused cache clean --all must preserve store entries"
    );

    // `--json --assume-yes` succeeds and wipes the store.
    let accepted = user
        .vibe()
        .args(["cache", "clean", "--all", "--json", "--assume-yes"])
        .output()
        .unwrap();
    assert!(
        accepted.status.success(),
        "stderr:\n{}",
        String::from_utf8_lossy(&accepted.stderr)
    );
    let docs = parse_json_documents(&accepted.stdout);
    assert_eq!(docs.last().unwrap()["ok"], serde_json::Value::Bool(true));
    assert_eq!(docs.last().unwrap()["removed"], 1);
    assert!(!entry.exists());

    // Re-seed and verify `--json --unattended` also succeeds.
    let entry = seed(&store);
    let unattended = user
        .vibe()
        .args(["cache", "clean", "--all", "--json", "--unattended"])
        .output()
        .unwrap();
    assert!(
        unattended.status.success(),
        "stderr:\n{}",
        String::from_utf8_lossy(&unattended.stderr)
    );
    let docs = parse_json_documents(&unattended.stdout);
    assert_eq!(docs.last().unwrap()["ok"], serde_json::Value::Bool(true));
    assert!(!entry.exists());
}

#[test]
fn uninstall_refuses_bare_json_and_succeeds_with_explicit_consent() {
    let user = UserScratch::new();
    let project = project_with_fixture_registry(&user);
    install_alpha(&user, project.path());
    let slot = alpha_slot(project.path());
    let manifest_before = fs::read_to_string(project.path().join("vibe.toml")).unwrap();
    let lock_before = fs::read_to_string(project.path().join("vibe.lock")).unwrap();

    // Bare `--json` refuses and leaves slot, manifest, and lockfile untouched.
    let refused = user
        .vibe()
        .args([
            "uninstall",
            "org.vibevm/integration-alpha",
            "--json",
            "--path",
        ])
        .arg(project.path())
        .output()
        .unwrap();
    assert_refused_json_names_consent_flags(&refused);
    assert!(slot.is_dir(), "refused uninstall must preserve slot");
    assert_eq!(
        fs::read_to_string(project.path().join("vibe.toml")).unwrap(),
        manifest_before
    );
    assert_eq!(
        fs::read_to_string(project.path().join("vibe.lock")).unwrap(),
        lock_before
    );

    // `--json --assume-yes` succeeds and removes the package.
    let accepted = user
        .vibe()
        .args([
            "uninstall",
            "org.vibevm/integration-alpha",
            "--json",
            "--assume-yes",
            "--path",
        ])
        .arg(project.path())
        .output()
        .unwrap();
    assert!(
        accepted.status.success(),
        "stderr:\n{}",
        String::from_utf8_lossy(&accepted.stderr)
    );
    let docs = parse_json_documents(&accepted.stdout);
    assert_eq!(docs.last().unwrap()["ok"], serde_json::Value::Bool(true));
    assert!(!slot.exists());
}

#[test]
fn lifecycle_clean_chain_refuses_bare_json_and_succeeds_with_explicit_consent() {
    let user = UserScratch::new();
    let project = project_with_fixture_registry(&user);
    install_alpha(&user, project.path());
    let slot = alpha_slot(project.path());
    assert!(slot.is_dir());

    // Bare `vibe clean build --json` refuses before wiping derived state.
    let refused = user
        .vibe()
        .args(["clean", "build", "--json", "--path"])
        .arg(project.path())
        .output()
        .unwrap();
    assert_refused_json_names_consent_flags(&refused);
    assert!(
        slot.is_dir(),
        "refused lifecycle clean chain must preserve dependency slot"
    );

    // `vibe clean build --json --assume-yes` succeeds and emits valid JSON.
    let accepted = user
        .vibe()
        .args(["clean", "build", "--json", "--assume-yes", "--path"])
        .arg(project.path())
        .output()
        .unwrap();
    assert!(
        accepted.status.success(),
        "stderr:\n{}",
        String::from_utf8_lossy(&accepted.stderr)
    );
    let docs = parse_json_documents(&accepted.stdout);
    assert_eq!(docs.last().unwrap()["ok"], serde_json::Value::Bool(true));
}

#[test]
fn legacy_non_wipe_json_warns_only_on_stderr_and_keeps_stdout_valid_json() {
    let user = UserScratch::new();
    let project = project_with_fixture_registry(&user);

    // Bare `vibe install --json` succeeds, keeps stdout valid JSON, and warns on stderr.
    let legacy = user
        .vibe()
        .args([
            "install",
            "flow:org.vibevm/integration-alpha",
            "--json",
            "--path",
        ])
        .arg(project.path())
        .output()
        .unwrap();
    assert!(
        legacy.status.success(),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&legacy.stdout),
        String::from_utf8_lossy(&legacy.stderr)
    );
    let docs = parse_json_documents(&legacy.stdout);
    assert_eq!(docs.last().unwrap()["ok"], serde_json::Value::Bool(true));
    let stdout = String::from_utf8_lossy(&legacy.stdout);
    let stderr = String::from_utf8_lossy(&legacy.stderr);
    assert!(
        !stdout.contains("no longer implies consent"),
        "deprecation warning must NEVER appear on stdout:\n{stdout}"
    );
    assert!(
        stderr.contains("warning: `--json` no longer implies consent for `vibe install`"),
        "expected deprecation warning on stderr; got:\n{stderr}"
    );
    assert!(
        stderr.contains("--assume-yes") && stderr.contains("--unattended"),
        "deprecation warning must name explicit consent flags; got:\n{stderr}"
    );

    // Bare `vibe reinstall --json` also emits the stderr deprecation warning with valid JSON stdout.
    let legacy_reinstall = user
        .vibe()
        .args(["reinstall", "--json"])
        .arg(project.path())
        .output()
        .unwrap();
    assert!(
        legacy_reinstall.status.success(),
        "stderr:\n{}",
        String::from_utf8_lossy(&legacy_reinstall.stderr)
    );
    let docs = parse_json_documents(&legacy_reinstall.stdout);
    assert_eq!(docs.last().unwrap()["ok"], serde_json::Value::Bool(true));
    let stderr = String::from_utf8_lossy(&legacy_reinstall.stderr);
    assert!(
        stderr.contains("warning: `--json` no longer implies consent for `vibe reinstall`"),
        "expected reinstall deprecation warning on stderr; got:\n{stderr}"
    );

    // Explicit `--assume-yes` silences the deprecation warning completely.
    let explicit = user
        .vibe()
        .args(["reinstall", "--json", "--assume-yes"])
        .arg(project.path())
        .output()
        .unwrap();
    assert!(
        explicit.status.success(),
        "stderr:\n{}",
        String::from_utf8_lossy(&explicit.stderr)
    );
    let docs = parse_json_documents(&explicit.stdout);
    assert_eq!(docs.last().unwrap()["ok"], serde_json::Value::Bool(true));
    assert!(
        explicit.stderr.is_empty(),
        "explicit `--assume-yes` must not emit deprecation warnings; got:\n{}",
        String::from_utf8_lossy(&explicit.stderr)
    );
}
