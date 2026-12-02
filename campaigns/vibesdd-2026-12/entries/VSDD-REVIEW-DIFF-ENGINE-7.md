# VSDD-REVIEW-DIFF-ENGINE-7

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** The fold retains each operation’s actual before/after section and parent without reconstructing them from the final document.

**Write.** `crates/vibe-requirements/src/change/fold/plan.rs`, `crates/vibe-requirements/src/change/fold/effect.rs`, `crates/vibe-requirements/src/change/fold/dialect.rs`, `crates/vibe-requirements/src/change/fold/views.rs`, `crates/vibe-requirements/src/change/fold/mod.rs`, `crates/vibe-requirements/src/change/fold/view_cases.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-requirements --lib fold_views_retain_each_ordered_pivot`

**Depends on.** `VSDD-REVIEW-DIFF-ENGINE-1`, `VSDD-REVIEW-DIFF-ENGINE-2`

**Read first.**
- `crates/vibe-requirements/src/change/fold/plan.rs`: ordered checked_effect, final finish and touched digest projection.
- `crates/vibe-requirements/src/change/fold/effect.rs`: Working::resolve, apply, restore and final_unit.
- `crates/vibe-requirements/src/change/fold/dialect.rs`: stopped, patch and dialect finish.
- `crates/vibe-requirements/src/change/fold/conflicts.rs`: distinct ancestor/descendant retexts do not conflict.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-OPERATION-MEMBERS`. No promotion before report assembly.

**Decisions already made.**
- Budget ≤350 changed lines; baseline plan.rs=404, effect.rs=226, dialect.rs=219, mod.rs=22, views.rs and view_cases.rs new. Keep Rust files under 600 lines; scope each new module, mark implementation/tests against the cited fact; no production unwrap/expect, cargo fmt and ordinary library clippy -D warnings. Lead regenerates specmap.json.
- FoldEvaluation owns operation-id keyed OperationView { before:Option<Section>, after:Option<Section>, old_parent:Option<String> }, publicly accessible via fold for independent clients. No FoldPlan wire change. A root parent is the document address; unnamed non-root physical parent yields None.

**Tests and steps.**
1. Record effective source and actual parent from Working immediately before each checked effect, and resulting section immediately after (rename uses destination). Include voids and heirs. For already-applied use the evaluated live result on both sides, or None twice when absent. On refusal after/planned are null, including after step 7; expose a final-outcome-aware accessor. Initialize stopped dialect evaluations with no synthetic views. Reconcile title-identity finish for each displayed section without replacing its interior by the final pivot; never change report-wide address projection.
2. Add `fold_views_retain_each_ordered_pivot`: use canonical wrappers of the following section under the document root:
```xml
<A title="A"><p>a0</p><B title="B"><p>b0</p></B></A>
```
Apply pinned retext A to a1 then B to b1. Compare exact section_xml and unit_digest to independently parsed fixture sections: A before=a0/b0, after=a1/b0 (not final a1/b1), old parent=document; B before=b0, after=b1, old parent=#A. Reverse operation order on a fresh fixture: A before=a0/b1 (not initial a0/b0). Verify both Apply. Test rename destination, move old parent, native remove void/heir, already-applied absent and step-7 refusal; exercise dialect finish and ensure no earlier accepted view changes on a later edit.

**Not in this entry.** Serde review report, historical search, coverage, or promotion.

Entries that write `crates/vibe-requirements/src/change/fold/plan.rs`, `crates/vibe-requirements/src/change/fold/effect.rs`, `crates/vibe-requirements/src/change/fold/dialect.rs`, `crates/vibe-requirements/src/change/fold/views.rs`, `crates/vibe-requirements/src/change/fold/mod.rs`, `crates/vibe-requirements/src/change/fold/view_cases.rs` run one after another.
