# WF-PORTABLE-STORE-5

Planned at commit `04a7a88ee48c460d3547cbfea075ed0f06b4e653`. Locate implementation anchors by item name.

**Outcome.** An interrupted move or a freshly cloned bundle recovers one writable session without trusting imported receipts.

**Write.** `crates/vibe-workflow/src/relocation.rs`, `crates/vibe-workflow/src/state.rs`, `crates/vibe-workflow/src/import.rs`, `crates/vibe-workflow/src/lib.rs`, `crates/vibe-workflow/src/import/tests.rs`, `vibevm/vibespecs/common/PROP-093-workflow-driver-and-control-levels.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-workflow --lib import::tests::recover_move_and_adopt_clone -- --exact`

**Depends on.** WF-PORTABLE-STORE-4

**Read first.** STORE-2 durable intent, STORE-3 pending publication, STORE-4 move journal/locator; `crates/vibe-safefs/src/transaction/tree/ownership.rs::reobserve_published`; PROP-093 storage.

**Spec.** <spec://org.vibevm.core/vibevm/common/PROP-093#WF-PORTABLE-STATE>. Status: WF-PORTABLE-STATE becomes impl/done in this entry.

**Decisions already made.** Budget ≤500 changed authored lines; maximum 600 lines per Rust file. Use `specmark::scope!` and exact `implements` edges on the implementing items, doctests on public exports, no `.unwrap()`/`.expect()` in domain code; `cargo fmt`, clippy `-D warnings`, `cargo xtask conform check` with zero new findings. Only the lead regenerates `specmap.json`.

**Tests and steps.**
1. Recover under session lock: compare committed locator to journaled old/new identities. Before locator swap only old is writable, after only new. Re-observe installed-but-unselected target; complete original eligible request or remove only its proved staging before retry, never advance twice. On unrelated/ambiguous replacement, preserve it and fail closed. Exercise all three failpoints before install, after install before locator, after locator before retire in independent temp repos. Reopen, execute a real mutation and repeat original request where still latest; observe exactly one writable authority, stable IDs and monotonic generations. A post-move write with late secret refuses and leaves previous published bytes intact.
2. With no local locator, inspect a requested shared ID read-only at `vibevm/workflows/<id>/` (custom only with newly supplied local grant); validate bounded schema, index of files and committed snapshot, current project/HEAD/step and separately signed receipt against the pinned local trust store. Status creates nothing; occupied creation key cannot reset the imported bundle. `next --adopt-import` with explicit observed generation/commit digest is the only adoption mutation: lock, compare digest/identity, revalidate, atomically install **local** locator and import disposition; no portable generation bump or new grant from the bundle. Until independently verified all receipt claims pause `awaiting-owner`; no automatic fallback or effect until a fresh authorization. On verified proof retain original provenance. On interruption retry same adoption; concurrent different identity refuses. Discovery must never select an uncommitted move staging copy as a second writer in the originating checkout (consult local journal/locator first).
3. `recover_move_and_adopt_clone` copies only committed tracked bytes to a second real checkout, no ignored files. Use initial repo commit with shared bundle for transfer; validate against second checkout’s *actual* selected target (if HEAD changed, old receipt is stale). Test absent, stale, tampered, and independently attested matching human/auto-routine/auto-yolo decisions; test matching-target case by transporting a tracked snapshot into a second fixture with the same target revision, never by rewriting the receipt’s base. Assert pure status, fresh custom grant, explicit one-time local adoption, no yolo fallback, no reset/dual authority, no private paths, unchanged index. With this end-to-end proof, apply the status-only fold below in the pinned storage section; preserve siblings and have the lead verify the trace edge.

On the proving test named in Check attach `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-PORTABLE-STATE")]`; annotate its production implementation with `#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-PORTABLE-STATE")]`. In the pinned enclosing section of the PROP, change only this fact’s `status` from `spec/done` to `impl/done` once its named proof passes, preserving `requires="implementation,verification"` byte-for-byte per `PROP-043#TERMINAL-FOLD-LAW`.

Entries that write crates/vibe-workflow/src/relocation.rs run one after another. Entries that write crates/vibe-workflow/src/state.rs run one after another. Entries that write crates/vibe-workflow/src/lib.rs run one after another. Entries that write vibevm/vibespecs/common/PROP-093-workflow-driver-and-control-levels.xml run one after another.
