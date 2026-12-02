# VSDD-PROCESS-BOOTSTRAP-6

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** The flow bootstrap command emits one ordered plan, application or collision report with the specified exit code.

**Write.** `crates/vibe-cli/src/cli.rs`, `crates/vibe-cli/src/cli/command.rs`, `crates/vibe-cli/src/cli/flow.rs`, `crates/vibe-cli/src/commands/mod.rs`, `crates/vibe-cli/src/commands/flow.rs`, `crates/vibe-cli/src/main.rs`, `crates/vibe-cli/src/composition.rs`, `crates/vibe-cli/src/command_progress.rs`, `crates/vibe-cli/src/command_progress/inventory.rs`, `crates/vibe-cli/tests/cli_flow_bootstrap.rs`, `vibevm/vibespecs/common/PROP-088-authored-processes-gates-and-bootstrap.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test cli_flow_bootstrap flow_bootstrap_reports_plan_collision_and_apply`

**Depends on.** `VSDD-PROCESS-BOOTSTRAP-5`, `VSDD-FOUNDATION-PREP`

**Read first.**
- `crates/vibe-cli/src/cli/command.rs`: Command::Process tuple variant
- `crates/vibe-cli/src/cli/process.rs`: nested status args pattern
- `crates/vibe-cli/src/main.rs`: Command::Change optional early exit
- `crates/vibe-cli/src/composition.rs`: project_preview / needs_global_registry
- `crates/vibe-cli/src/command_progress.rs`: policy match
- `crates/vibe-cli/src/command_progress/inventory.rs`: TOP_LEVEL_COMMANDS after PREP
- `crates/vibe-workspace/src/bootstrap.rs`: preview, apply, BootstrapReport
- `vibevm/vibespecs/common/PROP-088-authored-processes-gates-and-bootstrap.xml`: FLOW-BOOTSTRAP-REPORT

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-088#FLOW-BOOTSTRAP-COMMAND`, `spec://org.vibevm.core/vibevm/common/PROP-088#FLOW-BOOTSTRAP-REPORT`. Status: `PROP-088#FLOW-BOOTSTRAP-COMMAND`, `PROP-088#FLOW-BOOTSTRAP-REPORT` become impl/done in this entry.

**Decisions already made.**
- New `Command::Flow(FlowArgs)` and `FlowCommand::Bootstrap(BootstrapArgs)`; BootstrapArgs {package:String,plan_only:bool,path:PathBuf} positional coordinate, --plan-only, --path default `.`; --json inherited (no duplicate). CLI `commands::flow::run(ctx:&Context,args:FlowArgs)->anyhow::Result<Option<u8>>`; use main’s Command::Change early exit pattern for already-rendered collision, no extra error document or stderr.
- Baseline wc -l (0 = new): cli.rs=436, command.rs=414, flow.rs=0, mod.rs=127, flow.rs=0, main.rs=542, composition.rs=450, command_progress.rs=600, inventory.rs=0, cli_flow_bootstrap.rs=0, PROP-088-authored-processes-gates-and-bootstrap.xml=40. Keep every src file <600 lines and this patch ≤500 changed lines. New Rust files: first item `specmark::scope!` for the first URI above; public functions `#[specmark::spec(implements = URI)]`; tests `#[specmark::verifies(URI)]`, using literal URIs. Compiled docs for public lib.rs items/public traits, no production unwrap/expect, cargo fmt, clippy -D warnings. Lead regenerates specmap.json.

**Tests and steps.**
1. Declare/re-export CLI module in cli.rs and command module in commands/mod.rs. Register flow in command inventory sorted; FastMetadata policy on flow to suppress synthetic progress documents, include bootstrap preview in project_preview so startup has no side effects; no global registry needed. Link exact command variant in main.rs. Never invoke install during bootstrap.
2. Use discover_selected, call workspace preview/apply. Text plan/apply stdout: `{state} {target}` lines then `flow-bootstrap: package={package} outcome={outcome} files={count}`. Text collision emits one stderr `target-exists: {targets}` joined comma-space, no stdout; JSON plan/apply/refused emit one object stdout with code last only on refused, no stderr for clean collisions. For BootstrapCollisionResidual preserve that refused JSON object and give only the separate residual-path diagnostic on stderr (do not repeat target-exists there); in text include residuals on the one collision diagnostic. Other errors one stderr diagnostic, no stdout even in JSON: use explicit status return after writing that diagnostic rather than global JSON error handler. Plan with collisions exits 0; refused exits 1.
3. Add `flow_bootstrap_reports_plan_collision_and_apply` with the following fixture and assertions:
```text
flow bootstrap org.demo/starter --plan-only --json
flow bootstrap org.demo/starter --json
```
Use UserScratch and freshly built env!("CARGO_BIN_EXE_vibe"). Install flow fixture with two declared targets x and y, seed x with old bytes and `[project].process="keep"` in the consumer before either command. Capture vibe.toml bytes: assert unchanged after plan, refusal and success. Compare plan states [exists,create], no code; apply refused states same, target-exists once, exit 1, no y. Remove x then apply: [create,create], exit 0. Check text summary and errors; a missing package and missing source give no JSON document.
Exercise rendering of an injected late I/O error with actual residual paths via `flow_bootstrap_renders_late_residuals`, a cfg(test) command-adapter unit test, including no JSON stdout and one stderr diagnostic, and a late collision with residuals. Do not introduce a production environment fault switch. Before promotion run `bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe flow_bootstrap_renders_late_residuals` and require native runs of the BOOTSTRAP-4/5 named checks and this real CLI check on Linux, macOS and Windows. Require uncontended success on all three, preflight collisions with zero mutation, POSIX late residuals versus guarded Windows cleanup and unchanged manifest bytes. Mark CLI dispatch/test with explicit implements/verifies edges to COMMAND and REPORT.
4. On exactly these opening fact tags change `status="spec/done"` to `status="impl/done"`: `PROP-088#FLOW-BOOTSTRAP-COMMAND`, `PROP-088#FLOW-BOOTSTRAP-REPORT`. Do not edit their prose.

**Not in this entry.** Init --from-flow or changing the behavior of another command.

Entries that write crates/vibe-cli/src/cli.rs run one after another. Entries that write crates/vibe-cli/src/cli/command.rs run one after another. Entries that write crates/vibe-cli/src/cli/flow.rs run one after another. Entries that write crates/vibe-cli/src/commands/mod.rs run one after another. Entries that write crates/vibe-cli/src/commands/flow.rs run one after another. Entries that write crates/vibe-cli/src/main.rs run one after another. Entries that write crates/vibe-cli/src/composition.rs run one after another. Entries that write crates/vibe-cli/src/command_progress.rs run one after another. Entries that write crates/vibe-cli/src/command_progress/inventory.rs run one after another. Entries that write crates/vibe-cli/tests/cli_flow_bootstrap.rs run one after another. Entries that write vibevm/vibespecs/common/PROP-088-authored-processes-gates-and-bootstrap.xml run one after another.
