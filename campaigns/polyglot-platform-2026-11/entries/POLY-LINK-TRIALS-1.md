# POLY-LINK-TRIALS-1

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** Acceptance trial 1 passes: a Spec Kit project installs offline, from a local registry directory, one native package, one OpenSpec package and one Spec Kit package, and `vibe units --json` lists the units of the three packages and of the project with their kind, key, label, parent, space, source and `origin` (dialect, edition, file and lines), while `vibe requirements --json` lists their `req` and `principle` units and no `scenario`.

**Write.** `crates/vibe-cli/tests/polyglot_support/mod.rs` (new), `crates/vibe-cli/tests/trial_1_three_dialects.rs` (new), `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test trial_1_three_dialects`

**Depends on.** POLY-LINK-STATE, POLY-DIALECT-SCAN, POLY-DIALECT-SLOT, POLY-OPENSPEC-BASELINE, POLY-SPECKIT-SPEC, POLY-SPECKIT-CONSTITUTION, POLY-SPECKIT-RULES, POLY-MODEL-CHECK

**Read first.**
- `crates/vibe-cli/tests/cli_install_source_evidence.rs`: `vibe install --json --offline --assume-yes --path <project>` against `[[registry]] url = 'file://<dir>'`, packages laid out as `<registry>/<group>/<name>/v<version>/vibe.toml`; `crates/vibe-cli/tests/cli_generated_slot_lanes.rs`: `spec_format` under `[project]` (its registry packages are also workspace members, which this trial does not copy)
- `crates/vibe-cli/tests/cli_install_locked_version_move.rs`: the empty `registry.toml` written into `user.settings`, `--no-default-registry`, and `vibe install <group>/<name>@=<version>`
- `crates/vibe-test-support/src/lib.rs`: `UserScratch { settings, .. }`, `UserScratch::vibe()`
- `crates/vibe-requirements/src/units/report.rs` (POLY-MODEL-UNITS-3): the members of a unit object in order (`address`, `kind`, `key`, `label`, `parent`, `space`, `digest`, `source { kind, package }`, `origin { dialect, edition, file, start_line, end_line }` or null, `relations`)
- `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml`: KIND-REQ, KIND-SCENARIO, KIND-PRINCIPLE, UNITS-REPORT-UNIT-MEMBERS, UNITS-REPORT-ORIGIN, REQUIREMENT-ROWS-FOR-KINDED-SECTIONS
- `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml`: BASELINE-DOCUMENT-PATH, REQUIREMENT-KEY (a requirement has no label), SCENARIO-HEADER; PROP-083: USER-STORY-HEADER, ACCEPTANCE-SCENARIOS-BLOCK, ACCEPTANCE-SCENARIO-ITEM, FUNCTIONAL-REQUIREMENT-ITEM, RELATION-TRAILERS, UNIT-LINE-RANGES, CONSTITUTION-DOCUMENT, PRINCIPLE-HEADER, PRINCIPLE-KEY

**Spec.** spec://org.vibevm.core/vibevm/common/PROP-078#KIND-REQ, spec://org.vibevm.core/vibevm/common/PROP-078#KIND-SCENARIO, spec://org.vibevm.core/vibevm/common/PROP-078#KIND-PRINCIPLE, and as acceptance of spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-REPORT-ORIGIN (status set by POLY-DIALECT-SCAN-7). Status: KIND-REQ, KIND-SCENARIO and KIND-PRINCIPLE become impl/done in this entry (step 5): with this trial every sentence of the three facts is shown end to end (an OpenSpec requirement, a Spec Kit story and a Spec Kit functional requirement are `req` told apart by their labels; scenarios are children of a `req` unit, listed by `vibe units` and not by `vibe requirements`; a constitution principle is a `principle` listed by `vibe requirements`), the structural rules being the `unit_model` cell of POLY-MODEL-CHECK.

**Decisions already made.**
- The trial is a CLI test with fixed fixtures (DESIGN section 16). Its packages are published into a local registry directory and installed with `vibe install --offline`; no network, no git. The project materialises XML (`spec_format = "xml"`), because the Markdown target refuses a lowered tree and a section with `kind` (PROP-081 MARKDOWN-TARGET-REFUSES, PROP-078 MARKDOWN-FORM-UNSUPPORTED).
- The constitution lies in the project, not in the Spec Kit package: the host walk reads `.specify/memory/constitution.md` through the area of the edition (POLY-DIALECT-SCAN-1), and the trial needs no dot directory to survive publishing.
- Units are compared without `digest` (checked to be `sha256:` and 64 more characters) and without `relations` (checked where they matter). The requirement rows are compared after keeping the addresses below the three packages and below `spec://org.acme/shop/speckit/`, so that rows of generated boot files can never enter the comparison.
- `crates/vibe-cli/tests/polyglot_support/mod.rs` is shared by the trials of POLY-LINK-TRIALS (each test file declares `mod polyglot_support;`), exactly:
  ```rust
  //! The shared fixture of the polyglot acceptance trials (DESIGN section 16):
  //! a local registry directory, packages published into it file by file, a
  //! project that installs them offline, and the `vibe` runs a trial reads.

  #![allow(dead_code)]

  use std::fs;
  use std::path::Path;
  use std::process::Output;

  use vibe_test_support::UserScratch;

  /// The capability spec `session` of the opening example of PROP-082 (21 lines).
  pub const SESSION: &str = concat!(
      "# Session\n", "\n", "## Purpose\n", "\n",
      "Sessions keep a user signed in between requests and end when the user is away.\n", "\n",
      "## Requirements\n", "\n", "### Requirement: Idle timeout\n", "\n",
      "The system SHALL end a session after 15 minutes without activity.\n", "\n",
      "#### Scenario: Active session is kept\n", "\n",
      "- **WHEN** a request arrives within 15 minutes\n", "- **THEN** the session stays open\n", "\n",
      "#### Scenario: Session ends when idle\n", "\n",
      "- **WHEN** no request arrives for 15 minutes\n", "- **THEN** the session is closed\n",
  );

  /// Writes `path` below `root` with its parent directories.
  pub fn write(root: &Path, path: &str, text: &str) {
      let file = root.join(path);
      fs::create_dir_all(file.parent().unwrap()).unwrap();
      fs::write(file, text).unwrap();
  }

  /// One dialect source row of the table `project` or `package`.
  pub fn dialect_row(table: &str, directory: &str, dialect: &str, edition: &str, mount: &str) -> String {
      format!(
          "\n[[{table}.sources]]\ndirectory = \"{directory}\"\nmedia = \"text/markdown\"\ninterpretation = \"dialect\"\nrole = \"spec\"\nloading = \"scan\"\ndialect = \"{dialect}\"\nedition = \"{edition}\"\nmount = \"{mount}\"\n"
      )
  }

  /// The manifest of the package `org.acme/<name>` with these source rows.
  pub fn package_manifest(name: &str, version: &str, rows: &str) -> String {
      format!("[package]\ngroup = \"org.acme\"\nname = \"{name}\"\nversion = \"{version}\"\nkind = \"feat\"\n{rows}")
  }

  /// A scratch user home, a local registry directory and a project directory.
  pub struct Trial {
      pub user: UserScratch,
      pub registry: tempfile::TempDir,
      pub project: tempfile::TempDir,
  }

  impl Trial {
      pub fn start() -> Trial {
          let user = UserScratch::new();
          fs::write(user.settings.join("registry.toml"), "").unwrap();
          Trial {
              user,
              registry: tempfile::tempdir().unwrap(),
              project: tempfile::tempdir().unwrap(),
          }
      }

      /// Publishes `org.acme/<name>@<version>`: each file below `<registry>/org.acme/<name>/v<version>/`.
      pub fn publish(&self, name: &str, version: &str, files: &[(&str, &str)]) {
          let package = self.registry.path().join("org.acme").join(name).join(format!("v{version}"));
          for (path, text) in files {
              write(&package, path, text);
          }
      }

      /// Writes the project `org.acme/<name>`: its manifest (XML materialisation,
      /// the source rows, the required packages, the local registry) and its files.
      pub fn project(&self, name: &str, rows: &str, requires: &[(&str, &str)], files: &[(&str, &str)]) {
          let mut manifest = format!(
              "[project]\ngroup = \"org.acme\"\nname = \"{name}\"\nversion = \"1.0.0\"\nspec_format = \"xml\"\n{rows}\n[requires.packages]\n"
          );
          for (package, version) in requires {
              manifest.push_str(&format!("\"{package}\" = \"{version}\"\n"));
          }
          manifest.push_str(&format!(
              "\n[[registry]]\nname = \"local\"\nurl = \"file://{}\"\n",
              self.registry.path().display()
          ));
          write(self.project.path(), "vibe.toml", &manifest);
          for (path, text) in files {
              write(self.project.path(), path, text);
          }
      }

      /// `vibe <args> --path <project>` under the scratch home.
      pub fn run(&self, args: &[&str]) -> Output {
          self.user
              .vibe()
              .env("HOME", &self.user.settings)
              .env("USERPROFILE", &self.user.settings)
              .env_remove("VIBE_AGENT_COMMAND")
              .env_remove("VIBE_AGENT_ARGS")
              .args(args)
              .arg("--path")
              .arg(self.project.path())
              .output()
              .unwrap()
      }

      /// `vibe install --offline` of the required packages, or of `packages`; it must succeed.
      pub fn install(&self, packages: &[&str]) {
          let mut args = vec!["install", "--offline", "--assume-yes", "--no-default-registry"];
          args.extend_from_slice(packages);
          let output = self.run(&args);
          assert!(
              output.status.success(),
              "install: stdout={} stderr={}",
              String::from_utf8_lossy(&output.stdout),
              String::from_utf8_lossy(&output.stderr)
          );
      }

      /// The one JSON document a successful `vibe --json <args>` prints.
      pub fn json(&self, args: &[&str]) -> serde_json::Value {
          let mut full = vec!["--json"];
          full.extend_from_slice(args);
          let output = self.run(&full);
          assert!(
              output.status.success(),
              "{args:?}: stdout={} stderr={}",
              String::from_utf8_lossy(&output.stdout),
              String::from_utf8_lossy(&output.stderr)
          );
          serde_json::from_slice(&output.stdout).unwrap()
      }

      /// The unit `address` of `vibe --json units`, with every member.
      pub fn unit(&self, address: &str) -> serde_json::Value {
          let report = self.json(&["units"]);
          report["units"]
              .as_array()
              .unwrap()
              .iter()
              .find(|unit| unit["address"] == address)
              .unwrap_or_else(|| panic!("no unit {address} in {report}"))
              .clone()
      }

      /// The units of `vibe --json units <args>`, each without `digest` (checked to be
      /// `sha256:` and 64 more characters) and without `relations`.
      pub fn units(&self, args: &[&str]) -> Vec<serde_json::Value> {
          let mut full = vec!["units"];
          full.extend_from_slice(args);
          let report = self.json(&full);
          report["units"]
              .as_array()
              .unwrap()
              .iter()
              .map(|unit| {
                  let digest = unit["digest"].as_str().unwrap();
                  assert!(digest.starts_with("sha256:") && digest.len() == 71, "{digest}");
                  let mut unit = unit.clone();
                  let members = unit.as_object_mut().unwrap();
                  members.remove("digest");
                  members.remove("relations");
                  unit
              })
              .collect()
      }
  }
  ```
  (`Trial::start`, not `new`: clippy's `new_without_default` would ask for a `Default`.)
- Gates: test code only, no production code. Each new file is below 600 lines. `cargo clippy -p vibe-cli --all-targets -- -D warnings` and `cargo fmt -p vibe-cli` must pass. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Create `crates/vibe-cli/tests/polyglot_support/mod.rs` exactly as decided.
2. Create `crates/vibe-cli/tests/trial_1_three_dialects.rs`:
   ```rust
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
       "# Feature Specification: Invoices\n", "\n",
       "## User Scenarios & Testing\n", "\n",
       "### User Story 1 - Send an invoice (Priority: P1)\n", "\n",
       "A customer receives an invoice by email.\n", "\n",
       "**Acceptance Scenarios**:\n", "\n",
       "1. **Given** an order, **When** it ships, **Then** the customer receives an invoice.\n", "\n",
       "## Requirements\n", "\n",
       "### Functional Requirements\n", "\n",
       "- **FR-001**: System MUST send an invoice for every shipped order.\n",
   );

   const REMEMBER: &str = concat!(
       "# Feature Specification: Remember me\n", "\n",
       "## Requirements\n", "\n",
       "### Functional Requirements\n", "\n",
       "- **FR-001**: System MUST keep a remembered session for at most 30 days. [refines spec://org.acme/auth/openspec/session#Idle_timeout]\n",
   );

   const CONSTITUTION: &str = concat!(
       "# Shop Constitution\n", "\n",
       "## Core Principles\n", "\n",
       "### I. Invoices Are Immutable\n", "\n",
       "An issued invoice is never edited; a correction is a new invoice.\n",
   );

   const AUTH: &str = "spec://org.acme/auth/openspec/session#";
   const BILLING: &str = "spec://org.acme/billing/speckit/001-invoices/spec#";
   const SHOP: &str = "spec://org.acme/shop/speckit/";

   fn trial() -> Trial {
       let trial = Trial::start();
       trial.publish("policy", "1.0.0", &[
           ("vibe.toml", package_manifest("policy", "1.0.0", "").as_str()),
           ("vibevm/vibespecs/common/POLICY.xml", POLICY),
       ]);
       trial.publish("auth", "1.0.0", &[
           ("vibe.toml", package_manifest("auth", "1.0.0", &dialect_row("package", "openspec", "openspec", "2.2", "openspec")).as_str()),
           ("openspec/specs/session/spec.md", SESSION),
       ]);
       trial.publish("billing", "1.0.0", &[
           ("vibe.toml", package_manifest("billing", "1.0.0", &dialect_row("package", ".", "speckit", "1.4", "speckit")).as_str()),
           ("specs/001-invoices/spec.md", INVOICES),
       ]);
       trial.project(
           "shop",
           &dialect_row("project", ".", "speckit", "1.4", "speckit"),
           &[("org.acme/auth", "=1.0.0"), ("org.acme/billing", "=1.0.0"), ("org.acme/policy", "=1.0.0")],
           &[("specs/007-remember-me/spec.md", REMEMBER), (".specify/memory/constitution.md", CONSTITUTION)],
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
   ```
   (`vibevm/vibespecs` is `vibe_core::layout::current_specs_root()`.)
3. Test `units_of_three_dialects_and_a_native_package` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-REPORT-ORIGIN")]`: `let trial = trial();`, then `trial.units(&[])` equals exactly, in this order (the report sorts by address):
   ```rust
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
   ```
   `trial.unit(&format!("{SHOP}007-remember-me/spec#FR-001"))["relations"] == json!([{"verb": "refines", "target": format!("{AUTH}Idle_timeout"), "state": "resolved"}])`, the relations of `{AUTH}Idle_timeout` are `json!([])`, and `trial.json(&["units"])["diagnostics"] == json!([])`.
4. Test `requirements_list_req_and_principle_units_and_no_scenario` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-078#KIND-REQ")]`, `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-078#KIND-SCENARIO")]` and `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-078#KIND-PRINCIPLE")]`: on `trial()`, the addresses of `trial.json(&["requirements"])["rows"]` that start with `spec://org.acme/auth/`, `spec://org.acme/billing/`, `spec://org.acme/policy/` or `SHOP`, sorted, equal exactly `[format!("{AUTH}Idle_timeout"), format!("{BILLING}FR-001"), format!("{BILLING}US1"), "spec://org.acme/policy/common/POLICY#PASSWORD-LENGTH", format!("{SHOP}007-remember-me/spec#FR-001"), format!("{SHOP}constitution#Invoices_Are_Immutable")]` (no scenario address among all rows); the addresses of `trial.units(&["--kind", "scenario"])` are exactly the three scenario addresses of step 3 in that order; the addresses of `trial.units(&["--kind", "principle"])` are exactly `[format!("{SHOP}constitution#Invoices_Are_Immutable")]`.
5. Run the check (2 passed), `cargo fmt -p vibe-cli` and `cargo clippy -p vibe-cli --all-targets -- -D warnings`. In `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml` change `status="spec/done"` to `status="impl/done"` in exactly these opening tags, each occurring once: `<KIND-REQ fact="true" status="spec/done">`, `<KIND-SCENARIO fact="true" status="spec/done">`, `<KIND-PRINCIPLE fact="true" status="spec/done">`. Change no other byte.

**Not in this entry.** Trials 2 and 7 (POLY-LINK-TRIALS-2, -3), any production code (a failing assertion is reported to the lead with the capability it points at), the requirements report's text form, `vibe check`, and publishing to a real registry.

Entries that write `crates/vibe-cli/tests/polyglot_support/mod.rs` or `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml` run one after another.
