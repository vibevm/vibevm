# VSDD-REVIEW-STEP7-PREVIEW-2

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Dialect previews label the existing patch check without replacing earlier refusals or editing authored sources.

**Write.** `crates/vibe-requirements/src/change/fold/preflight.rs`, `crates/vibe-requirements/src/change/fold/dialect.rs`, `crates/vibe-requirements/src/change/fold_dialect_patch_cases.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-requirements --lib dialect_preview_distinguishes_patch_from_prior_refusal`

**Depends on.** `VSDD-REVIEW-STEP7-PREVIEW-1`

**Read first.**
- `crates/vibe-requirements/src/change/fold/dialect.rs`: plan_dialect_fold, stopped and with_skeletons
- `crates/vibe-requirements/src/change/fold/dialect_patch.rs`: patch_fold, refuse only Apply rows and record diagnostics
- `crates/vibe-requirements/src/change/fold/preflight.rs`: native predecessor and WritablePreview
- `crates/vibe-requirements/src/change/fold_dialect_patch_cases.rs`: read, plan, SESSION, SHORTEN, RETIRE, TODAY

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-087#STEP7-PREVIEW`, `spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-WRITE-NATIVE`, `spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-COMMAND`. No promotion before the public review and replay routes.

**Decisions already made.**
- The projected Markdown CurrentDocument is a lowering, not native Markdown. Never feed its bytes to the native writer. FoldPlan::refused checks operation rows, not stopped; preserve stopped for whole-change refusal.
- Baseline file lines: preflight.rs new, dialect.rs 219, fold_dialect_patch_cases.rs 171. Keep src files under 600 lines; target at most 500 changed lines. First item `specmark::scope!`; mark implementation and tests with the specmark implements and verifies attributes using the fact URI above. No production unwrap/expect; doctest every public trait and public lib.rs item; cargo fmt and clippy -D warnings. Lead regenerates specmap.json.

**Tests and steps.**
1. Add pub(super) fn dialect(read: &DialectChanges, change: &DialectChange, fold: &mut DialectFold) in preflight.rs. stopped or steps-1–6 refusal keeps unchecked-refused-plan and skips patch_fold; otherwise call patch_fold once and mark checked-refused on patch errors, checked-ok on success (including no writes). Keep existing edited tree/edits for apply_dialect_fold. Replace conditional patch_fold call in plan_dialect_fold with the helper. Keep stopped literal unchecked.
2. Add `dialect_preview_distinguishes_patch_from_prior_refusal`. Fixture:
```rust
let inputs = [("openspec/specs/session/spec.md", SESSION), ("openspec/changes/shorten/specs/session/spec.md", SHORTEN)];
let held = read(&inputs);
let fold = plan(&held, "openspec:shorten");
```
3. Assert checked-ok and edited.is_some(); plan the same change with allow_unpinned=false, expect unchecked-refused-plan, unpinned-base, no edits. With RETIRE under openspec/changes/retire/specs/session/spec.md and allow_unpinned=true assert checked-refused, unit-rule-violated and no edited output; retained source bytes still equal SESSION.

**Not in this entry.** Review rendering, Git reads, or a new plan wire member.

Entries that write `crates/vibe-requirements/src/change/fold/preflight.rs`, `crates/vibe-requirements/src/change/fold/dialect.rs`, `crates/vibe-requirements/src/change/fold_dialect_patch_cases.rs` run one after another.
