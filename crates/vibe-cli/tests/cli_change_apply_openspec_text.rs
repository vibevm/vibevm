//! What `vibe change apply` writes and refuses for OpenSpec changes, end to end (PROP-082 sections 9 and 10).
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#PATCH-EDITS");

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;
use vibe_specdoc::doc::Section;
use vibe_test_support::UserScratch;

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

fn write(root: &Path, path: &str, text: &str) {
    let file = root.join(path);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, text).unwrap();
}

fn snapshot(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn walk(dir: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, out);
            } else {
                out.insert(path.clone(), fs::read(&path).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, &mut out);
    out
}

const SPEC: &str = "openspec/specs/session/spec.md";

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    write(root.path(), "vibe.toml", MANIFEST);
    write(root.path(), SPEC, SESSION);
    for (path, text) in files {
        write(root.path(), path, text);
    }
    root
}

fn vibe(root: &Path, args: &[&str]) -> Output {
    UserScratch::new()
        .vibe()
        .args(args)
        .arg("--path")
        .arg(root)
        .output()
        .unwrap()
}

fn json(output: &Output) -> serde_json::Value {
    serde_json::from_slice(&output.stdout).unwrap()
}

fn text(root: &Path, path: &str) -> String {
    fs::read_to_string(root.join(path)).unwrap()
}

/// The UTC date as an archive name writes it.
fn today() -> String {
    chrono::Utc::now().format("%Y-%m-%d").to_string()
}

fn apply(root: &Path, id: &str, flags: &[&str], code: i32) -> serde_json::Value {
    let mut args = vec!["--json", "change", "apply", id];
    args.extend_from_slice(flags);
    let out = vibe(root, &args);
    assert_eq!(
        out.status.code(),
        Some(code),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    json(&out)
}

/// A capability spec with layout to normalise (33 lines; line 6 ends in three spaces).
const AUTH: &str = concat!(
    "# Auth\n",
    "\n",
    "## Purpose\n",
    "\n",
    "\n",
    "Sign-in rules for the product.   \n",
    "\n",
    "## Requirements\n",
    "\n",
    "Shared preface.\n",
    "\n",
    "### Requirement: Login\n",
    "The system SHALL log a user in.\n",
    "#### Scenario: Works\n",
    "- ok\n",
    "\n",
    "\n",
    "### Requirement: Lockout\n",
    "The system SHALL lock an account after 5 failures.\n",
    "#### Scenario: Locked\n",
    "```text\n",
    "\n",
    "\n",
    "kept as is\n",
    "```\n",
    "\n",
    "### Requirement: Legacy grace\n",
    "The system SHALL keep a grace period of 5 minutes.\n",
    "#### Scenario: Grace\n",
    "- ok\n",
    "\n",
    "## Notes\n",
    "Free text.\n",
);

/// The delta spec of the change `rework-auth` (23 lines).
const REWORK: &str = concat!(
    "## ADDED Requirements\n",
    "\n",
    "### Requirement: Remember me\n",
    "The system SHALL remember a user for 30 days.\n",
    "#### Scenario: Returning user\n",
    "- remembered\n",
    "\n",
    "## MODIFIED Requirements\n",
    "\n",
    "### Requirement: Login\n",
    "The system SHALL log a user in with a password.\n",
    "#### Scenario: Works\n",
    "- ok\n",
    "\n",
    "## REMOVED Requirements\n",
    "\n",
    "### Requirement: Legacy grace\n",
    "**Reason**: Not needed.\n",
    "\n",
    "## RENAMED Requirements\n",
    "\n",
    "- FROM: `### Requirement: Lockout`\n",
    "- TO: `### Requirement: Account lockout`\n",
);

/// `AUTH` after the four operations of `rework-auth` (31 lines).
const EXPECTED: &str = concat!(
    "# Auth\n",
    "\n",
    "## Purpose\n",
    "\n",
    "Sign-in rules for the product.\n",
    "\n",
    "## Requirements\n",
    "\n",
    "Shared preface.\n",
    "\n",
    "### Requirement: Login\n",
    "The system SHALL log a user in with a password.\n",
    "#### Scenario: Works\n",
    "- ok\n",
    "\n",
    "### Requirement: Account lockout\n",
    "The system SHALL lock an account after 5 failures.\n",
    "#### Scenario: Locked\n",
    "```text\n",
    "\n",
    "\n",
    "kept as is\n",
    "```\n",
    "\n",
    "### Requirement: Remember me\n",
    "The system SHALL remember a user for 30 days.\n",
    "#### Scenario: Returning user\n",
    "- remembered\n",
    "\n",
    "## Notes\n",
    "Free text.\n",
);

const ALERTS: &str = concat!(
    "## Purpose\n",
    "\n",
    "Alerts tell an operator about failures of the platform as soon as they happen.\n",
    "\n",
    "## ADDED Requirements\n",
    "\n",
    "### Requirement: Failure alert\n",
    "\n",
    "The system SHALL alert the operator within one minute of a failure.\n",
    "\n",
    "#### Scenario: Failure happens\n",
    "\n",
    "- **WHEN** a service fails\n",
    "- **THEN** the operator receives an alert\n",
);
/// The capability spec that `ALERTS` creates (PATCH-NEW-CAPABILITY).
const ALERTS_SPEC: &str = concat!(
    "# platform/alerts Specification\n",
    "\n",
    "## Purpose\n",
    "\n",
    "Alerts tell an operator about failures of the platform as soon as they happen.\n",
    "\n",
    "## Requirements\n",
    "\n",
    "### Requirement: Failure alert\n",
    "\n",
    "The system SHALL alert the operator within one minute of a failure.\n",
    "\n",
    "#### Scenario: Failure happens\n",
    "\n",
    "- **WHEN** a service fails\n",
    "- **THEN** the operator receives an alert\n",
);
const RETIRE: &str =
    "## REMOVED Requirements\n\n### Requirement: Idle timeout\n**Reason**: No timeout any more.\n";
const DROP: &str = concat!(
    "## MODIFIED Requirements\n",
    "\n",
    "### Requirement: Idle timeout\n",
    "\n",
    "The system SHALL end a session after 15 minutes without activity.\n",
    "\n",
    "#### Scenario: Session ends when idle\n",
    "\n",
    "- **WHEN** no request arrives for 15 minutes\n",
    "- **THEN** the session is closed\n",
);
const LEGACY: &str = "## REMOVED Requirements\n\n### Requirement: Old grace\n**Reason**: Gone.\n";
const BRING_BACK: &str = "## ADDED Requirements\n\n### Requirement: Old grace\n\nThe system SHALL keep a grace period of 5 minutes.\n\n#### Scenario: Grace\n\n- a grace period applies\n";
const RENAME_TO_OLD: &str = "## RENAMED Requirements\n\n- FROM: `### Requirement: Idle timeout`\n- TO: `### Requirement: Old grace`\n";
const MISC: &str = "# Misc\n\n## Purpose\n\nMisc rules of the product that are kept without a requirements section.\n";
const ADD_MISC: &str = "## ADDED Requirements\n\n### Requirement: Misc rule\n\nThe system SHALL follow the misc rule.\n\n#### Scenario: Rule applies\n\n- the rule applies\n";

fn find<'a>(sections: &'a [Section], id: &str) -> Option<&'a Section> {
    sections.iter().find_map(|section| {
        if section.id.as_deref() == Some(id) {
            Some(section)
        } else {
            find(&section.sections, id)
        }
    })
}

/// The lowered capability spec `<mount>/<capability>` as the queries read it now.
fn lowered(root: &Path, key: &str) -> Option<vibe_specdoc::doc::SpecDoc> {
    let selected = vibe_workspace::Workspace::discover_selected(root).unwrap();
    let read = vibe_requirements::change::read_dialect_changes(&selected).unwrap();
    read.documents.get(key).map(|current| current.doc.clone())
}

fn closure_path(root: &Path, name: &str, first: String, last: String) -> String {
    let day = if root
        .join(format!("openspec/changes/archive/{first}-{name}"))
        .is_dir()
    {
        first
    } else {
        last
    };
    format!("openspec/changes/archive/{day}-{name}/closure.toml")
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#PATCH-EDITS")]
fn a_rework_is_written_and_lowered_as_the_edition_says() {
    let spec = "openspec/specs/auth/spec.md";
    for (auth, expected) in [
        (AUTH.to_string(), EXPECTED.to_string()),
        (AUTH.replace('\n', "\r\n"), EXPECTED.replace('\n', "\r\n")),
    ] {
        let root = project(&[
            (spec, &auth),
            ("openspec/changes/rework-auth/specs/auth/spec.md", REWORK),
        ]);
        let path = root.path();
        let id = "openspec:rework-auth";
        let plan = apply(path, id, &["--allow-unpinned", "--plan-only"], 0);
        let rows = plan["operations"].as_array().unwrap();
        assert_eq!(rows.len(), 4);
        assert!(rows.iter().all(|op| op["outcome"] == "apply"), "{plan}");
        let first = today();
        let result = apply(path, id, &["--allow-unpinned"], 0);
        let last = today();
        assert_eq!(result["outcome"], "applied");
        assert_eq!(
            result["files"],
            serde_json::json!([closure_path(path, "rework-auth", first, last), spec])
        );
        assert_eq!(
            fs::read(path.join(spec)).unwrap(),
            expected.as_bytes(),
            "{spec}"
        );
        let doc = lowered(path, "openspec/auth").unwrap();
        let reqs = find(&doc.sections, "Requirements").unwrap();
        assert_eq!(
            reqs.sections
                .iter()
                .map(|s| s.id.as_deref().unwrap())
                .collect::<Vec<_>>(),
            [
                "Login",
                "Account_lockout",
                "Remember_me",
                "Legacy_grace",
                "Lockout"
            ]
        );
        let renamed = find(&doc.sections, "Lockout")
            .unwrap()
            .status
            .as_ref()
            .unwrap();
        assert_eq!(renamed.r#ref.as_deref(), Some("#Account_lockout"));
        let removed = find(&doc.sections, "Legacy_grace")
            .unwrap()
            .status
            .as_ref()
            .unwrap();
        assert_eq!(removed.r#ref, None);
        assert_eq!(removed.comment.as_deref(), Some("Not needed."));
        let applied = result["operations"].as_array().unwrap();
        assert_eq!(applied.len(), rows.len());
        for (row, done) in rows.iter().zip(applied) {
            let (_, target) = row["target"].as_str().unwrap().split_once('#').unwrap();
            let digest = vibe_specdoc::unit_digest(find(&doc.sections, target).unwrap());
            assert_eq!(
                row["planned"].as_str(),
                Some(digest.as_str()),
                "{target}: plan"
            );
            assert_eq!(
                done["result"].as_str(),
                Some(digest.as_str()),
                "{target}: result"
            );
            assert_eq!(done["outcome"], "applied");
        }
    }
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#PATCH-NEW-CAPABILITY")]
fn a_new_nested_capability_is_created_from_its_skeleton() {
    let root = project(&[(
        "openspec/changes/add-alerts/specs/platform/alerts/spec.md",
        ALERTS,
    )]);
    let path = root.path();
    let key = "openspec/platform/alerts";
    let id = "openspec:add-alerts";
    assert!(lowered(path, key).is_none());
    let pin = vibe(path, &["--json", "change", "pin", id]);
    assert!(pin.status.success(), "{pin:?}");
    assert_eq!(json(&pin)["operations"][0]["after"], "absent");
    let result = apply(path, id, &[], 0);
    assert_eq!(result["outcome"], "applied");
    let out = "openspec/specs/platform/alerts/spec.md";
    assert_eq!(result["files"][1], out);
    assert_eq!(text(path, out), ALERTS_SPEC);
    assert!(find(&lowered(path, key).unwrap().sections, "Failure_alert").is_some());
    assert_eq!(text(path, SPEC), SESSION);
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#FOLD-PLANNED-RULES")]
fn the_edition_refuses_what_it_cannot_write() {
    let root = project(&[
        ("openspec/changes/retire/specs/session/spec.md", RETIRE),
        ("openspec/changes/drop-scenario/specs/session/spec.md", DROP),
        (
            "openspec/changes/archive/2026-01-01-legacy/specs/session/spec.md",
            LEGACY,
        ),
        (
            "openspec/changes/bring-back/specs/session/spec.md",
            BRING_BACK,
        ),
        (
            "openspec/changes/rename-to-old/specs/session/spec.md",
            RENAME_TO_OLD,
        ),
        ("openspec/specs/misc/spec.md", MISC),
        ("openspec/changes/add-misc/specs/misc/spec.md", ADD_MISC),
    ]);
    let path = root.path();
    let before = snapshot(path);
    for (id, code) in [
        ("openspec:retire", "unit-rule-violated"),
        ("openspec:drop-scenario", "child-unaccounted"),
        ("openspec:bring-back", "target-exists"),
        ("openspec:rename-to-old", "target-exists"),
        ("openspec:add-misc", "target-missing"),
    ] {
        let plan = apply(path, id, &["--allow-unpinned", "--plan-only"], 1);
        let op = &plan["operations"][0];
        assert_eq!(op["outcome"], "refused", "{id}: {plan}");
        assert_eq!(op["code"], code, "{id}: {plan}");
        if id == "openspec:retire" {
            assert!(
                plan["diagnostics"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|d| d["message"]
                        == "the Requirements section of this capability spec holds no requirement"
                        && d["file"] == SPEC),
                "{plan}"
            );
        }
        if id == "openspec:drop-scenario" {
            assert_eq!(
                plan["would_drop"][0]["missing"],
                serde_json::json!(["Active session is kept"])
            );
        }
    }
    let result = apply(path, "openspec:retire", &["--allow-unpinned"], 1);
    assert_eq!(result["outcome"], "refused");
    assert_eq!(result["files"], serde_json::json!([]));
    assert_eq!(snapshot(path), before);
    let pin = vibe(path, &["--json", "change", "pin", "openspec:bring-back"]);
    assert!(pin.status.success(), "{pin:?}");
    assert_eq!(
        json(&pin)["operations"][0].get("after"),
        Some(&serde_json::Value::Null)
    );
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#FOLD-ALREADY-APPLIED")]
fn a_change_already_in_the_files_is_already_applied() {
    let root = project(&[
        ("openspec/changes/shorten/specs/session/spec.md", SHORTEN),
        ("openspec/changes/again/specs/session/spec.md", SHORTEN),
    ]);
    let path = root.path();
    let first_apply = vibe(
        path,
        &["change", "apply", "openspec:shorten", "--allow-unpinned"],
    );
    assert!(first_apply.status.success(), "{first_apply:?}");
    let bytes = fs::read(path.join(SPEC)).unwrap();
    let id = "openspec:again";
    let plan = apply(path, id, &["--allow-unpinned", "--plan-only"], 0);
    assert_eq!(plan["operations"][0]["outcome"], "already-applied");
    assert!(
        plan["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["severity"] == "info" && d["code"] == "already-applied")
    );
    let first = today();
    let result = apply(path, id, &["--allow-unpinned"], 0);
    let last = today();
    assert_eq!(result["outcome"], "applied");
    assert_eq!(result["operations"][0]["outcome"], "already-applied");
    assert_eq!(
        result["files"],
        serde_json::json!([closure_path(path, "again", first, last)])
    );
    assert_eq!(fs::read(path.join(SPEC)).unwrap(), bytes);
}
