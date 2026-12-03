# WF-PORTABLE-STORE-4

Planned at commit `04a7a88ee48c460d3547cbfea075ed0f06b4e653`. Locate implementation anchors by item name.

**Outcome.** A relocation switches one authoritative locator without changing the outstanding step.

**Write.** `crates/vibe-workflow/src/state.rs`, `crates/vibe-workflow/src/relocation.rs`, `crates/vibe-workflow/src/lib.rs`, `crates/vibe-workflow/src/relocation/tests.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-workflow --lib relocation::tests::move_has_one_authority -- --exact`

**Depends on.** WF-PORTABLE-STORE-3

**Read first.** `crates/vibe-workflow/src/{portable,state,publication}.rs` from STORE-1..3, `crates/vibe-safefs/src/transaction/tree/{pinned,ownership}.rs` (exclusive staging, no-replace and reobservation), PROP-093 storage.

**Spec.** <spec://org.vibevm.core/vibevm/common/PROP-093#WF-PORTABLE-STATE>.

**Decisions already made.** Budget ≤500 changed authored lines; maximum 600 lines per Rust file. Use `specmark::scope!` and exact `implements` edges on the implementing items, doctests on public exports, no `.unwrap()`/`.expect()` in domain code; `cargo fmt`, clippy `-D warnings`, `cargo xtask conform check` with zero new findings. Only the lead regenerates `specmap.json`.

**Tests and steps.**
1. Implement `Store::move_session` under the same lock as transact. Check selected source locator, observed generation, step and token. Resolve destination through held local grant for custom, refuse spec roots, overlapping roots, occupied unrelated target or alias (`WF-UNSAFE-PATH`). Stage a complete committed snapshot via held source/target handles on destination filesystem, with STORE-3 authorization for every publishable destination. A private target still passes all path checks. Preserve IDs, decision/evidence bytes and frontier, never grants or local display paths. No Git add, push, commit or history erasure.
2. Before exclusive install, durably write ignored `move.json` binding request digest, source/proposed generation and identities for source, target, stage and ownership token. Recheck source generation/bytes, staged snapshot, approval and target identity/exposure. Lease entries, `publish_noreplace_to`, `reobserve_published`, then swap the durable local locator; reuse STORE-2 durability handling. Only selected locator accepts writes. Retire only proved owned old source/stage after cutover, never foreign replacements. Replay returns original move result including `history_erased:false` for private return, while status reads outstanding frontier instead.
3. `move_has_one_authority`: private→shared→private plus explicitly granted custom, with a real signed publication clearance. Assert status after each move, one writer, one increment, identity-preserved evidence, unchanged Git index and tracked history; occupied/ungranted, changed staged bytes, late secret, alias and outside sentinel cases refuse before cutover. Failpoint restart and cross-checkout proof follow in STORE-5. Do not mark the fact complete here.

Entries that write crates/vibe-workflow/src/state.rs run one after another. Entries that write crates/vibe-workflow/src/relocation.rs run one after another. Entries that write crates/vibe-workflow/src/lib.rs run one after another.
