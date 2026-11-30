# POLY-OVERLAY-CLOSE-3

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe change close <id> [--path <project>]` writes `closure.toml` after a fold and prints `vibe-change-close/1` (alone on stdout under `--json`), refuses with `not-applied` and exit 1 before the fold, exits 2 on a usage error, and across `pin`, `check`, `apply` and `close` the change's `change.toml` keeps every byte and `delta.toml` changes only through `vibe change pin`.

**Write.** `crates/vibe-cli/src/cli/change.rs`, `crates/vibe-cli/src/cli/change/write.rs`, `crates/vibe-cli/src/commands/change/mod.rs`, `crates/vibe-cli/src/commands/change/close.rs`, `crates/vibe-cli/tests/cli_change_close.rs`, `vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test cli_change_close`

**Depends on.** POLY-OVERLAY-CLOSE-2, POLY-OVERLAY-APPLY-2, POLY-OVERLAY-PINS-5

**Read first.**
- `crates/vibe-cli/src/commands/change/apply.rs` (from POLY-OVERLAY-PLAN-5 and APPLY-2: node resolution, printing the document with `println!("{}", serde_json::to_string_pretty(..)?)`, text output, and `Ok(Some(crate::exit_code::GENERAL))` returned after the document is printed to exit 1 without an error)
- `crates/vibe-cli/src/cli/change.rs`, `cli/change/write.rs`, `commands/change/mod.rs` (the `Pin` and `Apply` variants, args and arms: `pin::run(ctx, args).map(|()| None)` for a verb returning `anyhow::Result<()>`, `apply::run(ctx, args)` for one returning `anyhow::Result<Option<u8>>`; the dispatcher `pub(crate) fn run(ctx, args) -> anyhow::Result<Option<u8>>`)
- `crates/vibe-requirements/src/change/close.rs` (from POLY-OVERLAY-CLOSE-2: `close_change`, `CloseReport`, `CloseOutcome`)
- `crates/vibe-cli/tests/overlay_support/mod.rs` and `crates/vibe-cli/tests/cli_change_apply.rs` (`Overlay`, `replace_delta`, `session_digest`, `REPLACE_15`)
- `vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml` (facts CLOSURE-RECORD, CLOSURE-REPORT, REPORTS-PRINTED-EXACTLY, NO-VERDICT, CHANGE-MANIFEST-UNTOUCHED, FRESHNESS-DEFAULT-IS-NOT-FRESH, REFUSAL-CODES, REFUSALS-CITE-THIS-DOCUMENT)

**Spec.** spec://org.vibevm.core/vibevm/common/PROP-080#CLOSURE-RECORD, #CLOSURE-REPORT, #REPORTS-PRINTED-EXACTLY, #NO-VERDICT, #CHANGE-MANIFEST-UNTOUCHED, #FRESHNESS-DEFAULT-IS-NOT-FRESH, #REFUSAL-CODES, #REFUSALS-CITE-THIS-DOCUMENT (all under spec://org.vibevm.core/vibevm/common/PROP-080). Status: all eight become impl/done in this entry; the last five hold across every command this milestone added, which the test exercises together.

**Decisions already made.**
- Args in `write.rs`:
```
/// Arguments of `vibe change close`.
#[derive(Debug, clap::Args)]
pub struct ChangeCloseArgs {
    /// The change id.
    pub id: String,
    /// Project root; defaults to the current directory.
    #[arg(long, default_value = ".")]
    pub path: PathBuf,
}
```
  Variant in `ChangeSubcommand`: `/// Record that every operation of a change is applied: write closure.toml.` `Close(ChangeCloseArgs),`. Dispatcher: `mod close;` and `ChangeSubcommand::Close(args) => close::run(ctx, args),` (no `.map`: `close::run` returns `anyhow::Result<Option<u8>>`).
- `close.rs`: line 1 `//! \`vibe change close\`: record that a change is fully applied.`, line 2 `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#CLOSURE-RECORD");`. `#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#CLOSURE-RECORD")] pub(super) fn run(ctx: &crate::output::Context, args: crate::cli::ChangeCloseArgs) -> anyhow::Result<Option<u8>>`: resolve the node as `apply.rs` does; `let report = vibe_requirements::change::close_change(&selected, &args.id)?;` (a change or delta that cannot be read is an error: exit 1 through the error path); under `ctx.is_json()` `println!("{}", serde_json::to_string_pretty(&report)?);` (the document alone; not `ctx.emit_json`, which stamps `invoked_by` and `unattended` members onto it), otherwise the lines `change <id>: <outcome>` then `  wrote <path>` when closed, or `  not-applied <address>` per diagnostic when refused (each line ending in `\n`); then return `Ok(Some(crate::exit_code::GENERAL))` when `report.outcome == CloseOutcome::Refused` and `Ok(None)` otherwise. A refusal is not an error: the document is printed and the exit code is 1, with no error message; never `bail!` after printing. Exit 0 closed, 1 refused or unreadable, 2 usage (clap).
- No `unwrap`/`expect` in `close.rs`. New files stay under 600 lines; `cli/change.rs` grows by 2 lines, `write.rs` by about 10, `commands/change/mod.rs` by 2 (`wc -l`). clippy `-D warnings`.

**Tests and steps.**
1. Add `ChangeCloseArgs`, the variant, the arm and `close.rs`.
2. Create `cli_change_close.rs` with `mod overlay_support;`, `use overlay_support::*;` and the helpers `replace_delta` and `session_digest` copied from `cli_change_apply.rs`.
3. Test `close_refuses_before_the_fold_and_records_after_it` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#CLOSURE-RECORD")]`: `Overlay::new(&replace_delta(&session_digest("IDLE-TIMEOUT")), &[("op-1.xml", REPLACE_15)])`; `vibe(&["--json", "change", "close", ID])` exits 1, its stdout parses as exactly one JSON value with `protocol == "vibe-change-close/1"`, `outcome == "refused"`, `path == null`, `diagnostics[0]["code"] == "not-applied"`, and `change_dir().join("closure.toml")` does not exist. Then `vibe(&["change", "apply", ID])` exits 0, and `vibe(&["--json", "change", "close", ID])` exits 0 with `outcome == "closed"` and `path == format!("vibevm/vibespecs/changes/{ID}/closure.toml")`; `vibe_core::manifest::change::ClosureRecord::parse_str(&o.read(&o.change_dir().join("closure.toml"))).unwrap()` (POLY-OVERLAY-CLOSE-1: `parse_str(text: &str) -> Result<ClosureRecord, ClosureError>`, fields `change`, `delta_identity` and `operations: Vec<ClosureOperation>`, each with `id`, `target`, `base: Option<String>`, `result: Option<String>`) has `change == ID`, one operation with `id == "op-1"`, `base == Some(session_digest("IDLE-TIMEOUT"))` and `result == Some(o.digest("IDLE-TIMEOUT"))`. A second close leaves `closure.toml` byte-identical.
4. Test `commands_keep_change_toml_and_only_pin_writes_pins` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#CHANGE-MANIFEST-UNTOUCHED")]`: `Overlay::new("schema = 1\n\n[[operation]]\nid = \"op-1\"\nclass = \"replace\"\ntarget = \"spec://org.fixture/alpha/common/SESSION#IDLE-TIMEOUT\"\npayload = \"payload/op-1.xml\"\n", &[("op-1.xml", REPLACE_15)])` (unpinned); keep the bytes of `change.toml` and `delta.toml`; run in order `vibe(&["change", "check", ID])`, `vibe(&["change", "apply", ID, "--plan-only"])`, `vibe(&["change", "apply", ID])` (exit 1: unpinned) — after these three `delta.toml` is byte-identical (no command but `pin` writes a pin); then `vibe(&["change", "pin", ID])` exits 0 and `delta.toml` now has a `base` line; `vibe(&["change", "apply", ID])` exits 0; `vibe(&["change", "close", ID])` exits 0; `change.toml` is byte-identical to the start through all of it.
5. Test `close_without_an_id_is_a_usage_error` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#CLOSURE-REPORT")]`: `Overlay::new("schema = 1\n", &[])`; `o.user.vibe().args(["change", "close"]).arg("--path").arg(o.root.path()).output().unwrap().status.code() == Some(2)`; and `vibe(&["--json", "change", "close", ID])` on this change without operations exits 0 with `outcome == "closed"`.
6. In `PROP-080-overlay-operations-and-fold.xml` replace `<CLOSURE-RECORD fact="true" status="spec/done">`, `<CLOSURE-REPORT fact="true" status="spec/done">`, `<REPORTS-PRINTED-EXACTLY fact="true" status="spec/done">`, `<NO-VERDICT fact="true" status="spec/done">`, `<CHANGE-MANIFEST-UNTOUCHED fact="true" status="spec/done">`, `<FRESHNESS-DEFAULT-IS-NOT-FRESH fact="true" status="spec/done">`, `<REFUSAL-CODES fact="true" status="spec/done">` and `<REFUSALS-CITE-THIS-DOCUMENT fact="true" status="spec/done">` with the same text ending in `status="impl/done">`. Run the check, then `cargo test -p vibe-cli --test cli_change_apply --test cli_change_pin --test cli_change_apply_plan --test cli_change_check_freshness` (stay green), `cargo fmt -p vibe-cli` and `cargo clippy -p vibe-cli --all-targets -- -D warnings`.

**Not in this entry.** Archiving or moving a closed change, closing a dialect change (POLY-WRITEBACK-APPLY), an MCP tool, and any status flip of CHANGE-MODEL, CHANGE-MODEL-STORAGE-FORMS, PIN-DIALECT-STORAGE, FOLD-STEPS, FOLD-WRITE-DIALECT or OPERATION-RENAME (their dialect halves belong to POLY-OPENSPEC, POLY-LINK and POLY-WRITEBACK).

Entries that write `crates/vibe-cli/src/cli/change.rs`, `cli/change/write.rs`, `commands/change/mod.rs` or `PROP-080-overlay-operations-and-fold.xml` run one after another.
