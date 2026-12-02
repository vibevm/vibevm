//! Acceptance trial 1 (DESIGN section 16): a Spec Kit project installs one
//! native package, one OpenSpec package and one Spec Kit package; `vibe units`
//! lists their units with their dialects and `vibe requirements` their
//! `req` and `principle` units.

mod polyglot_support;

use polyglot_support::*;
use serde_json::json;

const POLICY: &str = concat!(
    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
    "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
    "  <title>Policy</title>\n",
    "  <PASSWORD-LENGTH title=\"Password length\" kind=\"req\" key=\"Password length\">\n",
    "    <p>The system SHALL refuse a password shorter than 12 characters.</p>\n",
    "  </PASSWORD-LENGTH>\n",
    "</spec>\n",
);

const INVOICES: &str = concat!(
    "# Feature Specification: Invoices\n",
    "\n",
    "## User Scenarios & Testing\n",
    "\n",
    "### User Story 1 - Send an invoice (Priority: P1)\n",
    "\n",
    "A customer receives an invoice by email.\n",
    "\n",
    "**Acceptance Scenarios**:\n",
    "\n",
    "1. **Given** an order, **When** it ships, **Then** the customer receives an invoice.\n",
    "\n",
    "## Requirements\n",
    "\n",
    "### Functional Requirements\n",
    "\n",
    "- **FR-001**: System MUST send an invoice for every shipped order.\n",
);

const REMEMBER: &str = concat!(
    "# Feature Specification: Remember me\n",
    "\n",
    "## Requirements\n",
    "\n",
    "### Functional Requirements\n",
    "\n",
    "- **FR-001**: System MUST keep a remembered session for at most 30 days. [refines spec://org.acme/auth/openspec/session#Idle_timeout]\n",
);

const CONSTITUTION: &str = concat!(
    "# Shop Constitution\n",
    "\n",
    "## Core Principles\n",
    "\n",
    "### I. Invoices Are Immutable\n",
    "\n",
    "An issued invoice is never edited; a correction is a new invoice.\n",
);

const AUTH: &str = "spec://org.acme/auth/openspec/session#";
const BILLING: &str = "spec://org.acme/billing/speckit/001-invoices/spec#";
const SHOP: &str = "spec://org.acme/shop/speckit/";

fn trial() -> Trial {
    let trial = Trial::start();
    trial.publish(
        "policy",
        "1.0.0",
        &[
            (
                "vibe.toml",
                package_manifest("policy", "1.0.0", "").as_str(),
            ),
            ("vibevm/vibespecs/common/POLICY.xml", POLICY),
        ],
    );
    trial.publish(
        "auth",
        "1.0.0",
        &[
            (
                "vibe.toml",
                package_manifest(
                    "auth",
                    "1.0.0",
                    &dialect_row("package", "openspec", "openspec", "2.2", "openspec"),
                )
                .as_str(),
            ),
            ("openspec/specs/session/spec.md", SESSION),
        ],
    );
    trial.publish(
        "billing",
        "1.0.0",
        &[
            (
                "vibe.toml",
                package_manifest(
                    "billing",
                    "1.0.0",
                    &dialect_row("package", ".", "speckit", "1.4", "speckit"),
                )
                .as_str(),
            ),
            ("specs/001-invoices/spec.md", INVOICES),
        ],
    );
    trial.project(
        "shop",
        &dialect_row("project", ".", "speckit", "1.4", "speckit"),
        &[
            ("org.acme/auth", "=1.0.0"),
            ("org.acme/billing", "=1.0.0"),
            ("org.acme/policy", "=1.0.0"),
        ],
        &[
            ("specs/007-remember-me/spec.md", REMEMBER),
            (".specify/memory/constitution.md", CONSTITUTION),
        ],
    );
    trial.install(&[]);
    trial
}

fn origin(dialect: &str, edition: &str, file: &str, start: u32, end: u32) -> serde_json::Value {
    json!({"dialect": dialect, "edition": edition, "file": file, "start_line": start, "end_line": end})
}

fn source(kind: &str, package: &str) -> serde_json::Value {
    json!({"kind": kind, "package": package})
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-REPORT-ORIGIN")]
fn units_of_three_dialects_and_a_native_package() {
    let trial = trial();
    assert_eq!(
        trial.units(&[]),
        vec![
            json!({"address": format!("{AUTH}Idle_timeout"), "kind": "req", "key": "Idle timeout", "label": null, "parent": null, "space": "baseline", "source": source("package", "org.acme/auth"), "origin": origin("openspec", "2.2", "openspec/specs/session/spec.md", 9, 21)}),
            json!({"address": format!("{AUTH}Idle_timeout-s-Active_session_is_kept"), "kind": "scenario", "key": "Active session is kept", "label": null, "parent": format!("{AUTH}Idle_timeout"), "space": "baseline", "source": source("package", "org.acme/auth"), "origin": origin("openspec", "2.2", "openspec/specs/session/spec.md", 13, 16)}),
            json!({"address": format!("{AUTH}Idle_timeout-s-Session_ends_when_idle"), "kind": "scenario", "key": "Session ends when idle", "label": null, "parent": format!("{AUTH}Idle_timeout"), "space": "baseline", "source": source("package", "org.acme/auth"), "origin": origin("openspec", "2.2", "openspec/specs/session/spec.md", 18, 21)}),
            json!({"address": format!("{BILLING}FR-001"), "kind": "req", "key": "FR-001", "label": "speckit:functional-requirement", "parent": null, "space": "change", "source": source("package", "org.acme/billing"), "origin": origin("speckit", "1.4", "specs/001-invoices/spec.md", 17, 17)}),
            json!({"address": format!("{BILLING}US1"), "kind": "req", "key": "US1", "label": "speckit:user-story", "parent": null, "space": "change", "source": source("package", "org.acme/billing"), "origin": origin("speckit", "1.4", "specs/001-invoices/spec.md", 5, 11)}),
            json!({"address": format!("{BILLING}US1-AC1"), "kind": "scenario", "key": "US1-AC1", "label": null, "parent": format!("{BILLING}US1"), "space": "change", "source": source("package", "org.acme/billing"), "origin": origin("speckit", "1.4", "specs/001-invoices/spec.md", 11, 11)}),
            json!({"address": "spec://org.acme/policy/common/POLICY#PASSWORD-LENGTH", "kind": "req", "key": "Password length", "label": null, "parent": null, "space": "baseline", "source": source("package", "org.acme/policy"), "origin": null}),
            json!({"address": format!("{SHOP}007-remember-me/spec#FR-001"), "kind": "req", "key": "FR-001", "label": "speckit:functional-requirement", "parent": null, "space": "change", "source": source("host", "org.acme/shop"), "origin": origin("speckit", "1.4", "specs/007-remember-me/spec.md", 7, 7)}),
            json!({"address": format!("{SHOP}constitution#Invoices_Are_Immutable"), "kind": "principle", "key": "Invoices Are Immutable", "label": null, "parent": null, "space": "baseline", "source": source("host", "org.acme/shop"), "origin": origin("speckit", "1.4", ".specify/memory/constitution.md", 5, 7)}),
        ]
    );
    assert_eq!(
        trial.unit(&format!("{SHOP}007-remember-me/spec#FR-001"))["relations"],
        json!([{"verb":"refines", "target":format!("{AUTH}Idle_timeout"), "state":"resolved"}])
    );
    assert_eq!(
        trial.unit(&format!("{AUTH}Idle_timeout"))["relations"],
        json!([])
    );
    assert_eq!(trial.json(&["units"])["diagnostics"], json!([]));
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-078#KIND-REQ")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-078#KIND-SCENARIO")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-078#KIND-PRINCIPLE")]
fn requirements_list_req_and_principle_units_and_no_scenario() {
    let trial = trial();
    let report = trial.json(&["requirements"]);
    let mut addresses: Vec<_> = report["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["address"].as_str().unwrap())
        .filter(|address| {
            [
                "spec://org.acme/auth/",
                "spec://org.acme/billing/",
                "spec://org.acme/policy/",
                SHOP,
            ]
            .iter()
            .any(|prefix| address.starts_with(prefix))
        })
        .collect();
    addresses.sort();
    assert_eq!(
        addresses,
        [
            format!("{AUTH}Idle_timeout"),
            format!("{BILLING}FR-001"),
            format!("{BILLING}US1"),
            "spec://org.acme/policy/common/POLICY#PASSWORD-LENGTH".to_owned(),
            format!("{SHOP}007-remember-me/spec#FR-001"),
            format!("{SHOP}constitution#Invoices_Are_Immutable")
        ]
    );
    let by_kind = |kind| {
        trial
            .units(&["--kind", kind])
            .iter()
            .map(|u| u["address"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        by_kind("scenario"),
        [
            format!("{AUTH}Idle_timeout-s-Active_session_is_kept"),
            format!("{AUTH}Idle_timeout-s-Session_ends_when_idle"),
            format!("{BILLING}US1-AC1")
        ]
    );
    assert_eq!(
        by_kind("principle"),
        [format!("{SHOP}constitution#Invoices_Are_Immutable")]
    );
}
