# POLY-LINK-CHANGES-3

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe change list` prints an open dialect change as `<mount>:<name>`, `vibe change show <name>|<mount>:<name>` prints the `vibe-dialect-change-report/1` document under `--json` and its text form otherwise, and `vibe change check` prints each dialect change under `<mount>:<name>` with its operation lines and one line per diagnostic, exits 1 when a dialect change is `stale` or has an Error diagnostic and 0 when it is `fresh` or `unknown`, and writes nothing.

**Write.** `crates/vibe-cli/Cargo.toml`, `Cargo.lock`, `crates/vibe-cli/src/commands/change/mod.rs`, `crates/vibe-cli/src/commands/change/dialect.rs` (new), `crates/vibe-cli/tests/cli_change_dialect.rs` (new), `vibevm/vibespecs/common/PROP-071-change-bindings-and-closure.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test cli_change_dialect`

**Depends on.** POLY-LINK-CHANGES-2, ADV-SDD-CHANGE-READ-3 (it also creates the PROP-071 fact CHANGE-COMMANDS that step 5 extends)

**Read first.**
- `crates/vibe-cli/src/commands/change/mod.rs` (ADV-SDD-CHANGE-READ-3, grown by POLY-OVERLAY-PINS-5 and the `pin`, `apply`, `close` entries): the private verb functions `list`, `show` and `check`, their text forms (list: `<id> <title>` or `<id> (invalid)`, `no authored changes` when empty; check: `<id> passed|failed`, `  <problem>`, `  op <id> <class> <target> <freshness>[ already-applied]`, last line `<n> passed, <m> failed`), the `--json` print `println!("{}", serde_json::to_string_pretty(&doc)?)`, the quiet rule `ctx.summary(text.lines().last().unwrap_or_default())`, and the exit rule of `check` (`Ok(Some(crate::exit_code::GENERAL))` when the document has not passed)
- `crates/vibe-requirements/src/change/report.rs` and `check.rs` (POLY-LINK-CHANGES-2): `ChangeListRow::mount`, `ShownChange::{Native, Dialect}`, `show_change`, `DialectChangeReport`, `DialectOperationRow`, `ChangeCheckRow::{mount, diagnostics}`
- `crates/vibe-requirements/src/change/model/dialect.rs` (POLY-LINK-CHANGES-1): `read_dialect_changes` (the test takes the current digest from it)
- `crates/vibe-cli/tests/cli_requirements.rs`: `fn snapshot` (the walker to copy) and the `UserScratch` use
- `crates/vibe-dialect/src/diagnostic.rs` (POLY-DIALECT-CRATE): `Diagnostic` fields, `Severity::as_str`
- No file of `vibe dialect`: `crates/vibe-cli/src/commands/dialect.rs` exists only once POLY-DIALECT-CLI-2 is done, and this entry takes nothing from it. Its own `diagnostic_line` (below) writes the same line `{severity} {code} {location} {message}` (`location` = `{file}:{start}-{end}`, `{file}` or `-`) with a two-space indent, so both commands show a diagnostic alike

**Spec.** In part spec://org.vibevm.core/vibevm/common/PROP-081#HOST-QUERIES-READ-SOURCES (the commands `list`, `show`, `check`), spec://org.vibevm.core/vibevm/common/PROP-080#CHANGE-CHECK-SHOWS-FRESHNESS (dialect changes) and spec://org.vibevm.core/vibevm/common/PROP-082#CHANGE-ERRORS-STOP-THE-FOLD ("`vibe change check` ... print[s] the diagnostics"). Also spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-COMMANDS, which stays impl/done and gains one sentence in step 5 (planner decision of 2026-11-30: the sentence comes with the CLI that prints the document; PROP-080 DIALECT-CHANGE-REPORT, which defines the document, came with POLY-LINK-CHANGES-2). No status changes: `pin`, `apply` and `close` of a dialect change come with POLY-WRITEBACK.

**Decisions already made.**
- `crates/vibe-cli/Cargo.toml`: add `vibe-dialect.workspace = true` under `[dependencies]` unless that exact line is already there (POLY-DIALECT-CLI-1 adds it); building updates `Cargo.lock`.
- New child module `commands/change/dialect.rs`, declared `mod dialect;` in `commands/change/mod.rs` (it keeps `mod.rs`, which many entries grow, under its budget), exactly:
  ```rust
  //! Text forms of dialect changes in `vibe change list|show|check` (PROP-081
  //! ##HOST-QUERIES-READ-SOURCES): a dialect change is shown as `<mount>:<name>`,
  //! and each diagnostic of the lowering takes one line.

  specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#HOST-QUERIES-READ-SOURCES");

  use vibe_requirements::change::DialectChangeReport;

  /// The name a change is shown under: `<mount>:<id>` for a dialect change.
  pub(super) fn shown_id(id: &str, mount: Option<&str>) -> String {
      match mount {
          Some(mount) => format!("{mount}:{id}"),
          None => id.to_string(),
      }
  }

  /// One diagnostic as an indented line: severity, code, location, message.
  pub(super) fn diagnostic_line(diagnostic: &vibe_dialect::Diagnostic) -> String {
      let location = match (&diagnostic.file, diagnostic.start_line, diagnostic.end_line) {
          (Some(file), Some(start), Some(end)) => format!("{file}:{start}-{end}"),
          (Some(file), _, _) => file.clone(),
          (None, _, _) => "-".to_string(),
      };
      format!(
          "  {} {} {location} {}\n",
          diagnostic.severity.as_str(),
          diagnostic.code,
          diagnostic.message
      )
  }

  /// The text form of `vibe change show` for a dialect change.
  pub(super) fn show_text(report: &DialectChangeReport) -> String {
      let mut text = format!(
          "change {}:{}: {}/{}\n  directory: {}\n",
          report.mount, report.id, report.dialect, report.edition, report.directory
      );
      for operation in &report.operations {
          text.push_str(&format!(
              "  op {} {} {} {}\n",
              operation.id,
              operation.class,
              operation.target,
              operation.base.as_deref().unwrap_or("unpinned")
          ));
      }
      for diagnostic in &report.diagnostics {
          text.push_str(&diagnostic_line(diagnostic));
      }
      text
  }
  ```
- `list`: a row with `mount: Some(mount)` prints `dialect::shown_id(&row.id, Some(mount))`, followed by ` (invalid)` when `row.valid` is false, then `\n`; a row with `mount: None` prints exactly as before. The JSON branch is unchanged (it prints the library document, which already holds `mount`).
- `show`: calls `vibe_requirements::change::show_change(&selected, &args.id)?` instead of `change_report`. Under `--json` it prints the `ShownChange` with the same `println!` (untagged: a native change prints the same `vibe-change-report/1` bytes as before). The text is the existing native text built from the `ChangeReport` for `ShownChange::Native(report)`, and `dialect::show_text(&report)` for `ShownChange::Dialect(report)`. A refusal (`no change`, `ambiguous`, a native read error) goes through `?` as before: one error on standard error, exit 1.
- `check`: the header line of each row becomes `format!("{} {}\n", dialect::shown_id(&row.id, row.mount.as_deref()), <passed|failed>)` (a native row prints as before); after the operation lines of the row, one `dialect::diagnostic_line(..)` per element of `row.diagnostics`. Nothing else changes: the problem lines, the operation lines, the last line `<n> passed, <m> failed`, the JSON branch and the exit rule (`Some(GENERAL)` when the document has not passed).
- Gates: vibe-cli is gated: no `unwrap`/`expect` in production code; the new file starts with `specmark::scope!`; its items are `pub(super)`, so no doctest. File budget 600: `dialect.rs` is about 60 lines; `mod.rs` grows by about 15 (`wc -l` before and after). `cargo clippy -p vibe-cli --all-targets -- -D warnings`.

**Tests and steps.**
1. Add the dependency line, `commands/change/dialect.rs`, `mod dialect;` and the three edits of `mod.rs`.
2. Create `crates/vibe-cli/tests/cli_change_dialect.rs` starting with `//! \`vibe change list|show|check\` over the changes of dialect sources (PROP-081 ##HOST-QUERIES-READ-SOURCES).`, with `use std::collections::BTreeMap;`, `use std::fs;`, `use std::path::Path;`, `use std::process::Output;`, `use vibe_test_support::UserScratch;`, a copy of `fn snapshot` from `cli_requirements.rs`, and:
   ```rust
   const MANIFEST: &str = concat!(
       "[project]\n", "group = \"org.acme\"\n", "name = \"auth\"\n", "version = \"1.0.0\"\n", "\n",
       "[[project.sources]]\n", "directory = \"openspec\"\n", "media = \"text/markdown\"\n",
       "interpretation = \"dialect\"\n", "role = \"spec\"\n", "loading = \"scan\"\n",
       "dialect = \"openspec\"\n", "edition = \"2.2\"\n", "mount = \"openspec\"\n", "\n",
       "[[project.sources]]\n", "directory = \".\"\n", "media = \"text/markdown\"\n",
       "interpretation = \"dialect\"\n", "role = \"spec\"\n", "loading = \"scan\"\n",
       "dialect = \"speckit\"\n", "edition = \"1.4\"\n", "mount = \"speckit\"\n",
   );
   const SESSION: &str = concat!(
       "# Session\n", "\n", "## Purpose\n", "\n",
       "Sessions keep a user signed in between requests and end when the user is away.\n", "\n",
       "## Requirements\n", "\n", "### Requirement: Idle timeout\n", "\n",
       "The system SHALL end a session after 15 minutes without activity.\n", "\n",
       "#### Scenario: Active session is kept\n", "\n",
       "- **WHEN** a request arrives within 15 minutes\n", "- **THEN** the session stays open\n", "\n",
       "#### Scenario: Session ends when idle\n", "\n",
       "- **WHEN** no request arrives for 15 minutes\n", "- **THEN** the session is closed\n",
   );
   const REMEMBER: &str = concat!(
       "## ADDED Requirements\n", "\n", "### Requirement: Remember me\n", "\n",
       "The system SHALL remember a signed-in user for 30 days.\n", "\n",
       "#### Scenario: Returning user\n", "\n",
       "- **WHEN** the user returns within 30 days\n", "- **THEN** the user is still signed in\n",
   );
   const SHORTEN: &str = concat!(
       "## MODIFIED Requirements\n", "\n", "### Requirement: Idle timeout\n", "\n",
       "The system SHALL end a session after 10 minutes without activity.\n", "\n",
       "#### Scenario: Active session is kept\n", "\n",
       "- **WHEN** a request arrives within 10 minutes\n", "- **THEN** the session stays open\n", "\n",
       "#### Scenario: Session ends when idle\n", "\n",
       "- **WHEN** no request arrives for 10 minutes\n", "- **THEN** the session is closed\n",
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
       write(root.path(), "openspec/changes/remember-me/specs/session/spec.md", REMEMBER);
       write(root.path(), "openspec/changes/shorten-idle-timeout/specs/session/spec.md", SHORTEN);
       write(root.path(), "specs/007-remember-me/spec.md", "# Feature Specification: Remember me\n");
       root
   }

   fn vibe(user: &UserScratch, root: &Path, args: &[&str]) -> Output {
       user.vibe().args(args).arg("--path").arg(root).output().unwrap()
   }

   fn lines(output: &Output) -> Vec<String> {
       String::from_utf8(output.stdout.clone()).unwrap().lines().map(str::to_string).collect()
   }

   fn selected(root: &Path) -> vibe_workspace::SelectedWorkspace {
       vibe_workspace::Workspace::discover_selected(root).unwrap()
   }
   ```
3. Test `list_and_show_name_dialect_changes`: `let user = UserScratch::new(); let root = project(); let before = snapshot(root.path());`. `vibe(.., &["change", "list"])` exits 0 with `lines == ["openspec:remember-me", "openspec:shorten-idle-timeout", "speckit:007-remember-me"]`; `vibe(.., &["--json", "change", "list"])` prints one JSON value equal to `serde_json::to_value(vibe_requirements::change::list_changes(&selected(root.path())).unwrap()).unwrap()`. `vibe(.., &["change", "show", "remember-me"])` exits 0 with `lines == ["change openspec:remember-me: openspec/2.2", "  directory: openspec/changes/remember-me", "  op op-add-a141df1ee0b8 add spec://org.acme/auth/openspec/session#Remember_me unpinned"]`. `vibe(.., &["--json", "change", "show", "speckit:007-remember-me"])` exits 0 and its JSON equals `serde_json::to_value(vibe_requirements::change::show_change(&selected(root.path()), "speckit:007-remember-me").unwrap()).unwrap()` and has `["protocol"] == "vibe-dialect-change-report/1"`. `vibe(.., &["change", "show", "openspec:nope"])` exits 1, its standard output is empty and its standard error contains ``no change `openspec:nope` in this project``. `snapshot(root.path()) == before`.
4. Test `check_prints_freshness_and_diagnostics_of_dialect_changes`: `let user = UserScratch::new(); let root = project();`; `let digest = vibe_requirements::change::read_dialect_changes(&selected(root.path())).unwrap().documents.live_unit(IDLE).map(vibe_specdoc::unit_digest).unwrap();`; write `openspec/changes/shorten-idle-timeout/vibe-change.toml` = `format!("schema = 1\nrecipe = \"{}\"\n\n[[pin]]\ncapability = \"session\"\nclass = \"replace\"\nkey = \"Idle timeout\"\nbase = \"{digest}\"\n", vibe_dialect::recipe("openspec", "2.2").unwrap().id())`. Then `let before = snapshot(root.path());` and `vibe(.., &["change", "check"])` exits 0 and its lines contain `openspec:remember-me passed`, `  op op-add-a141df1ee0b8 add spec://org.acme/auth/openspec/session#Remember_me unknown`, `openspec:shorten-idle-timeout passed`, `format!("  op op-replace-617b4267f15a replace {IDLE} fresh")` and `speckit:007-remember-me passed`, its last line is `3 passed, 0 failed`, and `snapshot(root.path()) == before`. Write `openspec/specs/session/spec.md` = `SESSION.replace("after 15 minutes", "after 20 minutes")`: `vibe(.., &["change", "check"])` exits 1, its lines contain `openspec:shorten-idle-timeout failed`, `  freshness is stale` and `format!("  op op-replace-617b4267f15a replace {IDLE} stale")`, and its last line is `2 passed, 1 failed`. Write `openspec/changes/broken/specs/spec.md` = `## ADDED Requirements\n`: `vibe(.., &["change", "check", "openspec:broken"])` exits 1 with `lines == ["openspec:broken failed", "  error unsupported-construct openspec/changes/broken/specs/spec.md `changes/broken/specs/spec.md` is not read as a delta spec; move it to specs/<capability>/spec.md", "0 passed, 1 failed"]`, and `vibe(.., &["--json", "change", "check", "openspec:broken"])` exits 1 with JSON equal to `serde_json::to_value(vibe_requirements::change::check_changes(&selected(root.path()), &["openspec:broken".to_string()]).unwrap()).unwrap()`.
5. In `vibevm/vibespecs/common/PROP-071-change-bindings-and-closure.xml` replace `No command writes to the project.</CHANGE-COMMANDS>` (it occurs once) with `No command writes to the project. For a change that a dialect recipe found, show prints the vibe-dialect-change-report/1 document of PROP-080#DIALECT-CHANGE-REPORT in place of vibe-change-report/1.</CHANGE-COMMANDS>`; change no other byte. Run the check, then `cargo test -p vibe-cli --test cli_change` and `--test cli_change_check_freshness` (native output unchanged), `cargo fmt -p vibe-cli` and `cargo clippy -p vibe-cli --all-targets -- -D warnings`. `specmap.json` is regenerated by the lead.

**Not in this entry.** The MCP tool (POLY-LINK-CHANGES-4), `vibe change pin|apply|close` of a dialect change (POLY-WRITEBACK), a `--path`-less form, a progress task, one shared diagnostic-line function with `vibe dialect check`, and any change to the library documents.

Entries that write `crates/vibe-cli/src/commands/change/mod.rs`, `crates/vibe-cli/Cargo.toml`, `Cargo.lock` or `vibevm/vibespecs/common/PROP-071-change-bindings-and-closure.xml` run one after another.
