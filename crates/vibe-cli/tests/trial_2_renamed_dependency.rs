//! Acceptance trial 2 (DESIGN section 16): a Spec Kit requirement refines an
//! OpenSpec requirement of a dependency; the dependency then renames it in
//! an archived change, and the relation turns from `resolved` to `void` with the heir.

mod polyglot_support;

use polyglot_support::*;
use serde_json::json;

const REMEMBER: &str = concat!(
    "# Feature Specification: Remember me\n",
    "\n",
    "## Requirements\n",
    "\n",
    "### Functional Requirements\n",
    "\n",
    "- **FR-001**: System MUST keep a remembered session for at most 30 days. [refines spec://org.acme/auth/openspec/session#Idle_timeout]\n",
);

/// The requirement block that the archived change added (8 lines).
const REMEMBER_ME: &str = concat!(
    "### Requirement: Remember me\n",
    "\n",
    "The system SHALL remember a signed-in user for 30 days.\n",
    "\n",
    "#### Scenario: Returning user\n",
    "\n",
    "- **WHEN** the user returns within 30 days\n",
    "- **THEN** the user is still signed in\n",
);

const AUTH: &str = "spec://org.acme/auth/openspec/session#";
const CLOSED: &str =
    "spec://org.acme/auth/openspec/changes/archive/2026-11-30-rename-idle-timeout/session#";
const FR: &str = "spec://org.acme/shop/speckit/007-remember-me/spec#FR-001";
const ARCHIVE: &str =
    "openspec/changes/archive/2026-11-30-rename-idle-timeout/specs/session/spec.md";

fn trial() -> Trial {
    let trial = Trial::start();
    let row = dialect_row("package", "openspec", "openspec", "2.2", "openspec");
    trial.publish(
        "auth",
        "1.0.0",
        &[
            (
                "vibe.toml",
                package_manifest("auth", "1.0.0", &row).as_str(),
            ),
            ("openspec/specs/session/spec.md", SESSION),
        ],
    );
    let renamed = SESSION.replace(
        "### Requirement: Idle timeout",
        "### Requirement: Session timeout",
    );
    trial.publish("auth", "1.1.0", &[
        ("vibe.toml", package_manifest("auth", "1.1.0", &row).as_str()),
        ("openspec/specs/session/spec.md", format!("{renamed}\n{REMEMBER_ME}").as_str()),
        (ARCHIVE, format!("## ADDED Requirements\n\n{REMEMBER_ME}\n## RENAMED Requirements\n\n- FROM: `### Requirement: Idle timeout`\n- TO: `### Requirement: Session timeout`\n").as_str()),
    ]);
    trial.project(
        "shop",
        &dialect_row("project", ".", "speckit", "1.4", "speckit"),
        &[("org.acme/auth", "=1.0.0")],
        &[("specs/007-remember-me/spec.md", REMEMBER)],
    );
    trial.install(&[]);
    trial
}

fn addresses(units: &[serde_json::Value]) -> Vec<String> {
    units
        .iter()
        .map(|unit| unit["address"].as_str().unwrap().to_string())
        .collect()
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-REPORT-RELATION-STATE"
)]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-079#TOMBSTONE-IS-REPORTED-NOT-FOLLOWED"
)]
fn the_relation_turns_void_with_the_heir_after_the_rename() {
    let trial = trial();
    let target = format!("{AUTH}Idle_timeout");
    assert_eq!(
        trial.unit(FR)["relations"],
        json!([{"verb":"refines", "target":target, "state":"resolved"}])
    );
    trial.install(&["org.acme/auth@=1.1.0"]);
    assert_eq!(
        trial.unit(FR)["relations"],
        json!([{"verb":"refines", "target":target, "state":"void", "heir":format!("{AUTH}Session_timeout")}])
    );
    assert!(!addresses(&trial.units(&[])).contains(&target));
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-078#UNIT-SPACES")]
fn the_units_keep_the_spaces_of_their_edition() {
    let trial = trial();
    trial.install(&["org.acme/auth@=1.1.0"]);
    assert_eq!(
        trial.units(&["--space", "closed"]),
        vec![
            json!({"address": format!("{CLOSED}Remember_me"), "kind": "req", "key": "Remember me", "label": null, "parent": null, "space": "closed", "source": {"kind": "package", "package": "org.acme/auth"}, "origin": {"dialect": "openspec", "edition": "2.2", "file": ARCHIVE, "start_line": 3, "end_line": 10}}),
            json!({"address": format!("{CLOSED}Remember_me-s-Returning_user"), "kind": "scenario", "key": "Returning user", "label": null, "parent": format!("{CLOSED}Remember_me"), "space": "closed", "source": {"kind": "package", "package": "org.acme/auth"}, "origin": {"dialect": "openspec", "edition": "2.2", "file": ARCHIVE, "start_line": 7, "end_line": 10}}),
        ]
    );
    assert_eq!(
        addresses(&trial.units(&["--space", "baseline"])),
        [
            format!("{AUTH}Remember_me"),
            format!("{AUTH}Remember_me-s-Returning_user"),
            format!("{AUTH}Session_timeout"),
            format!("{AUTH}Session_timeout-s-Active_session_is_kept"),
            format!("{AUTH}Session_timeout-s-Session_ends_when_idle")
        ]
    );
    assert_eq!(
        addresses(&trial.units(&["--space", "change"])),
        [FR.to_string()]
    );
}
