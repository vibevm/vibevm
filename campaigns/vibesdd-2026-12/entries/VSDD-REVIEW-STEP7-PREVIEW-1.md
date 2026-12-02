# VSDD-REVIEW-STEP7-PREVIEW-1

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Native apply and plan-only refuse exactly the same non-writable documents before publication.

**Write.** `crates/vibe-requirements/src/change/fold/preflight.rs`, `crates/vibe-requirements/src/change/fold/apply.rs`, `crates/vibe-requirements/src/change/fold/plan.rs`, `crates/vibe-requirements/src/change/fold/mod.rs`, `crates/vibe-requirements/src/change/fold/write.rs`, `crates/vibe-requirements/src/change/mod.rs`, `crates/vibe-requirements/src/change/fold/dialect.rs`, `crates/vibe-requirements/src/change/fold_apply_cases.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-requirements --lib native_preview_is_the_held_writer_preflight`

**Depends on.** none

**Read first.**
- `crates/vibe-requirements/src/change/fold/apply.rs`: apply_fold, wording, diagnostic, emit, parse and refuse_files
- `crates/vibe-requirements/src/change/fold/plan.rs`: plan_fold wraps plan_input; working.documents is retained only for Apply rows
- `crates/vibe-requirements/src/change/fold/write.rs`: FileWrite, check_drift, write_in_order, first_mismatch
- `crates/vibe-requirements/src/change/fold/dialect.rs`: second FoldEvaluation literal in stopped
- `crates/vibe-requirements/src/change/fold_apply_cases.rs`: fixture, REPLACE, FILE, apply, SESSION
- `crates/vibe-requirements/src/change/fold/mod.rs`: fold reexports
- `crates/vibe-requirements/src/change/mod.rs`: public change exports
- `crates/vibe-cli/src/commands/change/apply.rs`: native prints evaluation.plan for plan-only and passes evaluation to apply_fold

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-087#STEP7-PREVIEW`, `spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-WRITE-NATIVE`, `spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-COMMAND`. No promotion before the public review and replay routes.

**Decisions already made.**
- Add public Copy enum WritablePreview::{CheckedOk,CheckedRefused,UncheckedRefusedPlan}, serde kebab-case; export from fold and change. FoldEvaluation alone gains pub writable_preview: WritablePreview and pub(super) native_files: Option<PreparedNative> where preflight.rs owns the opaque PreparedNative(Vec<FileWrite>) with a private constructor and a fold-visible consuming accessor; install Some only inside successful native preflight, including an empty prepared batch for a genuinely empty plan; derive Debug, Clone on PreparedNative and FileWrite. No field on FoldPlan. Initialize both literals with UncheckedRefusedPlan and None (expose only a parent-module accessor, not a way to mint prepared files). plan_input is the steps-1–6 primitive; plan_fold completes native preflight.
- Baseline file lines: preflight.rs new, apply.rs 192, plan.rs 404, mod.rs 22, write.rs 196, mod.rs 100, dialect.rs 219, fold_apply_cases.rs 147. Keep src files under 600 lines; target at most 500 changed lines. First item `specmark::scope!`; mark implementation and tests with the specmark implements and verifies attributes using the fact URI above. No production unwrap/expect; doctest every public trait and public lib.rs item; cargo fmt and clippy -D warnings. Lead regenerates specmap.json.

**Tests and steps.**
1. Move wording/diagnostic/emit/parse to preflight.rs, expose parse for apply readback. Add pub(super) fn native(e: &mut FoldEvaluation, docs: &DocumentSet). Return immediately when plan.refused(). Otherwise iterate changed documents sorted by source.path, compare same-form emit of unmodified parsed source against held bytes, then compare reparse of emitted planned pivot to that pivot for full IR equality. Nonidentical original: FOLD_WOULD_REFORMAT; loss on planned output: UNSUPPORTED_TARGET_FORMAT. Do not special-case model attributes. Update fold_apply_cases::a_document_that_is_not_byte_stable_is_refused: its XML refusal remains mandatory; replace the blanket Markdown-attribute refusal fixture with an actually IR-divergent native Markdown planned document (e.g. a legacy XML id containing a space in a nested section). Once specdoc/5 grammar lands, representable attributes must pass. Test round-trip divergence using emitted bytes, not a feature-version conditional. Mark only Apply rows on failed documents Refused, code set, planned=None; append existing wording/envelopes in fold order. All successes prepare FileWrites, empty write set succeeds; clear files on ANY failure. Call native in plan_fold. This atom owns the same-form predicate and the divergent regression. SLOTS-FOLD-3 consumes it unchanged and adds the representable /5 fixture. In apply_fold return existing plan refusals first; otherwise refuse publication before drift or writes unless a successful native preflight supplied Some(files); dialect CheckedOk alone is not authority. Test passing raw native plan_input with an Apply row: result is Refused, never Applied, file bytes unchanged. Consume only the prepared files; retain drift, write order, restore and readback unchanged. An internal missing changed source is not success: refuse affected rows as unsupported-target-format.
2. Add `native_preview_is_the_held_writer_preflight`. Fixture:
```rust
let noncanonical = SESSION.replace("  <title>Session</title>\n", "  <title>Session</title>\n\n");
let root = fixture(&noncanonical);
let (model, docs) = load(&root);
fs::write(root.path().join(FILE), SESSION).unwrap();
```
3. Plan with allow_unpinned=true using held docs; assert checked-refused and fold-would-reformat, null planned; apply returns same row/code without writing the now-canonical file. On fresh fixture(SESSION) assert checked-ok; with false on noncanonical original assert unchecked-refused-plan and only unpinned-base. Use a second remove op on absent #GONE beside the failed replace; assert already-applied, null code, no refusal diagnostic for GONE. An empty delta with the same noncanonical source gives checked-ok and zero writes. Compare plan JSON keys to preexisting FoldPlan, not the evaluation fields.

**Not in this entry.** Review rendering, Git reads, or a new plan wire member.

Entries that write `crates/vibe-requirements/src/change/fold/preflight.rs`, `crates/vibe-requirements/src/change/fold/apply.rs`, `crates/vibe-requirements/src/change/fold/plan.rs`, `crates/vibe-requirements/src/change/fold/mod.rs`, `crates/vibe-requirements/src/change/fold/write.rs`, `crates/vibe-requirements/src/change/mod.rs`, `crates/vibe-requirements/src/change/fold/dialect.rs`, `crates/vibe-requirements/src/change/fold_apply_cases.rs` run one after another.
