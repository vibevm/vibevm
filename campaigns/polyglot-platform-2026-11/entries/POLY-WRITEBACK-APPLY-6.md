# POLY-WRITEBACK-APPLY-6

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe change apply <id> [--plan-only] [--allow-unpinned] [--json]`, where `<id>` names an open OpenSpec change by the rule of `vibe change show` (for example `openspec:shorten`), prints the `vibe-fold-plan/1` plan or folds the change (capability specs, `closure.toml`, the move to `changes/archive/<UTC date>-<name>/`) and prints `vibe-fold-result/1`, exiting 0 only when the plan refuses nothing or the fold applied, and 1 when the change cannot be folded (an Error in its files, or an edition without a patch backend such as a Spec Kit feature), when an operation is refused, or when the archive directory exists.

**Write.** `crates/vibe-cli/src/commands/change/apply.rs`, `crates/vibe-cli/tests/cli_change_apply_openspec.rs` (new), `vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml`, `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml`, `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test cli_change_apply_openspec`

**Depends on.** POLY-WRITEBACK-APPLY-5, POLY-WRITEBACK-PINS-3, POLY-OVERLAY-APPLY, POLY-LINK-CHANGES-2, POLY-LINK-CHANGES-3

**Read first.**
- `crates/vibe-cli/src/commands/change/apply.rs` (POLY-OVERLAY-PLAN-5, POLY-OVERLAY-APPLY-2): `pub(super) fn run(ctx: &crate::output::Context, args: crate::cli::ChangeApplyArgs) -> anyhow::Result<Option<u8>>`, its node resolution, `read_change_model`, `read_documents`, `plan_fold`, `apply_fold`, the plan text (header `change <id>: freshness <word>, <n> operation(s)`, one line per operation, one `would drop` line per entry), the result text (header `change <id>: <outcome>`, one line per operation, `  wrote <path>` per file), the JSON print `println!("{}", serde_json::to_string_pretty(..)?)` and the exit rules.
- `crates/vibe-cli/src/commands/change/pin.rs` (POLY-WRITEBACK-PINS-3): how it reads `read_dialect_changes`, matches `resolve` and runs the native path with the resolved id.
- `crates/vibe-cli/src/commands/change/dialect.rs` (POLY-LINK-CHANGES-3): `pub(super) fn shown_id(id, mount) -> String` and `pub(super) fn diagnostic_line(diagnostic) -> String`.
- `crates/vibe-requirements/src/change/fold/dialect.rs` (POLY-WRITEBACK-APPLY-2, -3): `plan_dialect_fold(read, change, allow_unpinned, today) -> Option<DialectFold>`, `DialectFold { evaluation, archive, stopped, edits, edited }`; `fold/report.rs`: `FoldPlan::refused`.
- `crates/vibe-requirements/src/change/fold/dialect_apply.rs` (POLY-WRITEBACK-APPLY-5): `apply_dialect_fold(selected, read, change, fold) -> Result<FoldResult, ModelError>`; `fold/apply.rs`: `FoldResult { protocol, change, outcome, operations, files, diagnostics }`, `FoldOutcome`.
- `crates/vibe-cli/tests/cli_change_pin_openspec.rs` (POLY-WRITEBACK-PINS-3): `write`, `vibe`, `snapshot`, to copy.
- `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml` sections `<fold>` and `<patch>`: CHANGE-ERRORS-STOP-THE-FOLD, FOLD-CLOSURE-FOR-OPENSPEC, ARCHIVE-MOVE.
- `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml` section `<patching>`: PATCH-BACKEND, PLANNED-OPERATION, TEXT-EDIT-RULES, PATCH-POST-VERIFY.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-082#FOLD-CLOSURE-FOR-OPENSPEC`, `spec://org.vibevm.core/vibevm/common/PROP-082#ARCHIVE-MOVE`, `spec://org.vibevm.core/vibevm/common/PROP-082#CHANGE-ERRORS-STOP-THE-FOLD`, `spec://org.vibevm.core/vibevm/common/PROP-081#PATCH-BACKEND`, `spec://org.vibevm.core/vibevm/common/PROP-081#PLANNED-OPERATION`, `spec://org.vibevm.core/vibevm/common/PROP-081#TEXT-EDIT-RULES`, `spec://org.vibevm.core/vibevm/common/PROP-081#PATCH-POST-VERIFY`, `spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-WRITE-DIALECT`, `spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-STEPS`, `spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-EXIT-CODES` and `spec://org.vibevm.core/vibevm/common/PROP-082#PINS-FILE`. Status: all eleven become impl/done in this entry (step 5): the command is the last part each of them names. FOLD-EXIT-CODES moved here from POLY-OVERLAY-APPLY-2 (planner decision of 2026-11-30): its clause "the change is refused as a whole, even when it has no operation (for example a Spec Kit change)" is the exit 1 of a stopped dialect fold, which the tests `a_change_that_cannot_be_folded_writes_nothing` and `an_edition_without_a_patch_backend_is_not_folded` below show. Their library parts are POLY-WRITEBACK-PATCH-1, -OPENSPEC-1, -APPLY-2, -APPLY-3 and -APPLY-5; `pin` and `check` print the diagnostics of a change that cannot be folded (POLY-WRITEBACK-PINS-3, POLY-LINK-CHANGES-3). FOLD-STEPS was left to this milestone by POLY-OVERLAY-APPLY-1 (its step 7 names FOLD-WRITE-DIALECT); PINS-FILE by POLY-OPENSPEC-CHANGE-1 and POLY-WRITEBACK-PINS-1 (`vibe change pin` writes the file since POLY-WRITEBACK-PINS-3, and test 3 below shows that it moves with the change into the archive).

**Decisions already made.**
- The check before and after the work: no test target `cli_change_apply_openspec` exists today, so cargo fails and the wrapper exits non-zero. After the work four tests run and pass.
- Which change an id names: the rule of `vibe change show`, exactly as `pin.rs` applies it. After resolving the node, `run` reads `let read = vibe_requirements::change::read_dialect_changes(&selected)?;` and matches `vibe_requirements::change::resolve(&read, &args.id)?` (an unknown `<mount>:<name>` or an ambiguous name exits 1 through the error path): `Named::Native(id)` runs the native path, `Named::Dialect(change)` the dialect path. The native path is the existing body after the node resolution, moved unchanged into `fn native(ctx: &crate::output::Context, args: &crate::cli::ChangeApplyArgs, selected: &vibe_workspace::SelectedWorkspace, id: &str) -> anyhow::Result<Option<u8>>`, using `id` where it used `&args.id`.
- Printing: the plan text and the result text of the native path move, unchanged, into `fn print_plan(ctx: &crate::output::Context, shown: &str, plan: &FoldPlan) -> anyhow::Result<()>` and `fn print_result(ctx: &crate::output::Context, shown: &str, result: &FoldResult) -> anyhow::Result<()>`, where `shown` takes the place of the change id in the header line; the native path passes `&plan.change` and `&result.change`, so its output does not change by one byte. Under `ctx.is_json()` both print the document alone with `println!("{}", serde_json::to_string_pretty(..)?)`, never `ctx.emit_json` (PROP-080 REPORTS-PRINTED-EXACTLY).
- The dialect path, exactly:
  ```rust
  /// `vibe change apply` for an open change of a dialect source (PROP-082 section 9).
  #[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#FOLD-CLOSURE-FOR-OPENSPEC")]
  fn dialect(
      ctx: &crate::output::Context,
      args: &crate::cli::ChangeApplyArgs,
      selected: &vibe_workspace::SelectedWorkspace,
      read: &vibe_requirements::change::DialectChanges,
      change: &vibe_requirements::change::DialectChange,
  ) -> anyhow::Result<Option<u8>> {
      // PROP-082 ARCHIVE-MOVE: the date is read once, in UTC, and used by the plan and the move.
      let today = chrono::Utc::now().format("%Y-%m-%d").to_string();
      let fold = vibe_requirements::change::plan_dialect_fold(read, change, args.allow_unpinned, &today)
          .ok_or_else(|| {
              anyhow::anyhow!(
                  "violates REQ spec://org.vibevm.core/vibevm/common/PROP-082#FOLD-CLOSURE-FOR-OPENSPEC: the change `{}` has no source row in this read ; fix: report this as a defect",
                  change.id
              )
          })?;
      let shown = super::dialect::shown_id(&change.id, Some(&change.mount));
      if args.plan_only {
          print_plan(ctx, &shown, &fold.evaluation.plan)?;
          print_diagnostics(ctx, &fold.evaluation.plan.diagnostics);
          let refused = fold.stopped || fold.evaluation.plan.refused();
          return Ok(refused.then_some(crate::exit_code::GENERAL));
      }
      let result = vibe_requirements::change::apply_dialect_fold(selected, read, change, fold)?;
      print_result(ctx, &shown, &result)?;
      print_diagnostics(ctx, &result.diagnostics);
      Ok((result.outcome != FoldOutcome::Applied).then_some(crate::exit_code::GENERAL))
  }

  /// The diagnostics of a dialect fold, one line each, in the text form only.
  fn print_diagnostics(ctx: &crate::output::Context, diagnostics: &[vibe_dialect::Diagnostic]) {
      if ctx.is_json() {
          return;
      }
      for diagnostic in diagnostics {
          print!("{}", super::dialect::diagnostic_line(diagnostic));
      }
  }
  ```
  `print_diagnostics` writes its lines the same way `print_plan` writes its lines; when `print_plan` uses another writer than `print!`, `print_diagnostics` uses that writer. A stopped fold (an Error in the change's files, or no patch backend) prints its plan or its `refused` result with no operation and exits 1 (PROP-082 CHANGE-ERRORS-STOP-THE-FOLD); a refused or restored result exits 1 with the document printed and no error message; never `bail!` after printing. The archive check (`target-exists`) belongs to the fold, not to the plan: `--plan-only` does not look at `changes/archive/`.
- `ModelError` passes into `anyhow` with `?`. `vibe_dialect` is a dependency of `vibe-cli` since POLY-LINK-CHANGES-3; `chrono` already is one (`chrono.workspace = true`). No `Cargo.toml` changes.
- Gates: vibe-cli is gated: no `unwrap` or `expect` in `apply.rs` (tests may unwrap); `specmark::scope!` of the file stays. File budget 600: `apply.rs` grows by about 70 lines (`wc -l` before and after). `cargo clippy -p vibe-cli --all-targets -- -D warnings`. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Split `run` into the node resolution, the `resolve` match, `native`, `dialect`, `print_plan`, `print_result` and `print_diagnostics` as decided; add the imports `FoldOutcome`, `FoldPlan`, `FoldResult`, `Named` from `vibe_requirements::change` where the file has its other `use` lines.
2. Create `crates/vibe-cli/tests/cli_change_apply_openspec.rs` with `//! \`vibe change apply\` on OpenSpec changes (PROP-082 sections 9 and 10).` as its first line, then `use std::collections::BTreeMap;`, `use std::fs;`, `use std::path::{Path, PathBuf};`, `use std::process::Output;`, `use vibe_test_support::UserScratch;`, the constants `MANIFEST` and `SESSION` with exactly the bytes of the constants of the same names in `crates/vibe-requirements/src/change/dialect_pin_cases.rs` (POLY-WRITEBACK-PINS-2), `SHORTEN` with exactly the bytes of `SHORTEN` in `crates/vibe-requirements/src/change/fold_dialect_patch_cases.rs` (POLY-WRITEBACK-APPLY-3), `write` and `snapshot` copied from `cli_change_pin_openspec.rs` (test binaries share no code), and:
   ```rust
   const SPEC: &str = "openspec/specs/session/spec.md";
   const SPECKIT_ROW: &str = concat!(
       "\n", "[[project.sources]]\n", "directory = \".\"\n", "media = \"text/markdown\"\n",
       "interpretation = \"dialect\"\n", "role = \"spec\"\n", "loading = \"scan\"\n",
       "dialect = \"speckit\"\n", "edition = \"1.4\"\n", "mount = \"speckit\"\n",
   );
   /// The text form of the plan of a change that cannot be folded.
   const BROKEN_TEXT: &str = concat!(
       "change openspec:broken: freshness unknown, 0 operation(s)\n",
       "  error unsupported-construct openspec/changes/broken/specs/spec.md `changes/broken/specs/spec.md` is not read as a delta spec; move it to specs/<capability>/spec.md\n",
   );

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
       UserScratch::new().vibe().args(args).arg("--path").arg(root).output().unwrap()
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
   ```
3. Test `apply_folds_an_openspec_change_and_archives_it` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#FOLD-CLOSURE-FOR-OPENSPEC")]`: `let root = project(&[("openspec/changes/shorten/specs/session/spec.md", SHORTEN)]);`; `vibe(root.path(), &["change", "pin", "openspec:shorten"])` succeeds; `let before = snapshot(root.path());`. `vibe(.., &["--json", "change", "apply", "openspec:shorten", "--plan-only"])` exits 0 and its JSON `plan` has `["protocol"] == "vibe-fold-plan/1"`, `["change"] == "shorten"`, `["freshness"] == "fresh"`, `["operations"][0]["id"] == "op-replace-617b4267f15a"` and `["operations"][0]["outcome"] == "apply"`; `snapshot(root.path()) == before`. Then `let first = today();`, `let out = vibe(.., &["--json", "change", "apply", "openspec:shorten"]);`, `let last = today();`; `let day = if root.path().join(format!("openspec/changes/archive/{first}-shorten")).is_dir() { first } else { last };` and `let archive = format!("openspec/changes/archive/{day}-shorten");`. `out` exits 0 and its JSON `result` has `["protocol"] == "vibe-fold-result/1"`, `["outcome"] == "applied"`, `["operations"][0]["outcome"] == "applied"`, `["operations"][0]["result"] == plan["operations"][0]["planned"]` and `["files"] == serde_json::json!([format!("{archive}/closure.toml"), SPEC])`. `text(root.path(), SPEC) == SESSION.replace("15 minutes", "10 minutes")`; `openspec/changes/shorten` does not exist; `text(root.path(), &format!("{archive}/specs/session/spec.md")) == SHORTEN`; `{archive}/vibe-change.toml` is a file. `let closure = vibe_core::manifest::change::ClosureRecord::parse_str(&text(root.path(), &format!("{archive}/closure.toml"))).unwrap();` has `change == "shorten"`, one operation, `operations[0].base.as_deref() == plan["operations"][0]["base"].as_str()` and `operations[0].result.as_deref() == result["operations"][0]["result"].as_str()`. Finally `vibe(.., &["change", "apply", "openspec:shorten"])` exits 1 and its standard error contains ``no change `openspec:shorten` in this project`` (an archived change is not open).
4. Three more tests:
   - `a_change_that_cannot_be_folded_writes_nothing` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#CHANGE-ERRORS-STOP-THE-FOLD")]`: `let root = project(&[("openspec/changes/broken/specs/spec.md", "## ADDED Requirements\n")]); let before = snapshot(root.path());`. `vibe(.., &["--json", "change", "apply", "openspec:broken", "--plan-only"])` exits 1 with `["freshness"] == "unknown"`, `["operations"] == serde_json::json!([])`, `["diagnostics"][0]["severity"] == "error"` and `["diagnostics"][0]["file"] == "openspec/changes/broken/specs/spec.md"`. `vibe(.., &["change", "apply", "openspec:broken", "--plan-only"])` exits 1 and `String::from_utf8(out.stdout).unwrap() == BROKEN_TEXT` (the native header with the shown name, then the diagnostic line of POLY-LINK-CHANGES-3). `vibe(.., &["--json", "change", "apply", "openspec:broken"])` exits 1 with `["outcome"] == "refused"`, `["operations"] == serde_json::json!([])` and `["files"] == serde_json::json!([])`. `snapshot(root.path()) == before`. Then `vibe(.., &["--json", "change", "pin", "openspec:broken"])` exits 0 and its `["diagnostics"][0]["code"] == "unsupported-construct"` (pin still works and prints the diagnostics).
   - `an_existing_archive_refuses_and_a_dated_name_is_kept` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#ARCHIVE-MOVE")]`: `let root = project(&[("openspec/changes/shorten/specs/session/spec.md", SHORTEN), ("openspec/changes/2026-01-02-tweak/specs/session/spec.md", SHORTEN)]);`; `let first = chrono::Utc::now().date_naive();` and for `day` in `[first, first.succ_opt().unwrap()]` create the empty directory `openspec/changes/archive/<day as %Y-%m-%d>-shorten`; `let before = snapshot(root.path());`. `vibe(.., &["--json", "change", "apply", "openspec:shorten", "--allow-unpinned"])` exits 1 with `["outcome"] == "refused"`, `["files"] == serde_json::json!([])`, and a last element of `["diagnostics"]` with `["code"] == "target-exists"`, `["severity"] == "error"` and a `["file"]` that starts with `openspec/changes/archive/` and ends with `-shorten`; `snapshot(root.path()) == before`. Then `vibe(.., &["--json", "change", "apply", "openspec:2026-01-02-tweak", "--allow-unpinned"])` exits 0 with `["files"] == serde_json::json!(["openspec/changes/archive/2026-01-02-tweak/closure.toml", SPEC])`, and `openspec/changes/archive/2026-01-02-tweak/specs/session/spec.md` is a file.
   - `an_edition_without_a_patch_backend_is_not_folded` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-WRITE-DIALECT")]`: `let root = project(&[("specs/007-remember-me/spec.md", "# Feature Specification: Remember me\n")]);` then append `SPECKIT_ROW` to `vibe.toml` (`write(root.path(), "vibe.toml", &format!("{MANIFEST}{SPECKIT_ROW}"))`); `let before = snapshot(root.path());`. `vibe(.., &["--json", "change", "apply", "speckit:007-remember-me", "--plan-only"])` exits 1 with `["operations"] == serde_json::json!([])`, `["diagnostics"][0]["code"] == "unsupported-target-format"` and `["diagnostics"][0]["message"] == "the dialect edition `speckit/1.4` has no patch backend, so its changes are not folded"`; `vibe(.., &["--json", "change", "apply", "speckit:007-remember-me"])` exits 1 with `["outcome"] == "refused"`; `snapshot(root.path()) == before`.
5. In `PROP-082-openspec-dialect.xml` replace `<FOLD-CLOSURE-FOR-OPENSPEC fact="true" status="spec/done">`, `<ARCHIVE-MOVE fact="true" status="spec/done">`, `<CHANGE-ERRORS-STOP-THE-FOLD fact="true" status="spec/done">` and `<PINS-FILE fact="true" status="spec/done">`; in `PROP-081-dialects-and-lowering.xml` replace `<PATCH-BACKEND fact="true" status="spec/done">`, `<PLANNED-OPERATION fact="true" status="spec/done">`, `<TEXT-EDIT-RULES fact="true" status="spec/done">` and `<PATCH-POST-VERIFY fact="true" status="spec/done">`; in `PROP-080-overlay-operations-and-fold.xml` replace `<FOLD-WRITE-DIALECT fact="true" status="spec/done">`, `<FOLD-STEPS fact="true" status="spec/done">` and `<FOLD-EXIT-CODES fact="true" status="spec/done">`; each with the same text ending in `status="impl/done">` (each opening tag occurs once). Change no other byte.
6. Run the check (4 passed), then `cargo test -p vibe-cli --test cli_change_apply` and `--test cli_change_apply_plan` (the native command prints the same bytes), `cargo fmt -p vibe-cli` and `cargo clippy -p vibe-cli --all-targets -- -D warnings`. Commit the Write list together.

**Not in this entry.** The edition's text and tombstones checked end to end (POLY-WRITEBACK-APPLY-7), `vibe change close` of a dialect change (POLY-WRITEBACK-APPLY-8, -9), the corpus fold files (POLY-WRITEBACK-TRIALS), an MCP tool, a `--date` option or any other source of the date than the UTC clock, and any change to the native text or JSON.

Entries that write `crates/vibe-cli/src/commands/change/apply.rs`, `vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml`, `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml` or `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml` run one after another.
