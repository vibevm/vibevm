# HOST-WAVE1-BRIDGE-4

Planned at commit `04a7a88ee48c460d3547cbfea075ed0f06b4e653`.

**Outcome.** Track V completes only a fresh pinned fold that preserves unaffected addresses and matches the actual typed baseline diff.

**Write.** `crates/vibe-workflow/src/tracks/bridge.rs`, `crates/vibe-workflow/src/tracks/bridge/fold.rs`, `crates/vibe-workflow/src/frontier/recipe.rs`, `crates/vibe-cli/tests/bridge_protected_fold.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test bridge_protected_fold legacy_bridge_protects_pinned_diff -- --exact`

**Depends on.** HOST-WAVE1-BRIDGE-1

**Read first.** `crates/vibe-specdoc/src/doc.rs::{Section,Block,Unit}`, `crates/vibe-requirements/src/change/fold/plan.rs::{plan_fold,FoldEvaluation}`, `change/review/report.rs`, `crates/vibe-cli/src/commands/change/apply.rs`, M1 `frontier/area.rs` and `error.rs` refusal details; the working-rules v1.0.13 main boot router's table cells.

**Spec.** <spec://org.vibevm.core/vibevm/common/PROP-094#HOST-BRIDGE-MIXED>. Status unchanged.

**Decisions already made.** ≤125 lines native target/scope, ≤120 diff and completion wiring, ≤240 integration test/fixtures, ≤15 edges/docs. Rust ≤600 lines, scope/implements/verifies, documented public items, fmt and Clippy `-D warnings`.

**Tests and steps.**
1. Classify before constructing an operation: addressable section vs fact in a native `Unit`. Traverse preamble and recursive sections, block nodes, paragraphs, list items, every table cell, quotes, note bodies and figure captions. Preserve sibling order/IDs, bindings, metadata and unaffected text. An inline edit requires a unique enclosing anchored section and pinned one-section `replace --payload-file`; no direct fictitious section removal. Defer retirement if the published address cannot survive. For parent removal disclose *every* live section/fact descendant to the effect before approval; an omission invalidates approval, even under a non-paragraph container.
   Enforce `PROP-043#TERMINAL-FOLD-LAW` on the pinned before/after inventories for section and inline facts alike. Reject a silent loss of `requires`, `audience`, `action`, `actionstage` or `ref`, and reject any `requires` attribute on `*/void`. A reviewed retirement explicitly removes `requires`. Permit an explicit in-scope classification of a live `unclassified` legacy fact: validate its status and canonical `requires` with `progress-core` (`FactStatus::parse`, `ArtifactRequirements::parse_csv`, `resolve_terminal`); preserve its address, other metadata and all siblings.
2. Use public `plan_fold(..., false)` / `FoldEvaluation.writable_preview` and `change::review::review_change` / `ChangeReviewReport` against the pinned target; never call private `preflight::prepare`. Propagate `fold-would-reformat` without normalizing or writing. Produce reviewed before/after bytes from fresh disposable fold; obtain actual working/index/untracked baseline changes against the same target, including removals and both rename sides (normalize old/new to delete/add). Typed rows: project-relative path plus `Added(None,after)`, `Modified(before,after)` or `Deleted(before,None)`, SHA-256 of exact bytes. Missing, extra, kind or digest differences return the M1 typed `WorkflowRefusal::OutsideWriteArea` detail (`WorkflowRefusal { code: WF-WRITE-AREA-VIOLATION, details: OutsideWriteArea { paths } }`, not a new scalar API). Sorted unique bounded relative paths survive CLI serialization; never revert the outside edit. Wire to the real bridge completion before it can ACK success.
3. Real CLI temp legacy consumer: complete BRIDGE-1, select a real pinned change and apply/complete a legal direct and enclosing-section edit. Assert unrelated sibling bytes/addresses remain; omitted descendant in list/table/quote or nested section, duplicate/unparented fact, unsafe retirement and noncanonical input refuse without writes. From identical target try unrelated modification, deletion, untracked addition, rename out/in: assert exact relative path details through completion and unchanged generation. In `legacy_bridge_protects_pinned_diff`, exercise direct section and enclosing-section inline folds. For each form, start with valid metadata and try dropping each of `requires`, `audience`, `action`, `actionstage` and `ref` independently where valid; also try a `*/void` with `requires` and a live fact with out-of-order requirements. Assert refusal before apply, unchanged baseline and generation. Then explicitly classify an unclassified in-scope live fact with `requires="implementation,verification"`; assert the fresh fold succeeds, `resolve_terminal` reports pending without those witnesses, and all other attributes, siblings and addresses survive. Keep all fixture mutations in disposable roots; run before actual enrollment.

Entries that write crates/vibe-workflow/src/frontier/recipe.rs run one after another.
