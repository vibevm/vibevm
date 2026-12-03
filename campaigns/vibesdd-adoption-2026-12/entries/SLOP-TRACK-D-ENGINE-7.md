# SLOP-TRACK-D-ENGINE-7

Planned at commit `04a7a88ee48c460d3547cbfea075ed0f06b4e653`. Locate items by symbol rather than line number.

**Outcome.** Separate sealed reader responses expose every lost answer before destructive release.

**Write.** `crates/vibe-workflow/src/tracks/deslop.rs`, `crates/vibe-workflow/src/tracks/deslop/readers.rs`, `crates/vibe-workflow/tests/deslop_readers.rs`, `crates/vibe-workflow/tests/data/deslop-readers/**`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-workflow --test deslop_readers sealed_readers_grade_each_answer`

**Depends on.** `SLOP-TRACK-D-ENGINE-4`

**Read first.** `crates/vibe-cli/tests/vibesdd_eval_07.rs::judged`; D-1 material binding.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-BEHAVIORAL-WITNESS-AND-FOLD`.

**Decisions already made.**
- Freeze identical scope, question IDs/text and a single independent answer key before selecting fresh readers. Prepare disjoint before/after envelopes containing *only* one corpus, questions and scope; disclose neither other corpus, labels, expected answers, prior responses nor grader oracle. Actual independent human or fresh isolated reader sessions produce answers citing received byte spans, without repository or key access; record independently issued session/reader identities, envelope, access inventory, answer digests and seal times before key disclosure. No canned reader, simulated comparison, model requirement during replay, or author-written judgments. Absent recordings block completion. Only grader sees key. Save portable recorded envelopes/seals, not private transcripts/credentials.

**Tests and steps.**
1. Implement verifier over held materials, trusted local capture receipts, immutable prompts/scope, keys and independently sealed answer bytes. Verify reader separation and exact envelope/corpus/prompt digest chain, allowed file inventory and seal-before-release ordering; don't trust `blind=true`. Derive byte totals and score each ID for before and after against the same key; record each lost formerly-correct answer, regardless of aggregate score.
2. Record separate readers on a baseline deadline text, a lossy rewrite dropping equality and a shorter corrected text. Use equality and one-tick-before questions. Check actual recorded materials, reject loss even if totals tie or shrink. Swap response/envelope, include a key in reader capabilities, disclose early, alter question/scope or response bytes → refuse. Persist these case-independent verification functions for DESLOP-01; no status fold until release is also proved.

**Size and gates.** Baseline existing Write files: none; other paths absent. Recount prerequisite-created modules. Budget (authored lines including tests, fixtures and fold scaffold): 155 verifier + 175 tests + 105 authored packets/key; hard limit 500 changed authored lines and 600 physical lines per Rust file. Only machine-sealed recordings excluded. Use exact spec URI(s) above for scope and implementation edges, doctests for public lib.rs items, spec-linked errors, no domain unwrap/expect; cargo fmt, clippy -D warnings and no new conform findings. Lead owns specmap regeneration.

**Not in this entry.** No direct baseline edits, sealed-package changes, legacy eval regeneration or unrelated commands.

Entries that write crates/vibe-workflow/src/tracks/deslop.rs run one after another.
Entries that write crates/vibe-workflow/src/tracks/deslop/readers.rs run one after another.
Entries that write crates/vibe-workflow/tests/deslop_readers.rs run one after another.
