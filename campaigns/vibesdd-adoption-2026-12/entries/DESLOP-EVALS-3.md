# DESLOP-EVALS-3

Planned at commit `04a7a88ee48c460d3547cbfea075ed0f06b4e653`. Locate items by symbol rather than line number.

**Outcome.** The offline DSE eval rejects an unlisted child and a lost deadline invariant before accepting the corrected pinned fold.

**Write.** `fixtures/vibesdd-adoption-evals/manifest.toml`, `fixtures/vibesdd-adoption-evals/check.py`, `crates/vibe-cli/tests/vibesdd_deslop_evals.rs`, `fixtures/vibesdd-adoption-evals/DESLOP-01-spec-distillation-and-dse/**`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test vibesdd_deslop_evals deslop_01_preserves_equality_and_every_live_child`

**Depends on.** `DESLOP-EVALS-1`

**Read first.** D-7 sealed readers, E-1 capture and grade helpers.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-095#DESLOP-EVAL-CORPUS`.

**Decisions already made.**
- Register `DESLOP-01-spec-distillation-and-dse` (`track="deslop"`, `dir` identical to ID) once. `input/` holds authored consumer; independent grader owns `oracle.json` and `grader/key.json`. Reader-visible `questions.json` contains IDs/prompts only. Capture and seal separate fresh before/after reader envelopes and answers under D-7 protocol, with no sibling corpus/key/oracle accessible. For lossy and corrected proposals provide distinct independently authenticated `skeptic-loss.json` and `skeptic-corrected.json` bound to respective material + packet digests. No fabricated evaluator/author signatures; use offline recorded evidence and trusted local verification.

**Tests and steps.**
1. Seed duplicate passages, vacuous clause, obsolete norm, parent `warn-before`/`expire-at` children plus inline `KEEP-SIBLING` and an unaffected clock. Loss of equality cannot clear review. Real parent removal with one unlisted child → all three levels leave parent and both children unchanged. Assert raw bytes, addresses and each verifier; inspect project-only and first release inventories with no predecessor report.
2. Corrected pinned enclosing operation preserves inline sibling and equality, leaves old address spec/void plus live heir, explicitly migrates local edges. Verify before/perturbed/final equality runs, digest-bound review and actual diffs. D-7 reader inputs share exact question IDs (`now=7,deadline=7`; `now=6,deadline=7`); independent grader checks expired/active, shorter input, no lost answers against sealed responses. No key in reader inputs. Reject swapped reviews/reader seals, leaked key, lost answer and tampered equality/edge bytes even with copied green status. Use E-1 capture and grade helpers; do not extend a sealed package or legacy corpus.

3. In DESLOP-01 parse the actual before/after documents; use `progress-core` on every distilled fact and capture its URI, `status`, raw `requires` presence/value and resolved terminal state with the document bytes in RUN_DIR. The evidence-only `check.py` compares the complete inventory to its independent fixture oracle: every surviving fact (including the inline sibling and heir) retains its canonical `requires`; every `spec/void` tombstone omits it. The corrected image passes. In two separate copies remove only a survivor’s `requires` or restore it on a tombstone; even with recomputed artifact digests and intact witness results the grader must fail for the affected URI and field.

**Size and gates.** Baseline existing Write files: none; other paths absent. Recount prerequisite-created modules. Budget (authored lines including tests, fixtures and fold scaffold): 155 harness + 95 grader + 225 authored fixture/oracles; hard limit 500 changed authored lines and 600 physical lines per Rust file. Only machine-sealed recordings excluded. Use exact spec URI(s) above for scope and implementation edges, doctests for public lib.rs items, spec-linked errors, no domain unwrap/expect; cargo fmt, clippy -D warnings and no new conform findings. Lead owns specmap regeneration.

**Not in this entry.** No direct baseline edits, sealed-package changes, legacy eval regeneration or unrelated commands.

Entries that write fixtures/vibesdd-adoption-evals/manifest.toml run one after another.
Entries that write fixtures/vibesdd-adoption-evals/check.py run one after another.
Entries that write crates/vibe-cli/tests/vibesdd_deslop_evals.rs run one after another.
