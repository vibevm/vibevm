# VSDD-PROCESS-GATES-4

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Process status appends gate observations only for declared gates or an explicit request for protocol two.

**Write.** `crates/vibe-requirements/src/process.rs`, `crates/vibe-requirements/src/process/tests.rs`, `crates/vibe-cli/src/commands/process.rs`, `vibevm/vibespecs/common/PROP-088-authored-processes-gates-and-bootstrap.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-requirements --lib gate_protocol_keeps_presence_and_v1_bytes`

**Depends on.** `VSDD-PROCESS-GATES-2`, `VSDD-PROCESS-GATES-3`

**Read first.**
- `crates/vibe-requirements/src/process.rs`: ProcessStatus, process_status, render_text
- `crates/vibe-requirements/src/process/tests.rs`: all two-argument process_status call sites
- `crates/vibe-requirements/src/process/gate_files.rs`: file_gate
- `crates/vibe-requirements/src/process/native_gates.rs`: native_gate
- `crates/vibe-cli/src/commands/process.rs`: CLI baseline call
- `vibevm/vibespecs/common/PROP-088-authored-processes-gates-and-bootstrap.xml`: PROCESS-STATUS-PROTOCOL and PROCESS-STATUS-TEXT

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-088#GATES-DO-NOT-CHANGE-STATE`, `spec://org.vibevm.core/vibevm/common/PROP-088#GATE-KINDS`, `spec://org.vibevm.core/vibevm/common/PROP-088#GATE-OBSERVATION`, `spec://org.vibevm.core/vibevm/common/PROP-088#GATES-ARE-READ-ONLY`. Status: `PROP-088#GATES-DO-NOT-CHANGE-STATE`, `PROP-088#GATE-KINDS`, `PROP-088#GATE-OBSERVATION`, `PROP-088#GATES-ARE-READ-ONLY` become impl/done in this entry.

**Decisions already made.**
- Change process_status to `(project:&Path,change:&str,with_gates:bool)->Result<ProcessStatus,ProcessError>`; migrate existing callers to false. ProcessStatus.gates: Option<Vec<GateObservation>> after artifacts, serde skip_serializing_if Option::is_none. For built-ins set None unless flag is true, in which case Some(vec![]). Protocol const for /1 unchanged; add PROCESS_STATUS_PROTOCOL_V2.
- Baseline wc -l (0 = new): process.rs=444, tests.rs=259, process.rs=31, PROP-088-authored-processes-gates-and-bootstrap.xml=40. Keep every src file <600 lines and this patch ≤500 changed lines. New Rust files: first item `specmark::scope!` for the first URI above; public functions `#[specmark::spec(implements = URI)]`; tests `#[specmark::verifies(URI)]`, using literal URIs. Compiled docs for public lib.rs items/public traits, no production unwrap/expect, cargo fmt, clippy -D warnings. Lead regenerates specmap.json.

**Tests and steps.**
1. Hold the selected workspace instead of moving selected.selected_root; retain parsed native manifest through evidence collection. Replace ambient `fs::read_to_string(dir.join(CHANGE_MANIFEST))` with UTF-8 bytes from the held project/change directory; do not trust a candidate name or follow a replaced component between selection and gate reads. Remove the two staged dead_code attributes on the gate_files and native_gates module declarations and run non-test `cargo clippy -p vibe-requirements --lib -- -D warnings`. Compute all artifacts once. Iterate selected gate declarations in definition order only after states finalized, dispatch by GateKind, append one observation per row, propagate error before rendering anything. Zero gates + no flag must avoid evidence reads.
2. render_text preserves artifact lines, appends `{id} {status}\n` per observation; no synthetic verdict. Bind existing CLI call to false here for compilation.
3. Add `gate_protocol_keeps_presence_and_v1_bytes` with the following fixture and assertions:
```toml
[[gate]]
id="why"
kind="no-open-questions"
[[gate]]
id="body"
kind="non-empty-artifact"
artifact="note"
[[gate]]
id="proof"
kind="review-recorded"
pattern="review.md"
```
Use native authored desk: note matches heading-only note.md, an absent `base` is ready, an absent `next` needs base, and review.md exists. Compare all artifact rows with the same definition without gates. Expect /2 in why/body/proof order; body unsatisfied while note remains done with empty missing; proof satisfied while next remains waiting with missing [base]. Assert final text `proof satisfied`. Compare original fixture /1 byte string with unchanged bytes; true requests /2 with empty gates on same builtin. Add malformed unused delta: builtin with flag remains successful. Snapshot tree before/after.
4. On exactly these opening fact tags change `status="spec/done"` to `status="impl/done"`: `PROP-088#GATES-DO-NOT-CHANGE-STATE`, `PROP-088#GATE-KINDS`, `PROP-088#GATE-OBSERVATION`, `PROP-088#GATES-ARE-READ-ONLY`. Do not edit their prose.

**Not in this entry.** Parsing the CLI flag or MCP input.

Entries that write crates/vibe-requirements/src/process.rs run one after another. Entries that write crates/vibe-requirements/src/process/tests.rs run one after another. Entries that write crates/vibe-cli/src/commands/process.rs run one after another. Entries that write vibevm/vibespecs/common/PROP-088-authored-processes-gates-and-bootstrap.xml run one after another.
