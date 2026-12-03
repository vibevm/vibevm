# VIBESDD-1015-PACK-3

Planned at commit `04a7a88ee48c460d3547cbfea075ed0f06b4e653`.

**Outcome.** The sealed flow lets loaderless clients dispatch supported recipes and refuses missing verbs or tracks before creating state.

**Write.** `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.15/README.md`, `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.15/bootstrap/workflow-driver.sh`, `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.15/bootstrap/workflow-driver.md`, `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.15/skills/vibe-workflow-driver/SKILL.md`, `crates/vibe-cli/tests/wave1_bootstrap.rs`, `vibevm/vibespecs/common/PROP-094-host-adoption-neon-and-accelerators.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test wave1_bootstrap capability_checked_bootstrap -- --exact`

**Depends on.** VIBESDD-1015-PACK-2, WF-DIAGNOSE-CLI, NEON-WORKING-RULES-2

**Read first.** PACK-2’s installed six skill declarations; `WF-DIAGNOSE-CLI-3` wire arguments, `crates/vibe-cli/tests/workflow_cli.rs` and `tools/cargo-test-ran.sh`. `bootstrap/` is raw in mixed and XML slots; the root README is convertible.

**Spec.** <spec://org.vibevm.core/vibevm/common/PROP-094#VIBESDD-1015-SURFACE>. Status: VIBESDD-1015-SURFACE becomes impl/done in this entry.

**Decisions already made.** Up to 500 authored lines; Rust files ≤600, scope and verifies edges, fmt and Clippy `-D warnings`. The helper is an operator-invoked script, not a second engine or an auto-installed loader. No package writes after this atom.

**Tests and steps.**
1. From each PACK-2 fixture follow the installed README (native extension) to the raw `bootstrap/workflow-driver.md`. From consumer cwd invoke `bash vibevm/vibedeps/org.vibevm.world.vibesdd/1.0.15/bootstrap/workflow-driver.sh bridge bridge-first`. Document a shell-free equivalent using the CLI and the `session_id` in its JSON for Cursor, Antigravity and Claude Desktop. Include self-contained dispatch instructions in projected SKILL.md; use `vibe skill install` only for supported loaders and report skips/drift/unresolved references.
2. Helper accepts exactly one of the five track names plus a nonempty stable creation key. Resolve `VIBE_BIN` (default `vibe`); probe `workflow start|status|next|decide|diagnose --help` independently before start. Missing verb: nonzero `Unsupported workflow verb: VERB; use a capable binary.` Run read-only diagnose; perform exactly one real `start` (the engine's unsupported-track preflight refuses before allocation). Preserve `WF-UNSUPPORTED-TRACK`, requested track and required capability. After start only read status and next, display prompt/sheet, never ACK, submit a decision or loop. Copyable POSIX instructions after capability checks:
```sh
vibe workflow diagnose || exit 1
START=$(vibe --json workflow start --track bridge --creation-key bridge-first) || exit 1
SESSION=$(printf '%s\n' "$START" | python3 -c 'import json,sys; print(json.load(sys.stdin)["session_id"])') || exit 1
vibe workflow status --session "$SESSION"
vibe workflow next --session "$SESSION"
```
Operator only: at `awaiting-owner`, read `STEP`, issued `GEN` and `DIGEST` from the decision sheet/current issuance; `PROOF` is the actual independent signature file. For an issued evidence prompt, `ACK_STEP`, `ACK_GEN` and `EVIDENCE` are its step, original issued generation and exact retained evidence file. Do not ACK a pause. Show the literal commands:
```sh
vibe workflow decide --session "$SESSION" --step "$STEP" --issued-generation "$GEN" --actor human --confirm-digest "$DIGEST" --proof "$PROOF"
vibe workflow next --session "$SESSION" --ack "$ACK_STEP" --issued-generation "$ACK_GEN" --evidence "$EVIDENCE"
```
On lost ACK output retry the last line unchanged, including identical evidence bytes; there is no request-ID flag. Read-only next fetches the committed prompt.
3. Real executable gate: build stock from the fixed planning OID (verify stock 1.0.14), Wave 1 from the identified M1/M2 implementation revision, with separate target dirs; record source OID and binary digest, no lookup by PATH/cache. Use the same sealed helper, fresh compatible consumer and private store per cell. Stock: all five refuse missing `start` with zero new state. Wave 1: bridge succeeds exactly once, `upgrade/deslop/import/adopt` each refuse unsupported track with identical before/after session tree. Recording doubles may test command counts/JSON errors; never select the expected result from what dispatch did. At Wave 3 close the Lead additionally runs this target's `full_engine_dispatches_all_five` exact test on the independently built full engine: five actual successful committed tracks in their corresponding fixtures, no package changes. Select the historical Wave-1 binary by accepted source OID on later replays; never treat a double as a release witness or claim the later result at M2. Keep the full-engine test explicitly ignored in ordinary Wave-1 suites and mandatory at Wave 3 close via `bash tools/cargo-test-ran.sh -p vibe-cli --test wave1_bootstrap full_engine_dispatches_all_five -- --exact --ignored` with independently identified full runtime.
4. Check the PACK-2 closure again after adding these files, both installed loaderless pages/commands and skill-local references; verify legacy source and recorded bytes at the planning OID. Flip only `VIBESDD-1015-SURFACE` from `spec/done` to `impl/done`, preserving `requires="specification,verification"` byte-for-byte per `PROP-043#TERMINAL-FOLD-LAW`, then record the package’s immutable identity at enrollment. Lead owns specmap.

Entries that write vibevm/vibespecs/common/PROP-094-host-adoption-neon-and-accelerators.xml run one after another.
