# VSDD-REVIEW-CLI-MCP-1

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** The nested review command and visible diff alias print one shared report for working-tree or replay input in text, JSON or Markdown.

**Write.** `crates/vibe-cli/src/cli/change.rs`, `crates/vibe-cli/src/commands/change/mod.rs`, `crates/vibe-cli/src/commands/change/review.rs`, `crates/vibe-cli/tests/cli_change_review.rs`, `vibevm/vibespecs/common/PROP-087-change-review-replay-and-coverage.xml`, `vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml`, `crates/vibe-cli/src/composition.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test cli_change_review review_cli_alias_renders_the_same_plan_and_replay`

**Depends on.** `VSDD-REVIEW-DIFF-ENGINE-8`, `VSDD-REVIEW-REPLAY-4`, `VSDD-REVIEW-COVERAGE-S4-7`, `VSDD-FOUNDATION-PREP`, `VSDD-FOUNDATION-CHANGE-OP`, `VSDD-SPECDOC5-READERS`

**Read first.**
- `crates/vibe-cli/src/cli/change.rs`: ChangeSubcommand and public argument structs
- `crates/vibe-cli/src/commands/change/mod.rs`: run, selected, emit
- `crates/vibe-cli/src/commands/change/apply.rs`: strict native/dialect plan-only routes
- `crates/vibe-requirements/src/change/review/mod.rs`: review_change
- `crates/vibe-requirements/src/change/review/render.rs`: render_text and render_markdown
- `crates/vibe-trace/src/providers.rs`: HostTraceCoverage
- `crates/vibe-cli/tests/overlay_support/mod.rs`: UserScratch, Overlay, payload constants
- `crates/vibe-cli/tests/cli_check_replay.rs`: two-commit replay fixture

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-COMMAND`, `spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-REPORT`, `spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-POWERED-BY-FOLD`, `spec://org.vibevm.core/vibevm/common/PROP-087#STEP7-PREVIEW`, `spec://org.vibevm.core/vibevm/common/PROP-087#REPLAY-COMMAND`, `spec://org.vibevm.core/vibevm/common/PROP-087#REPLAY-MECHANICS`, `spec://org.vibevm.core/vibevm/common/PROP-087#REPLAY-READS-ONLY`, `spec://org.vibevm.core/vibevm/common/PROP-087#REPLAY-CLOSED-CHANGES`, `spec://org.vibevm.core/vibevm/common/PROP-087#REPLAY-MISSING-REF`, `spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-COMMAND`, `spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-WRITE-NATIVE`. Status: `PROP-087#REVIEW-COMMAND`, `PROP-087#REVIEW-REPORT`, `PROP-087#REVIEW-POWERED-BY-FOLD`, `PROP-087#STEP7-PREVIEW`, `PROP-087#REPLAY-COMMAND`, `PROP-087#REPLAY-MECHANICS`, `PROP-087#REPLAY-READS-ONLY`, `PROP-087#REPLAY-CLOSED-CHANGES`, `PROP-087#REPLAY-MISSING-REF`, `PROP-080#FOLD-COMMAND`, `PROP-080#FOLD-WRITE-NATIVE` become impl/done in this entry.

**Decisions already made.**
- ChangeSubcommand::Review(ChangeReviewArgs) annotated #[command(visible_alias = "diff")]. Required positional id:String; optional --against:String, --with-coverage bool, --format ReviewFormat::{Text,Json,Markdown}, --path defaults dot. Global --json implies Json; if explicit conflicting non-JSON format return usage 2 before reads. No separate root command. Invalid format/arity → exit 2; command refusal → one diagnostic, no report, exit 1; valid report always 0 even if rows refused.
- Baseline file lines: change.rs=58, mod.rs=200, review.rs=new, cli_change_review.rs=new, PROP-087-change-review-replay-and-coverage.xml=44, PROP-080-overlay-operations-and-fold.xml=266. Additional file lines: crates/vibe-cli/src/composition.rs=450. ≤500 changed lines, Rust src <600. specmark::scope! first; annotate implements/verifies with cited URIs; no production unwrap/expect; doctest pub lib.rs items and public traits; cargo fmt, clippy -D warnings; lead regenerates specmap.json.

**Tests and steps.**
1. Add command module with pub(super) fn run(ctx:&Context,args:ChangeReviewArgs)->anyhow::Result<Option<u8>>. Resolve selected workspace once, capture UTC ISO date once, call review_change with injected HostTraceCoverage, print exactly one rendered document (no status banner); text is default, JSON single serialized document, markdown via pure renderer. No additional Git/evidence/plan call here. Ensure global --json conflicts are recognized through ctx.is_json(). Add nested Review to composition::project_preview; keep the conditional Check route already delivered by REPLAY-4 and the Coverage route unchanged.
2. Add `review_cli_alias_renders_the_same_plan_and_replay` using these literal cases:
```
change review chg-0123456789abcdef0123456789abcdef --with-coverage --format json
change diff chg-0123456789abcdef0123456789abcdef --against main --format markdown
change check --against main chg-0123456789abcdef0123456789abcdef
```
3. Use Overlay and local test Git commits with pinned retext (30 minutes→15); change main to 20 without refreshing local delta. Compare working strict --plan-only and review for outcomes and diagnostics (including noncanonical original and stale earlier refusal). Compare review/diff in each format, no extra sections/verdict, --json byte-equal --format json. Keep main pointing to the independent committed 20-minute target; on the local branch restore the fresh canonical 30-minute baseline and original pin after refusal tests. Apply locally, require success and read back 15 minutes; close the named change successfully and verify closure.toml. Only now snapshot source, closure, payload, delta and Git index bytes. Replay against main: stale row, check stale exit 1 but review exit 0, target_oid equals captured main, no proposed diff, no source/payload/index changes. Missing ref, mystery id and dialect replay return one error only; normal supported dialect still uses its patch. Assert preview/refused/already-applied behavior on XML and representable Markdown, with an empty write set returning checked-ok.
4. In `vibevm/vibespecs/common/PROP-087-change-review-replay-and-coverage.xml` replace `status="spec/done"` by `status="impl/done"` only on the opening tags `REVIEW-COMMAND`, `REVIEW-REPORT`, `REVIEW-POWERED-BY-FOLD`, `STEP7-PREVIEW`, `REPLAY-COMMAND`, `REPLAY-MECHANICS`, `REPLAY-READS-ONLY`, `REPLAY-CLOSED-CHANGES`, `REPLAY-MISSING-REF`. Apply the identical replacement in `vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml` only to `FOLD-COMMAND`, `FOLD-WRITE-NATIVE`.

**Not in this entry.** Adding a change readiness verdict, a new top-level review verb or writing to Git.

Entries that write `crates/vibe-cli/src/cli/change.rs`, `crates/vibe-cli/src/commands/change/mod.rs`, `crates/vibe-cli/src/commands/change/review.rs`, `crates/vibe-cli/tests/cli_change_review.rs`, `vibevm/vibespecs/common/PROP-087-change-review-replay-and-coverage.xml`, `vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml`, `crates/vibe-cli/src/composition.rs` run one after another.
