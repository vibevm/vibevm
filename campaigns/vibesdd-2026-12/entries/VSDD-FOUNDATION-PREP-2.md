# VSDD-FOUNDATION-PREP-2

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** The diagnostic vocabulary exposes the complete reconciled set of 37 codes to all foundation and downstream producers.

**Write.** `crates/vibe-dialect/src/diagnostic.rs`, `crates/vibe-dialect/src/diagnostic/tests.rs`, `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-dialect --lib foundation_vocabulary_matches_normative_table`

**Depends on.** none

**Read first.**
- `crates/vibe-dialect/src/diagnostic.rs`: ALL_CODES and severity.
- `crates/vibe-dialect/src/diagnostic/tests.rs`: sorted explicit table.
- `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml`: DIAGNOSTIC-CODES-ARE-A-CLOSED-LIST and following table.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-081#DIAGNOSTIC-CODES-ARE-A-CLOSED-LIST`. Status: `PROP-081#DIAGNOSTIC-CODES-ARE-A-CLOSED-LIST` becomes impl/done in this entry.

**Decisions already made.**
- Single owner of the vocabulary; other producers import rather than redeclare. Keep ALL_CODES an array; its fixed wire vocabulary length is not a shared-test tool count.
- Baseline file lines (0 = new): crates/vibe-dialect/src/diagnostic.rs (192), crates/vibe-dialect/src/diagnostic/tests.rs (130). Keep src files under 600 lines; maximum 500 changed lines. No production unwrap/expect in gated crates; start each new Rust module with specmark::scope! at the first fact above, annotate public functions with #[spec(implements = URI)] and tests with verifies. Compiled doctests for public lib.rs items and public traits; cargo fmt, clippy -D warnings; lead regenerates specmap.json.

**Tests and steps.**
1. Add these pub const &str definitions (uppercase with hyphens replaced by underscores) unless that exact line is already there. Merge into ALL_CODES in byte order; set declared array length to its actual length. Update existing test table, without adding a numeric assertion.
2. Add foundation_vocabulary_matches_normative_table: use include_str! of the PROP, isolate the table immediately following the fact, extract code cells in order (first td of each data row, trim backticks); compare the sorted rows to ALL_CODES, assert strict increasing order and no duplicate. Assert all additions are present by their constants.
```text
code-edge-to-tombstone
concurrent-manifest-edit
format-would-drop-comments
kind-changed
no-origins-to-rebase
process-cycle
process-unknown
removed-without-tombstone
replay-target-not-found
```
3. Change only the start-tag status from spec/done to impl/done on `PROP-081#DIAGNOSTIC-CODES-ARE-A-CLOSED-LIST` in the listed PROP files.

**Not in this entry.** Changing diagnostic envelope or choosing severities on behalf of producers.

Entries that write `crates/vibe-dialect/src/diagnostic.rs`, `crates/vibe-dialect/src/diagnostic/tests.rs`, `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml` run one after another.
