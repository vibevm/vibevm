# POLY-LINK-TRIALS-3

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** Acceptance trial 7 passes: in an OpenSpec project whose capability spec holds the heading `### Notes` after its requirement, `vibe units --json` lists one `req` unit and its two scenarios, no unit for the heading, and the Warning `unsupported-construct` on lines 23 to 25 of `openspec/specs/session/spec.md`; `vibe requirements --json` lists exactly one row, the requirement; and `vibe dialect check --json` reports the same Warning and exits 0.

**Write.** `crates/vibe-cli/tests/trial_7_stray_heading.rs` (new)

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test trial_7_stray_heading`

**Depends on.** POLY-LINK-TRIALS-1, POLY-DIALECT-CLI

**Read first.**
- `crates/vibe-cli/tests/polyglot_support/mod.rs` (POLY-LINK-TRIALS-1): `Trial::{start, project, run, json, units}`, `SESSION`, `dialect_row`
- `crates/vibe-cli/tests/cli_dialect.rs` (POLY-DIALECT-CLI-2): the `vibe-dialect-check/1` document (`protocol`, `sources`, `diagnostics`) and its exit codes
- `crates/vibe-dialect/tests/corpus/openspec/2.2/non-requirement-heading/` (POLY-OPENSPEC-CORPUS-2): the 25-line input and its expected diagnostic, which this trial reproduces through the commands
- `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml`: NON-REQUIREMENT-HEADING, REQUIREMENT-EXTRA-TEXT, CASE-NON-REQUIREMENT-HEADING
- `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml`: UNITS-REPORT-ROOT-MEMBERS (`diagnostics` holds what lowering reported for the observed dialect sources)
- `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml`: DIAGNOSTIC-FIELDS (a shown `file` is a node path), HOST-QUERIES-READ-SOURCES

**Spec.** As acceptance of spec://org.vibevm.core/vibevm/common/PROP-082#NON-REQUIREMENT-HEADING and spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-REPORT-ROOT-MEMBERS through the commands. No status changes: NON-REQUIREMENT-HEADING became impl/done with POLY-OPENSPEC-BASELINE-2, CASE-NON-REQUIREMENT-HEADING with POLY-OPENSPEC-CORPUS-2 and UNITS-REPORT-ROOT-MEMBERS with POLY-DIALECT-SCAN-7.

**Decisions already made.**
- The trial needs no package: the project itself is the OpenSpec project `org.acme/auth` (row `directory = "openspec"`, mount `openspec`), whose capability spec is the 25-line input of the conformance case `non-requirement-heading`: `SESSION`, an empty line 22, `### Notes` on line 23, an empty line 24 and `Sessions are stored in memory only.` on line 25. The queries lower it in memory (PROP-081 HOST-QUERIES-READ-SOURCES); nothing is installed.
- The diagnostic is the one of the case's `expected/diagnostics.json` with `file` made a node path (`openspec/` before `specs/session/spec.md`, PROP-081 DIAGNOSTIC-FIELDS).
- The heading becomes extra text of `Idle timeout`, so the requirement ends on line 25 (the case's `LOWERED.toml` gives `Idle_timeout` lines 9 to 25).
- Gates: test code only; the new file is below 600 lines. `cargo clippy -p vibe-cli --all-targets -- -D warnings`, `cargo fmt -p vibe-cli`.

**Tests and steps.**
1. Create `crates/vibe-cli/tests/trial_7_stray_heading.rs`:
   ```rust
   //! Acceptance trial 7 (DESIGN section 16): an OpenSpec capability spec with a
   //! `###` heading that is not a requirement gives the diagnostic
   //! `unsupported-construct` and adds no unit.

   mod polyglot_support;

   use polyglot_support::*;
   use serde_json::json;

   const AUTH: &str = "spec://org.acme/auth/openspec/session#";

   fn trial() -> Trial {
       let trial = Trial::start();
       let spec = format!("{SESSION}\n### Notes\n\nSessions are stored in memory only.\n");
       trial.project(
           "auth",
           &dialect_row("project", "openspec", "openspec", "2.2", "openspec"),
           &[],
           &[("openspec/specs/session/spec.md", spec.as_str())],
       );
       trial
   }

   fn stray_heading() -> serde_json::Value {
       json!({
           "severity": "warning",
           "code": "unsupported-construct",
           "message": "`### Notes` is not a requirement header, so it adds no requirement; it and the lines after it are kept as text",
           "file": "openspec/specs/session/spec.md",
           "start_line": 23,
           "end_line": 25,
           "address": null,
           "fix": null
       })
   }

   fn origin(start: u32, end: u32) -> serde_json::Value {
       json!({"dialect": "openspec", "edition": "2.2", "file": "openspec/specs/session/spec.md", "start_line": start, "end_line": end})
   }
   ```
2. Test `a_stray_heading_is_reported_and_adds_no_unit` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#NON-REQUIREMENT-HEADING")]`: on `trial()`, `trial.units(&[])` equals exactly `vec![json!({"address": format!("{AUTH}Idle_timeout"), "kind": "req", "key": "Idle timeout", "label": null, "parent": null, "space": "baseline", "source": {"kind": "host", "package": "org.acme/auth"}, "origin": origin(9, 25)}), json!({"address": format!("{AUTH}Idle_timeout-s-Active_session_is_kept"), "kind": "scenario", "key": "Active session is kept", "label": null, "parent": format!("{AUTH}Idle_timeout"), "space": "baseline", "source": {"kind": "host", "package": "org.acme/auth"}, "origin": origin(13, 16)}), json!({"address": format!("{AUTH}Idle_timeout-s-Session_ends_when_idle"), "kind": "scenario", "key": "Session ends when idle", "label": null, "parent": format!("{AUTH}Idle_timeout"), "space": "baseline", "source": {"kind": "host", "package": "org.acme/auth"}, "origin": origin(18, 21)})]`; `trial.units(&["--kind", "req"]).len() == 1`; `trial.json(&["units"])["diagnostics"] == json!([stray_heading()])`.
3. Test `requirements_and_dialect_check_agree` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-REPORT-ROOT-MEMBERS")]`: on `trial()`, `let requirements = trial.json(&["requirements"]);` has a `rows` array of exactly one element, whose `["address"]` is `format!("{AUTH}Idle_timeout")` (the project has no native spec and nothing is installed, so the requirement is the only row; the root member `requirements` of that document is its format epoch, `REQUIREMENTS_EPOCH` = 2, not a count, and is not asserted); `trial.run(&["--json", "dialect", "check"])` exits 0 and its standard output parses as one JSON value whose `["diagnostics"] == json!([stray_heading()])`.
4. Run the check (2 passed), `cargo fmt -p vibe-cli` and `cargo clippy -p vibe-cli --all-targets -- -D warnings`.

**Not in this entry.** Trials 1 and 2, the same file in a package (its slot keeps no diagnostic, PROP-081 SLOT-LOWERING), the text forms, any production code (a failing assertion is reported to the lead with the capability it points at), and status edits.
