# WF-FRONTIER-ENGINE-4

Planned at commit `04a7a88ee48c460d3547cbfea075ed0f06b4e653`. Locate implementation anchors by item name.

**Outcome.** A write-area check identifies external edits without undoing them.

**Write.** `crates/vibe-workflow/src/frontier.rs`, `crates/vibe-workflow/src/frontier/area.rs`, `crates/vibe-workflow/tests/worktree_changes_respect_components.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-workflow --test worktree_changes_respect_components worktree_changes_respect_components -- --exact`

**Depends on.** WF-FRONTIER-ENGINE-3

**Read first.** STORE-2 generation payload, `crates/vibe-workflow/src/portable.rs` (held traversal), PROP-093 frontier.

**Spec.** <spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER>.

**Decisions already made.** Budget ≤500 changed authored lines; maximum 600 lines per Rust file. Use `specmark::scope!` and exact `implements` edges on the implementing items, doctests on public exports, no `.unwrap()`/`.expect()` in domain code; `cargo fmt`, clippy `-D warnings`, `cargo xtask conform check` with zero new findings. Only the lead regenerates `specmap.json`.

**Tests and steps.**
1. Implement issue/ACK source snapshots for the selected consumer: bind tracked and untracked nonignored relative names and content digests under a held root, including pre-existing dirt. Compare bytes, not timestamps or Git status labels. Handle delete/add/rename and changes to an already-dirty file. Exclude only the identified internal workflow control/selected-store paths; do not hide adjacent project edits. Treat symlinks as links without traversing outside; refuse unstable/unsafe observations.
2. Compare changed names against component-bounded write_area; return `WorkflowRefusal` with `WF-WRITE-AREA-VIOLATION` and sorted unique relative `paths`. Do not roll back external files. In `worktree_changes_respect_components` test allowed path/subtree versus same-prefix sibling, dirty file changed again, untracked creation, tracked deletion and rename across boundary. Verify all reported paths and surviving bytes, including outside sentinel; no mutation from the observer. ENGINE-5 persists issue snapshot and tests rejection against real committed state.

Entries that write crates/vibe-workflow/src/frontier.rs run one after another.
