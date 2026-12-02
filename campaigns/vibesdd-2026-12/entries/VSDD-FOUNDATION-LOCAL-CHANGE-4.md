# VSDD-FOUNDATION-LOCAL-CHANGE-4

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Local origin-dependent commands rebase as a read-only informational no-op and allow only unbound questions.

**Write.** `crates/vibe-cli/src/commands/change/rebase.rs`, `crates/vibe-cli/tests/foundation_local_commands.rs`, `vibevm/vibespecs/common/PROP-071-change-bindings-and-closure.xml`, `crates/vibe-cli/src/commands/change/ask.rs`, `crates/vibe-cli/src/commands/change/questions.rs`, `crates/vibe-cli/src/commands/change/answer.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test foundation_local_commands foundation_local_origin_commands`

**Depends on.** `VSDD-FOUNDATION-LOCAL-CHANGE-2`, `VSDD-FOUNDATION-LOCAL-CHANGE-3`, `VSDD-FOUNDATION-PREP-2`

**Read first.**
- `crates/vibe-cli/src/commands/change/rebase.rs`: RebaseReport, run and apply.
- `crates/vibe-cli/src/commands/change/ask.rs`: run validates about then serializes QuestionRow.
- `crates/vibe-cli/src/commands/change/questions.rs`: question_rows.
- `crates/vibe-cli/tests/change_support/mod.rs`: ChangeWorld.
- `crates/vibe-dialect/src/diagnostic.rs`: Diagnostic and NO_ORIGINS_TO_REBASE from PREP.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-REBASE`, `spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-QUESTIONS`, `spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-LOCAL-ORIGINS`. Status: `PROP-071#CHANGE-REBASE`, `PROP-071#CHANGE-QUESTIONS`, `PROP-071#CHANGE-LOCAL-ORIGINS` becomes impl/done in this entry.

**Decisions already made.**
- Add diagnostics: Vec<vibe_dialect::Diagnostic> with skip_serializing_if Vec::is_empty to RebaseReport. For local only: applied=false for either flag, origins=[], diagnostic Info code no-origins-to-rebase; message "This local change has no origin captures to rebase."; file/line/address/fix null. Bound report stays byte-compatible. Keep existing question semantics; in rebase, ask, questions and answer pass the predecessor’s trusted home.context.selected_node() to read_saved_change, never the literal dot.
- Baseline file lines (0 = new): crates/vibe-cli/src/commands/change/rebase.rs (167), crates/vibe-cli/tests/foundation_local_commands.rs (0), crates/vibe-cli/src/commands/change/ask.rs (86), crates/vibe-cli/src/commands/change/questions.rs (96), crates/vibe-cli/src/commands/change/answer.rs (85). Keep src files under 600 lines; maximum 500 changed lines. No production unwrap/expect in gated crates; start each new Rust module with specmark::scope! at the first fact above, annotate public functions with #[spec(implements = URI)] and tests with verifies. Compiled doctests for public lib.rs items and public traits; cargo fmt, clippy -D warnings; lead regenerates specmap.json.

**Tests and steps.**
1. After read_saved_change and before capture or apply, branch on saved.manifest.origins().is_empty(). Return success after the JSON report or one text stdout line "no-origins-to-rebase: This local change has no origin captures to rebase.". No write or token plan even with --apply.
2. Test foundation_local_origin_commands using UserScratch + a newly scaffolded local in a nested selected workspace member with no installed packages. Run every command against the member, assert the root remains untouched, and verify persisted member node spelling. Snapshot directory bytes before and after each rebase mode and check both stderr empty and JSON parse as one document. Then ask first question below -> q-1, new metadata only, about and about_sha256 absent; ensure preserved manifest prefix and unchanged intent identity. Ask with --about refuses leaving snapshot unchanged. Check questions lists q-1 open; answer q-1 changes digest. Keep existing bound rebase and question tests separate.
```text
change rebase local-demo --apply --json
change ask local-demo "Must payouts retry?"
change ask local-demo "Which origin?" --about spec://org.example/payments/FEAT-004#DELIVERY
```
3. Change only the start-tag status from spec/done to impl/done on `PROP-071#CHANGE-REBASE`, `PROP-071#CHANGE-QUESTIONS`, `PROP-071#CHANGE-LOCAL-ORIGINS` in the listed PROP files.

**Not in this entry.** Changing bound capture or question serialization, or opening informational no-op as a warning.

Entries that write `crates/vibe-cli/src/commands/change/rebase.rs`, `crates/vibe-cli/tests/foundation_local_commands.rs`, `vibevm/vibespecs/common/PROP-071-change-bindings-and-closure.xml`, `crates/vibe-cli/src/commands/change/ask.rs`, `crates/vibe-cli/src/commands/change/questions.rs`, `crates/vibe-cli/src/commands/change/answer.rs` run one after another.
