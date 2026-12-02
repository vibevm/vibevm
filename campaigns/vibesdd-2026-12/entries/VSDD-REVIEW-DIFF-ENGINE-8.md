# VSDD-REVIEW-DIFF-ENGINE-8

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Text and Markdown render the same review document, with unavailable bases, refusals and structural-only moves distinguishable in a pull request.

**Write.** `crates/vibe-requirements/src/change/review/mod.rs`, `crates/vibe-requirements/src/change/review/render.rs`, `crates/vibe-requirements/src/change/review/render_cases.rs`, `vibevm/vibespecs/common/PROP-087-change-review-replay-and-coverage.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-requirements --lib text_and_markdown_render_diffs_and_snapshot_without_replanning`

**Depends on.** `VSDD-REVIEW-DIFF-ENGINE-9`

**Read first.**
- `crates/vibe-requirements/src/change/review/report.rs`: report types
- `crates/vibe-requirements/src/change/review/diff.rs`: canonical unified diff bytes
- `crates/vibe-requirements/src/coverage/query.rs`: coverage snapshot text line and null spelling

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-TEXT-FORM`, `spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-MARKDOWN-FORM`. Status: `REVIEW-TEXT-FORM`, `REVIEW-MARKDOWN-FORM` become impl/done in this entry.

**Decisions already made.**
- Provide pub fn render_text(report:&ChangeReviewReport)->String and pub fn render_markdown(report:&ChangeReviewReport)->String. Pure serializers, LF lines, final LF, no clock, source or provider. Text header and operations use exactly one space and normative templates. For a non-null empty diff text prints an empty fenced block, Markdown never does. Use a backtick fence of length max(3, longest backtick run in diff+1) so authored text cannot close its own fence. In Markdown escape untrusted inline headings/values as Markdown text and keep source diff literal.
- Baseline file lines: mod.rs=new, render.rs=new, render_cases.rs=new, PROP-087-change-review-replay-and-coverage.xml=44. ≤500 changed lines, Rust src <600. specmark::scope! first; annotate implements/verifies with cited URIs; no production unwrap/expect; doctest pub lib.rs items and public traits; cargo fmt, clippy -D warnings; lead regenerates specmap.json.

**Tests and steps.**
1. Text rows: `<id> <class> <target> outcome=<outcome> code=<code or -> diff=<diff_mode>`, then fenced non-null diff, then `base text unavailable` when appropriate. For each would_drop: `would drop <operation>: <target> missing=<comma-joined names>`; each question: `question <id> state=<state>: <text>`; coverage print snapshot line from coverage then `<address> state=<coverage_state>`. Markdown summary `Target: <target_ref>` plus `Commit: <target_oid>` only when set, `Freshness: <aggregate_freshness>` and `Writable preview: <writable_preview>` on separate lines. Each `## <id> <class> <target>` has `Outcome: <outcome>` and non-null `Code: <code>`, `Old parent: <old_parent or ->`, `Destination parent: <parent or ->` for move, `Destination key: <rename_target>` for rename. Base unavailable wording verbatim; fence only nonempty diff with diff info string. Nonempty ## Would drop and ## Open questions list the same text rows; requested ## Coverage has snapshot and states even if zero rows. No rendered ready/approval fields.
2. Add `text_and_markdown_render_diffs_and_snapshot_without_replanning` using this literal fixture or assertion:
```
change-review: change=shorten target=working-tree freshness=stale writable_preview=unchecked-refused-plan operations=1
op-1 replace spec://org.fixture/alpha/common/SESSION#R outcome=refused code=stale-base diff=two-way
base text unavailable
```
3. Compare exact text above plus trailing newline for refusal; Markdown starts `# Change review — shorten`, includes refused code and unavailable line and no fenced proposal. Table-test zero rows, empty vs absent diff, nonempty diff containing triple backticks, both structural destinations, would_drop missing names, questions and requested empty replay coverage. Replay commit printed only when present.
4. In `vibevm/vibespecs/common/PROP-087-change-review-replay-and-coverage.xml` replace `status="spec/done"` by `status="impl/done"` only on the opening tags `REVIEW-TEXT-FORM`, `REVIEW-MARKDOWN-FORM`.

**Not in this entry.** New lookup logic, verdicts or GitHub network calls.

Entries that write `crates/vibe-requirements/src/change/review/mod.rs`, `crates/vibe-requirements/src/change/review/render.rs`, `crates/vibe-requirements/src/change/review/render_cases.rs`, `vibevm/vibespecs/common/PROP-087-change-review-replay-and-coverage.xml` run one after another.
