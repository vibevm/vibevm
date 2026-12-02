# VSDD-PROCESS-AUTHORED-2

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** The process graph validator reports only active-path cycles and accepts shared prerequisites.

**Write.** `crates/vibe-dialect/src/process.rs`, `crates/vibe-dialect/src/process/authored.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-dialect --lib authored_cycle_members_allow_diamond_and_order_back_edge`

**Depends on.** VSDD-PROCESS-AUTHORED-1

**Read first.**
- crates/vibe-dialect/src/process.rs: Artifact.needs and immutable definition order
- crates/vibe-dialect/tests/standard_processes.rs: built-in shape

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-CYCLE`.

**Decisions already made.**
- Expose process::authored::cycle_members(artifacts: &[Artifact]) -> Option<Vec<String>>; it receives unique, referentially closed input. Never reorder artifacts. End-to-end reader refusal lands with the parser.
- Baseline lines (0 = new): `crates/vibe-dialect/src/process.rs` (163), `crates/vibe-dialect/src/process/authored.rs` (0). Keep every src file below 600 lines; total patch at most 500 changed lines. New Rust files start with `specmark::scope!` for the first fact above; mark public functions with `#[specmark::spec(implements = URI)]` and new tests with `#[specmark::verifies(URI)]` using that full literal URI. Compiled docs on public lib.rs items and public traits; no production unwrap/expect; clippy -D warnings and cargo fmt. The lead regenerates specmap.json.

**Tests and steps.**
1. Declare pub mod authored. Index id → original position; traverse roots and needs in declaration order with an explicit stack (vertex, next edge), white/active/complete marks, and active positions. On first back edge retain only its cycle suffix; sort those indices by definition order before returning owned ids. Edges to complete vertices do nothing; exhausted traversal returns None.
2. Add `authored_cycle_members_allow_diamond_and_order_back_edge` with this literal fixture and assertions:
```text
a:b,c
b:d
c:d
d:
```
Build four artifacts using left id and comma-separated needs; assert None. Set d.needs=[a] and assert [a,b,d]; instead set c.needs=[c] and assert [c]; then replace graph with a→c, b→a, c→b and assert [a,b,c], not traversal order.

**Not in this entry.** Parsing and dangling references.

Entries that write crates/vibe-dialect/src/process.rs run one after another. Entries that write crates/vibe-dialect/src/process/authored.rs run one after another.
