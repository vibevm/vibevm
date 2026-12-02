# VSDD-REVIEW-DIFF-ENGINE-1

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Fold evaluation exposes sorted affected and new live requirements, including subtree edits, without invoking review or coverage.

**Write.** `crates/vibe-requirements/src/change/fold/addresses.rs`, `crates/vibe-requirements/src/change/fold/mod.rs`, `crates/vibe-requirements/src/change/fold/plan.rs`, `crates/vibe-requirements/src/change/fold/dialect.rs`, `crates/vibe-requirements/src/change/fold/address_cases.rs`, `vibevm/vibespecs/common/PROP-087-change-review-replay-and-coverage.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-requirements --lib projected_sets_follow_live_subtrees_not_operation_targets`

**Depends on.** `VSDD-REVIEW-STEP7-PREVIEW-2`

**Read first.**
- `crates/vibe-requirements/src/change/fold/plan.rs`: plan_input, plan_fold, changed documents and touched units
- `crates/vibe-requirements/src/change/fold/effect.rs`: Working::apply, native rename leaves old tombstone and changes id
- `crates/vibe-requirements/src/change/fold/dialect.rs`: with_skeletons, finish and patch_fold sequencing
- `crates/vibe-requirements/src/change/fold/preflight.rs`: final refusal precedence
- `crates/vibe-requirements/src/change/model/documents.rs`: find_section, parent_of and is_tombstone
- `crates/vibe-requirements/src/change/fold_effect_cases.rs`: replace, move and rename fixtures
- `crates/vibe-requirements/src/change/documents_cases.rs`: project, load and SESSION

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-ADDRESSES`. Status: `REVIEW-ADDRESSES` become impl/done in this entry.

**Decisions already made.**
- FoldEvaluation gains pub affected_addresses:Vec<String>, pub new_addresses:Vec<String>. Initialize both constructor literals empty; compute in pub(super) fn project(e:&mut FoldEvaluation, before:&DocumentSet). Run on plan_input after finishing the pivot; refresh after native preflight and after dialect patch, not just before outcomes finalize. Compare only final Apply rows; do not zero unrelated Apply rows on a mixed refused plan.
- Baseline file lines: addresses.rs=new, mod.rs=22, plan.rs=404, dialect.rs=219, address_cases.rs=new, PROP-087-change-review-replay-and-coverage.xml=44. ≤500 changed lines, src <600. specmark::scope! first; annotate implements/verifies with cited URIs; no production unwrap/expect; doctest pub lib.rs items and public traits; cargo fmt, clippy -D warnings; lead regenerates specmap.json.

**Tests and steps.**
1. Index sections on both sides by full address, retaining ancestry and unit_digest; evaluate each Apply target subtree (for rename include destination subtree) and no unrelated ancestors. A section contributes only if it has an anchor, kind==Some(UnitKind::Req) and is not void. Changed digest, disappeared/retired, changed ancestry → affected before; live after absent from all live requirements before → new. For move include unchanged-address moved live target even if text identical; descendants whose ancestors moved are relocated. Stable-address key change counts as affected only. Identity rename with changed anchor is NOT a stable-address case. BTreeSet<String> gives unique byte order; finish hooks precede projection; exclude synthetic placeholders, scenarios, plain sections and tombstones.
2. Add `projected_sets_follow_live_subtrees_not_operation_targets` using this literal input or assertion:
```
<GROUP title="Group"><A title="A" kind="req"><B title="B" kind="req"/></A><PLAIN title="Plain"/></GROUP>
```
3. Wrap snippet in a native spec; canonicalize with to_xml(from_xml). Add GROUP into an empty doc: new=[#A,#B], affected=[]; remove its root: reverse these sets. Move A to document root: affected=[#A,#B], new=[]; test move already at destination and stale refusal both empty. Replace metadata of B with same anchor: affected B; change A to non-req and promote PLAIN to req in a replacement: affected includes A and new includes PLAIN. Assert sorted full addresses for native rename A→C (old A affected, C new, B remains live; include B as relocated if its ancestor path changes); also use lowered title identity fixture to check old/new derived anchors. Refused step-7 rows cannot leak a projected write.
4. In `vibevm/vibespecs/common/PROP-087-change-review-replay-and-coverage.xml` replace `status="spec/done"` by `status="impl/done"` only on the opening tags `REVIEW-ADDRESSES`.

**Not in this entry.** Any wire field on FoldPlan, or collecting all requirements in a document unrelated to a changed subtree.

Entries that write `crates/vibe-requirements/src/change/fold/addresses.rs`, `crates/vibe-requirements/src/change/fold/mod.rs`, `crates/vibe-requirements/src/change/fold/plan.rs`, `crates/vibe-requirements/src/change/fold/dialect.rs`, `crates/vibe-requirements/src/change/fold/address_cases.rs`, `vibevm/vibespecs/common/PROP-087-change-review-replay-and-coverage.xml` run one after another.
