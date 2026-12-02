//! `vibe change list|show|check` over the changes of dialect sources (PROP-081 ##HOST-QUERIES-READ-SOURCES).
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#HOST-QUERIES-READ-SOURCES");

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::Output;
use vibe_test_support::UserScratch;

fn snapshot(root: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                out.insert(
                    path.strip_prefix(root)
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/"),
                    fs::read(&path).unwrap(),
                );
            }
        }
    }
    out
}

const MANIFEST: &str = concat!(
    "[project]\n",
    "group = \"org.acme\"\n",
    "name = \"auth\"\n",
    "version = \"1.0.0\"\n",
    "\n",
    "[[project.sources]]\n",
    "directory = \"openspec\"\n",
    "media = \"text/markdown\"\n",
    "interpretation = \"dialect\"\n",
    "role = \"spec\"\n",
    "loading = \"scan\"\n",
    "dialect = \"openspec\"\n",
    "edition = \"2.2\"\n",
    "mount = \"openspec\"\n",
    "\n",
    "[[project.sources]]\n",
    "directory = \".\"\n",
    "media = \"text/markdown\"\n",
    "interpretation = \"dialect\"\n",
    "role = \"spec\"\n",
    "loading = \"scan\"\n",
    "dialect = \"speckit\"\n",
    "edition = \"1.4\"\n",
    "mount = \"speckit\"\n",
);
const SESSION: &str = concat!(
    "# Session\n",
    "\n",
    "## Purpose\n",
    "\n",
    "Sessions keep a user signed in between requests and end when the user is away.\n",
    "\n",
    "## Requirements\n",
    "\n",
    "### Requirement: Idle timeout\n",
    "\n",
    "The system SHALL end a session after 15 minutes without activity.\n",
    "\n",
    "#### Scenario: Active session is kept\n",
    "\n",
    "- **WHEN** a request arrives within 15 minutes\n",
    "- **THEN** the session stays open\n",
    "\n",
    "#### Scenario: Session ends when idle\n",
    "\n",
    "- **WHEN** no request arrives for 15 minutes\n",
    "- **THEN** the session is closed\n",
);
const REMEMBER: &str = concat!(
    "## ADDED Requirements\n",
    "\n",
    "### Requirement: Remember me\n",
    "\n",
    "The system SHALL remember a signed-in user for 30 days.\n",
    "\n",
    "#### Scenario: Returning user\n",
    "\n",
    "- **WHEN** the user returns within 30 days\n",
    "- **THEN** the user is still signed in\n",
);
const SHORTEN: &str = concat!(
    "## MODIFIED Requirements\n",
    "\n",
    "### Requirement: Idle timeout\n",
    "\n",
    "The system SHALL end a session after 10 minutes without activity.\n",
    "\n",
    "#### Scenario: Active session is kept\n",
    "\n",
    "- **WHEN** a request arrives within 10 minutes\n",
    "- **THEN** the session stays open\n",
    "\n",
    "#### Scenario: Session ends when idle\n",
    "\n",
    "- **WHEN** no request arrives for 10 minutes\n",
    "- **THEN** the session is closed\n",
);
const IDLE: &str = "spec://org.acme/auth/openspec/session#Idle_timeout";

fn write(root: &Path, path: &str, text: &str) {
    let file = root.join(path);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, text).unwrap();
}

fn project() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    write(root.path(), "vibe.toml", MANIFEST);
    write(root.path(), "openspec/specs/session/spec.md", SESSION);
    write(
        root.path(),
        "openspec/changes/remember-me/specs/session/spec.md",
        REMEMBER,
    );
    write(
        root.path(),
        "openspec/changes/shorten-idle-timeout/specs/session/spec.md",
        SHORTEN,
    );
    write(
        root.path(),
        "specs/007-remember-me/spec.md",
        "# Feature Specification: Remember me\n",
    );
    root
}

fn vibe(user: &UserScratch, root: &Path, args: &[&str]) -> Output {
    user.vibe()
        .args(args)
        .arg("--path")
        .arg(root)
        .output()
        .unwrap()
}

fn lines(output: &Output) -> Vec<String> {
    String::from_utf8(output.stdout.clone())
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect()
}

fn selected(root: &Path) -> vibe_workspace::SelectedWorkspace {
    vibe_workspace::Workspace::discover_selected(root).unwrap()
}

fn json(output: &Output) -> serde_json::Value {
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn list_and_show_name_dialect_changes() {
    let user = UserScratch::new();
    let root = project();
    let path = root.path();
    let before = snapshot(path);
    let list = vibe(&user, path, &["change", "list"]);
    assert_eq!(list.status.code(), Some(0));
    assert_eq!(
        lines(&list),
        [
            "openspec:remember-me",
            "openspec:shorten-idle-timeout",
            "speckit:007-remember-me"
        ]
    );
    let list = vibe(&user, path, &["--json", "change", "list"]);
    assert_eq!(list.status.code(), Some(0));
    assert_eq!(
        json(&list),
        serde_json::to_value(vibe_requirements::change::list_changes(&selected(path)).unwrap())
            .unwrap()
    );
    let show = vibe(&user, path, &["change", "show", "remember-me"]);
    assert_eq!(show.status.code(), Some(0));
    assert_eq!(
        lines(&show),
        [
            "change openspec:remember-me: openspec/2.2",
            "  directory: openspec/changes/remember-me",
            "  op op-add-a141df1ee0b8 add spec://org.acme/auth/openspec/session#Remember_me unpinned"
        ]
    );
    let feature = "speckit:007-remember-me";
    let show = vibe(&user, path, &["--json", "change", "show", feature]);
    assert_eq!(show.status.code(), Some(0));
    let report = json(&show);
    assert_eq!(
        report,
        serde_json::to_value(
            vibe_requirements::change::show_change(&selected(path), feature).unwrap()
        )
        .unwrap()
    );
    assert_eq!(report["protocol"], "vibe-dialect-change-report/1");
    let missing = vibe(&user, path, &["change", "show", "openspec:nope"]);
    assert_eq!(missing.status.code(), Some(1));
    assert!(missing.stdout.is_empty());
    assert!(
        String::from_utf8_lossy(&missing.stderr)
            .contains("no change `openspec:nope` in this project")
    );
    assert_eq!(snapshot(path), before);
}

#[test]
fn check_prints_freshness_and_diagnostics_of_dialect_changes() {
    let user = UserScratch::new();
    let root = project();
    let path = root.path();
    let digest = vibe_requirements::change::read_dialect_changes(&selected(path))
        .unwrap()
        .documents
        .live_unit(IDLE)
        .map(vibe_specdoc::unit_digest)
        .unwrap();
    let recipe = vibe_dialect::recipe("openspec", "2.2").unwrap().id();
    write(
        path,
        "openspec/changes/shorten-idle-timeout/vibe-change.toml",
        &format!(
            "schema = 1\nrecipe = \"{recipe}\"\n\n[[pin]]\ncapability = \"session\"\nclass = \"replace\"\nkey = \"Idle timeout\"\nbase = \"{digest}\"\n"
        ),
    );
    let before = snapshot(path);
    let out = vibe(&user, path, &["change", "check"]);
    assert_eq!(out.status.code(), Some(0));
    let found = lines(&out);
    for line in [
        "openspec:remember-me passed",
        "  op op-add-a141df1ee0b8 add spec://org.acme/auth/openspec/session#Remember_me unknown",
        "openspec:shorten-idle-timeout passed",
        &format!("  op op-replace-617b4267f15a replace {IDLE} fresh"),
        "speckit:007-remember-me passed",
    ] {
        assert!(found.iter().any(|s| s == line), "{found:?}");
    }
    assert_eq!(found.last().map(String::as_str), Some("3 passed, 0 failed"));
    assert_eq!(snapshot(path), before);
    write(
        path,
        "openspec/specs/session/spec.md",
        &SESSION.replace("after 15 minutes", "after 20 minutes"),
    );
    let before = snapshot(path);
    let out = vibe(&user, path, &["change", "check"]);
    assert_eq!(out.status.code(), Some(1));
    let found = lines(&out);
    for line in [
        "openspec:shorten-idle-timeout failed",
        "  freshness is stale",
        &format!("  op op-replace-617b4267f15a replace {IDLE} stale"),
    ] {
        assert!(found.iter().any(|s| s == line), "{found:?}");
    }
    assert_eq!(found.last().map(String::as_str), Some("2 passed, 1 failed"));
    assert_eq!(snapshot(path), before);
    write(
        path,
        "openspec/changes/broken/specs/spec.md",
        "## ADDED Requirements\n",
    );
    let before = snapshot(path);
    let broken = "openspec:broken";
    let out = vibe(&user, path, &["change", "check", broken]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        lines(&out),
        [
            "openspec:broken failed",
            "  error unsupported-construct openspec/changes/broken/specs/spec.md `changes/broken/specs/spec.md` is not read as a delta spec; move it to specs/<capability>/spec.md",
            "0 passed, 1 failed"
        ]
    );
    let out = vibe(&user, path, &["--json", "change", "check", broken]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        json(&out),
        serde_json::to_value(
            vibe_requirements::change::check_changes(&selected(path), &[broken.to_string()])
                .unwrap()
        )
        .unwrap()
    );
    assert_eq!(snapshot(path), before);
}
