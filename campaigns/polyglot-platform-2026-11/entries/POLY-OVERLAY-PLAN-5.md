# POLY-OVERLAY-PLAN-5

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe change apply <id> --plan-only [--allow-unpinned] [--path <project>]` prints the fold plan (`vibe-fold-plan/1` alone on stdout under `--json`, one header line and one line per operation otherwise), writes nothing, and exits 0 when no operation is refused and 1 when one is.

**Write.** `crates/vibe-cli/src/cli/change.rs`, `crates/vibe-cli/src/cli/change/write.rs`, `crates/vibe-cli/src/commands/change/mod.rs`, `crates/vibe-cli/src/commands/change/apply.rs`, `crates/vibe-cli/tests/cli_change_apply_plan.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test cli_change_apply_plan`

**Depends on.** POLY-OVERLAY-PLAN-4, POLY-OVERLAY-PINS-3

**Read first.**
- `crates/vibe-cli/src/commands/change/pin.rs` (from POLY-OVERLAY-PINS-3: resolving the node, reading model and documents, printing the document with `println!("{}", serde_json::to_string_pretty(&report)?)`, the text output style)
- `crates/vibe-cli/src/cli/change.rs`, `crates/vibe-cli/src/cli/change/write.rs`, `crates/vibe-cli/src/commands/change/mod.rs` (the `Pin` variant, `ChangePinArgs` and the dispatcher arm `ChangeSubcommand::Pin(args) => pin::run(ctx, args).map(|()| None),` added by POLY-OVERLAY-PINS-3; the dispatcher `pub(crate) fn run(ctx, args) -> anyhow::Result<Option<u8>>`, whose `Some(code)` is the exit code `main.rs` returns, and the private `fn check`, which returns `Ok(Some(crate::exit_code::GENERAL))` after printing a document that did not pass)
- `crates/vibe-requirements/src/change/fold/plan.rs` and `fold/report.rs` (from POLY-OVERLAY-PLAN-1..4: `plan_fold`, `FoldEvaluation`, `FoldPlan::refused`, `PlannedOperation`, `WouldDrop`)
- `crates/vibe-cli/tests/overlay_support/mod.rs` (from POLY-OVERLAY-PINS-3: `Overlay`, `ID`, `ADDR`, `REPLACE_15`)

**Spec.** spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-COMMAND (the `--plan-only` half), spec://org.vibevm.core/vibevm/common/PROP-080#REPORTS-PRINTED-EXACTLY. No status changes in this entry: FOLD-COMMAND becomes impl/done in POLY-OVERLAY-APPLY-2 and REPORTS-PRINTED-EXACTLY in POLY-OVERLAY-CLOSE-3.

**Decisions already made.**
- Args in `write.rs`:
```
/// Arguments of `vibe change apply`.
#[derive(Debug, clap::Args)]
pub struct ChangeApplyArgs {
    /// The change id.
    pub id: String,
    /// Check every operation and print the plan; write nothing.
    #[arg(long, required = true)]
    pub plan_only: bool,
    /// Let an operation without a pin pass the freshness gate.
    #[arg(long)]
    pub allow_unpinned: bool,
    /// Project root; defaults to the current directory.
    #[arg(long, default_value = ".")]
    pub path: PathBuf,
}
```
  `required = true` keeps `vibe change apply` without `--plan-only` a usage error (exit 2) until POLY-OVERLAY-APPLY-2 removes exactly that attribute. Variant in `ChangeSubcommand`: `/// Fold a change into its documents; --plan-only prints the plan and writes nothing.` `Apply(ChangeApplyArgs),`. Dispatcher: `mod apply;` and `ChangeSubcommand::Apply(args) => apply::run(ctx, args),` (no `.map`: `apply::run` already returns `anyhow::Result<Option<u8>>`).
- `apply.rs`: line 1 `//! \`vibe change apply\`: fold a change into its documents.`, line 2 `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-COMMAND");`. `#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-COMMAND")] pub(super) fn run(ctx: &crate::output::Context, args: crate::cli::ChangeApplyArgs) -> anyhow::Result<Option<u8>>`: resolve the node exactly as `pin.rs` does; `read_change_model` and `read_documents` with `?` (a delta that cannot be read is an error: exit 1 through the ordinary error path); `let evaluation = plan_fold(&model, &docs, args.allow_unpinned);`; print the plan; then return `Ok(Some(crate::exit_code::GENERAL))` when `evaluation.plan.refused()` and `Ok(None)` otherwise. A refused plan is not an error: the document is printed and the exit code is 1, with no error message (PROP-080 REPORTS-PRINTED-EXACTLY: a refusal still prints the document and sets the exit code). Never `bail!` after printing.
- Printing: under `ctx.is_json()` `println!("{}", serde_json::to_string_pretty(&evaluation.plan)?);` — the document alone on stdout (do not use `ctx.emit_json`: it stamps `invoked_by` and `unattended` members onto the document when `VIBE_INVOKED_BY` or `VIBE_UNATTENDED` is set). Otherwise, each line ending in `\n`: header `change <id>: freshness <word>, <n> operation(s)`; per operation in fold order `  <id> <class> <target> <outcome>` followed by ` <code>` when the code is not null; per `would_drop` entry `  would drop <missing joined with ", "> from <target>`. Outcome words are the wire words (`apply`, `already-applied`, `refused`).
- Nothing is written in this entry, whatever the flags.
- No `unwrap`/`expect` in `apply.rs`. New files stay under 600 lines; `cli/change.rs` grows by 2 lines, `write.rs` by about 15, `commands/change/mod.rs` by 2 (`wc -l`). clippy `-D warnings`.

**Tests and steps.**
1. Add `ChangeApplyArgs`, the variant, the arm and `apply.rs`.
2. Create `cli_change_apply_plan.rs` with `mod overlay_support;`, `use overlay_support::*;` and a helper `fn replace_delta(base: &str) -> String` = `format!("schema = 1\n\n[[operation]]\nid = \"op-1\"\nclass = \"replace\"\ntarget = \"spec://org.fixture/alpha/common/SESSION#IDLE-TIMEOUT\"\nbase = \"{base}\"\npayload = \"payload/op-1.xml\"\n")`.
3. Test `plan_only_prints_the_plan_and_writes_nothing` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-COMMAND")]`: build `Overlay::new(&replace_delta(&d), &[("op-1.xml", REPLACE_15)])` where `d` is the `IDLE-TIMEOUT` digest of `SESSION`, computed before building with a test helper `fn session_digest(id: &str) -> String` (parse `SESSION` with `vibe_specdoc::from_xml`, find the section with that id at any depth, `vibe_specdoc::unit_digest`); take `snapshot()`; `vibe(&["--json", "change", "apply", ID, "--plan-only"])` exits 0; stdout parses as one JSON value with `protocol == "vibe-fold-plan/1"`, `freshness == "fresh"`, `operations[0]["outcome"] == "apply"`, `operations[0]["planned"]` equal to `unit_digest` of the `IDLE-TIMEOUT` section of `vibe_specdoc::from_xml(REPLACE_15)`, `would_drop == []`; `snapshot()` is unchanged.
4. Test `plan_only_reports_a_lost_update_and_exits_one` (same edge): `replace_delta(&format!("sha256:{}", "a".repeat(64)))`; `--json` run exits with code 1, stdout is one JSON value whose `operations[0]` has `outcome == "refused"`, `code == "stale-base"`, `base` the `a` digest and `current == o.digest("IDLE-TIMEOUT")`, and `diagnostics[0]["code"] == "stale-base"`; the run without `--json` exits 1 and its stdout contains the line `  op-1 replace spec://org.fixture/alpha/common/SESSION#IDLE-TIMEOUT refused stale-base`; `snapshot()` is unchanged.
5. Test `unpinned_operations_need_allow_unpinned` (same edge): delta `"schema = 1\n\n[[operation]]\nid = \"op-1\"\nclass = \"remove\"\ntarget = \"spec://org.fixture/alpha/common/SESSION#LEGACY-GRACE\"\n"`; `--json change apply ID --plan-only` exits 1 with `operations[0]["code"] == "unpinned-base"`; adding `--allow-unpinned` exits 0 with `operations[0]["outcome"] == "apply"`. Neither run changes `snapshot()`.
6. Run the check, `cargo fmt -p vibe-cli` and `cargo clippy -p vibe-cli --all-targets -- -D warnings`.

**Not in this entry.** Writing documents (POLY-OVERLAY-APPLY-1 and -2), dialect changes, an MCP tool, and any test of `vibe change apply` without `--plan-only` (it is a usage error only until POLY-OVERLAY-APPLY-2).

Entries that write `crates/vibe-cli/src/cli/change.rs`, `cli/change/write.rs` or `commands/change/mod.rs` run one after another.
