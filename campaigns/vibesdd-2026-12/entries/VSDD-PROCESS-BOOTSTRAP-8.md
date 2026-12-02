# VSDD-PROCESS-BOOTSTRAP-8

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Process observation after flow initialization leaves the change, artifact states and installed project unchanged across CLI and MCP.

**Write.** `crates/vibe-mcp/tests/process_scope.rs`, `vibevm/vibespecs/common/PROP-088-authored-processes-gates-and-bootstrap.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-mcp --test process_scope process_scope_after_flow_init_is_observation_only`

**Depends on.** `VSDD-PROCESS-BOOTSTRAP-7`, `VSDD-PROCESS-MCP-1`

**Read first.**
- `crates/vibe-cli/tests/cli_init_from_flow.rs`: init_from_flow_installs_default_and_preserves_scaffold_on_refusal and local flow registry fixture
- `crates/vibe-cli/tests/cli_flow_bootstrap.rs`: flow_bootstrap_reports_plan_collision_and_apply
- `crates/vibe-mcp/tests/tools_oracle.rs`: process_status_matches_cli_report_bytes and dispatch helpers
- `crates/vibe-cli/tests/cli_process_status.rs`: native CHANGE, ID, directory and snapshot helpers
- `crates/vibe-requirements/src/process/tests.rs`: gate_protocol_keeps_presence_and_v1_bytes
- `vibevm/vibespecs/common/PROP-088-authored-processes-gates-and-bootstrap.xml`: PROCESS-SCOPE, INIT-FROM-FLOW, PROCESS-STATUS-MCP
- `vibevm/vibespecs/common/PROP-084-process-status.xml`: built-in report, PROCESS-STEP-EXECUTION and PROCESS-TEMPLATE-LAYERS

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-088#PROCESS-SCOPE`. Status: `PROP-088#PROCESS-SCOPE` becomes impl/done in this entry.

**Decisions already made.**
- Acceptance only. New independent MCP integration test; reuse the two landed fixture patterns with a temporary local registry, isolated settings and freshly built CLI. No production changes, new command, tool or report field. Baseline lines: process_scope.rs 0, PROP-088 40. Patch ≤500 lines; keep src files under 600 lines; cargo fmt and clippy -D warnings. Scope the test file and annotate the test with `#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-088#PROCESS-SCOPE")]`. Lead regenerates specmap.json.

**Tests and steps.**
1. Install the same org.demo/starter fixture via real offline `init --from-flow` using `--group org.fixture` and project name alpha, a starter.txt target and default desk. In the registered desk.toml use:
```toml
schema=1
name="desk"
[[artifact]]
id="intent"
patterns=["intent.md"]
[[gate]]
id="review"
kind="review-recorded"
pattern="review.md"
```
Add the representative native change.toml and intent.md under its ordinary native change directory. Snapshot the whole project (directories, file names and bytes including manifest, lock, installed slot, starter and change). Repeat standalone bootstrap on the existing starter: one target-exists refusal and an identical snapshot.
2. Call CLI status and MCP process_status on that native id. Assert byte-identical /2 content (including final LF), same change/directory, intent done, no missing prerequisites, review unsatisfied and unchanged snapshot including absence of a run record. Do not interpret or execute process instructions. On a separate ordinary native fixture with no selector assert /1, four unchanged built-in artifacts and no gates by default. Check declared tool/CLI surfaces do not add step execution or template composition.
3. Require both predecessor checks and the established gate matrix, selection identity and built-in byte oracles to pass before promotion. Inspect the accepted milestone diff for changes to delta/fold/pin semantics, tombstones, change identity, install selection and open PROP-084 step/template facts: none are in scope. Change only PROCESS-SCOPE’s opening status from `spec/done` to `impl/done` after the join test and those checks. Leave all normative prose and other statuses untouched.

**Not in this entry.** New process behavior or implicit promotion of other facts.

Entries that write crates/vibe-mcp/tests/process_scope.rs run one after another. Entries that write vibevm/vibespecs/common/PROP-088-authored-processes-gates-and-bootstrap.xml run one after another.
