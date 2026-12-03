# WF-CORE-MODEL-1

Planned at commit `04a7a88ee48c460d3547cbfea075ed0f06b4e653`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Adapters can serialize a transport-neutral step and reject every undeclared workflow token.

**Write.** `Cargo.toml`, `Cargo.lock`, `conform.toml`, `crates/vibe-workflow/Cargo.toml`, `crates/vibe-workflow/src/lib.rs`, `crates/vibe-workflow/src/model.rs`, `crates/vibe-workflow/src/error.rs`, `crates/vibe-workflow/src/prompt.rs`, `crates/vibe-workflow/tests/model.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-workflow --test model closed_workflow_tokens_and_prompt -- --exact && cargo xtask conform check`

**Depends on.** none

**Read first.** `Cargo.toml` (members, default-members, workspace.dependencies), `conform.toml` (rust.gated), `crates/vibe-requirements/Cargo.toml` (package inheritance), `vibevm/vibespecs/common/PROP-093-workflow-driver-and-control-levels.xml` (engine, control, frontier, commands).

**Spec.** <spec://org.vibevm.core/vibevm/common/PROP-093#WF-CRATE-LAYERING>.

**Decisions already made.**
- Target ≤500 changed authored lines; maximum 600 lines per Rust file. Use `specmark::scope!` and `#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-CRATE-LAYERING")]` with the exact Spec URI, doctests on public items in `src/lib.rs`, no `.unwrap()` or `.expect()` in domain code, `cargo fmt`, clippy `-D warnings`, zero new conform findings. Lead regenerates `specmap.json`.
- Baseline counts: Cargo.toml 363, Cargo.lock 8606 (generated), conform.toml 269; all crate files new (0). Keep lib.rs a documented module facade. No adapter, agentic Intent or installed consumer stack in this library.
- Public model enums derive Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize; Rust variants are PascalCase of the following exclusive wire tokens (Dce/Dse/Dte). Defaults only: YoloArchGuard, Advisory, Private. `WorkflowErrorCode` strips the `WF-` prefix in Rust; implement `as_str(self) -> &'static str`, serde and `Display` with exact uppercase codes; keep that wire token separate from `WorkflowRefusal { code, details }`. Closed safe details: `None` or `OutsideWriteArea { paths: Vec<String> }` (sorted, unique consumer-relative paths only). Use thiserror Display with reason, `violates REQ spec://org.vibevm.core/vibevm/common/PROP-093#WF-CLI-SURFACE ; fix:`, and an actionable remedy. No raw proofs, private file bytes, absolute paths or underlying OS errors in portable diagnostics. Convert a code to an empty-detail refusal at scalar helpers; store, frontier and adapters propagate details intact.
```text
ControlLevel strict yolo-arch-guard yolo
GateClass routine architectural
AutoControlMode advisory enforce-ratchet
StepOutcome issue-prompt repair-needed awaiting-owner halted-repeat completed
StorageKind private shared custom
WorkflowTrack bridge upgrade deslop import adopt
ApprovalProvenance human-confirmed auto-routine auto-yolo
CandidateDisposition essential-contract merge-duplicate demote-to-design retire-zombie tautology-drop drift-conflict defer-unchanged
OptimizationPass dce dse dte
SpecSmellKind implementation-leakage tautology-fluff norm-duplication zombie-spec context-obesity rubber-stamp-edge hollow-verification
WorkflowErrorCode WF-SESSION-NOT-FOUND WF-INVALID-STATE WF-STALE-PREDECESSOR WF-STALE-APPROVAL WF-APPROVAL-REQUIRED WF-UNSAFE-PATH WF-SECRET-DETECTED WF-CONCURRENT-ADVANCE WF-WRITE-AREA-VIOLATION WF-REPEAT-HALT WF-SKEPTIC-REQUIRED WF-BEHAVIORAL-WITNESS-MISSING WF-RATCHET-REGRESSION WF-UNSUPPORTED-TRACK WF-PREREQUISITE-MISSING WF-MISSING-SELECTION WF-PROMPT-NOT-FOUND
```

**Tests and steps.**
1. Register `"crates/vibe-workflow",` after vibe-requirements in both root arrays, `vibe-workflow = { path = "crates/vibe-workflow", version = "1.0.14" }` in workspace.dependencies, and `"vibe-workflow",` in rust.gated, each unless that exact line is already there. Inherit package keys from vibe-requirements, set name `vibe-workflow`, description `Transport-neutral workflow driver`. Use workspace dependencies serde, serde_json, toml, sha2, thiserror, specmark, vibe-core, vibe-safefs, vibe-workspace, vibe-requirements, vibe-trace, vibe-dialect; dev dependency tempfile. Add `progress-core` as a direct normal dependency: all tracks validate PROP-043 facts through `FactStatus::parse`, `ArtifactRequirements::parse_csv` and `progress_core::terminal::resolve_terminal`, not a workflow-local parser. Retain generated Cargo.lock changes only. Never import vibe-cli or vibe-mcp.
2. Export `pub mod model; pub mod error; pub mod prompt;` in lib.rs. In prompt.rs define `StepPrompt` with String fields session_id, step_id, title, body; `predecessor_step_id: Option<String>` omitted when None; read_files, write_area, expected_evidence each Vec<String>; gate_class: GateClass. Derive Clone, Debug, Eq, PartialEq, Serialize, Deserialize; deny unknown prompt fields.
3. In `closed_workflow_tokens_and_prompt` round-trip each literal token above and this prompt; mutate each enum token to `planned` and assert deserialization fails. Parse root and crate TOML and assert the path independently in `workspace.members`, `workspace.default-members`, the expected path/version under `workspace.dependencies.vibe-workflow`, and name in `conform.toml` `rust.gated`. For every normal dependency (including target-specific and inherited dependencies), resolve its `package` rename if any, otherwise its key; assert the manifest declares `progress-core` as an allowed direct normal dependency and reject effective `vibe-cli`, `vibe-mcp` or any non-allowlisted project package. Exercise the same allowlist predicate on all three names: accept `progress-core`, reject each adapter. Assert the raw code round-trips unchanged while formatted refusal includes the violation, URI and fix. Run `cargo xtask conform check`; no total workspace counts.
```json
{"session_id":"s1","step_id":"s1-1","title":"Inspect","body":"Read the manifest.","read_files":["vibe.toml"],"write_area":[],"expected_evidence":["manifest"],"gate_class":"routine"}
```

**Not in this entry.** Dispatch, transitions, persistence and the layering status flip: the full layering proof belongs to the M4 MCP completion entry.

Entries that write Cargo.toml run one after another. Entries that write Cargo.lock run one after another. Entries that write conform.toml run one after another. Entries that write crates/vibe-workflow/Cargo.toml run one after another. Entries that write crates/vibe-workflow/src/lib.rs run one after another.
