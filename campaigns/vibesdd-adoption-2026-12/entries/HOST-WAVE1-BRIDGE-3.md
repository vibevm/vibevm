# HOST-WAVE1-BRIDGE-3

Planned at commit `04a7a88ee48c460d3547cbfea075ed0f06b4e653`.

**Outcome.** A prebuilt witness exercises real control and relocation transitions and replays a pinned fold against an explicit disposable target.

**Write.** `crates/vibe-cli/tests/wave1_host_pilot.rs`, `crates/vibe-cli/tests/wave1_host_pilot/replay.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test wave1_host_pilot host_zero_bypass_witness -- --exact && bash tools/cargo-test-ran.sh -p vibe-cli --test wave1_host_pilot replay_uses_explicit_subject -- --exact`

**Depends on.** HOST-WAVE1-BRIDGE-2, WF-PORTABLE-STORE, WF-FRONTIER-ENGINE

**Read first.** Accepted BRIDGE-2 receipt, M1 decision and relocation arguments; native `change review --against`, fold plan, `vibesdd-build/references/` typed observation contract; BRIDGE-4 typed diff check.

**Spec.** <spec://org.vibevm.core/vibevm/common/PROP-094#HOST-BRIDGE-MIXED>. Status unchanged.

**Decisions already made.** ≤210 control/move tests, ≤220 replay helper/negative, ≤70 entrypoints/edges. Author *all* Rust witnesses here, including the final `host_pilot_receipt_replays` entrypoint before host fold or final specmap. Rust ≤600 lines, scope/verifies edges, fmt/Clippy `-D warnings`. Never compile a new test in a historical target checkout.

**Tests and steps.**
1. From BRIDGE-2's `base_revision` (not enrolled state), exercise three isolated consumers. Verify legacy precondition; under strict routine and architecture pause, under default routine records AutoRoutine and architectural enrollment/publication pause, under yolo record AutoYolo. Invalid ACK never passes. Use actual CLI, isolated test-owner channel for required confirmations; verify known effect/base/step and detached receipt; separately verify real host receipt bindings rather than substituting three fixture receipts for it. Actually preview/move a clean session private → shared → private, verify locator, future writes and retained published history, no false retraction.
2. Implement reusable replay function taking explicit target root/revision, retained change, independent runner/CLI identities and expected receipt. Build runner once at an identified clean implementation revision; invoke its underlying witness directly for the supplied disposable project, never shell out recursively to the receipt test or use the real host as scratch. Check native plan-only writability/freshness, collect `change review ID --against OID` operation `unified_diff`, fold in disposable copy and independently compute full-file Git diff and SHA-256 before/after. Assert all siblings, historical hosts and URI identities survive; add an unreviewed baseline edit only in a copy and require paths in `WF-WRITE-AREA-VIOLATION`. No test-generated host diff or untracked file is published.
3. `replay_uses_explicit_subject` exercises the replay with a synthetic retained change and two distinct revisions (target lacks runner), including wrong target/hash/receipt refusal and no real-host mutation. `host_zero_bypass_witness` accepts explicit subject/fixture and returns observed named case output; for the real change capture clean revision/run ID, exact mapped crate and symbol, outcome and tool digest. `host_pilot_receipt_replays` calls this common witness directly, requires actual retained change, closure and final evidence at BRIDGE-6, rejects missing/stale evidence. Until that atom, exercise its parser and replay core with fixtures and do not claim a real pilot or flip status. Provide fixture mode for ordinary automated suites; `WAVE1_REQUIRE_REAL_RECEIPT=1` must fail closed if its inputs are absent.
