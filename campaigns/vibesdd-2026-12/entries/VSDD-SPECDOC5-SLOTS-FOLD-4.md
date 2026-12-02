# VSDD-SPECDOC5-SLOTS-FOLD-4

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** The same canonical Markdown baseline passes both spec fmt --check and native fold byte preflight without a rewrite.

**Write.** `crates/vibe-cli/tests/cli_specdoc5_byte_law.rs`, `vibevm/vibespecs/common/PROP-090-specdoc5-reversible-markdown.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test cli_specdoc5_byte_law specdoc5_fmt_fold_byte_law`

**Depends on.** `VSDD-SPECDOC5-SLOTS-FOLD-3`, `VSDD-FOUNDATION-SPEC-FMT`, `VSDD-FOUNDATION-CHANGE-OP`, `VSDD-REVIEW-CLI-MCP`

**Read first.**
- `crates/vibe-cli/tests/change_support/mod.rs`: ChangeWorld::installed, new_change, vibe and change_dir.
- `crates/vibe-cli/tests/cli_change_apply.rs`: native CLI fold invocation.
- `crates/vibe-specdoc/src/md_out.rs`: to_markdown and canonical final blank line.
- `vibevm/vibespecs/common/PROP-090-specdoc5-reversible-markdown.xml`: BYTE-STABLE-LAW and FOLD-MARKDOWN-BASELINES.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-090#BYTE-STABLE-LAW`. Status: the named facts become impl/done in this entry.

**Decisions already made.**
- Drive the freshly compiled binary for both commands via the same UserScratch. Compare exact bytes, not timestamps. Use an existing bound change, no network. Change/operation creation is setup; the assertion concerns the two byte-stability gates.
- Budget ~100 changed lines. Baseline wc -l, in Write order: new, 66. Keep Rust src files below 600 lines; scope new test files with specmark::scope! at the tested fact plus a verifies edge on the test. Public functions use #[spec(implements = fact URI)]; compiled doctests on public lib.rs items and public traits. No production unwrap/expect in gated crates. cargo fmt; clippy -D warnings; specmap.json regeneration is lead-only.

**Tests and steps.**
1. Add `specdoc5_fmt_fold_byte_law`: with `mod common; mod change_support;` create a ChangeWorld::installed() and its new_change(). Write common/D.md under current_specs_root using this literal followed by two LF, and retain its bytes. Assert it is exactly to_markdown(from_markdown(input)).
~~~~markdown
## Rule {#R kind=req}
@status:spec/done

\@status:literal

```text
@relates:literal
```
~~~~
2. Use w.vibe on `spec fmt --check common/D.md`, require success and unchanged bytes. Set up `change op retext --change eu-payouts --target spec://org.consumer/demo/common/D#R --body Revised --pin` and require exit zero; Capture the created operation id, baseline and change files. Require `change apply eu-payouts --plan-only --json` exit 0; its plan must contain exactly that operation with target `spec://org.consumer/demo/common/D#R`, outcome `apply`, null code and no refusal diagnostic. On identical bytes require `change review eu-payouts --json` reports `writable_preview=checked-ok` and the same operation/target/outcome. Check snapshots unchanged after each call. The `vibe-fold-plan/1` protocol has no writable_preview field (PROP-087#STEP7-PREVIEW); read that field from the companion review, not the plan. Append one redundant empty line to the original baseline: fmt --check now exits 1 and leaves bytes intact; plan-only must exit 1 with exactly that same operation/target, outcome `refused`, code `fold-would-reformat` and matching diagnostic, not an unrelated or earlier refusal. Review on those same bytes must report `writable_preview=checked-refused` for that target/code (not `unchecked-refused-plan`). Keep the original pin because the parsed IR is unchanged; after each read-only command compare the baseline including the extra LF and the unchanged change files against snapshots.
3. Change only the named fact opening tags from `status="spec/done"` to `status="impl/done"`: `vibevm/vibespecs/common/PROP-090-specdoc5-reversible-markdown.xml`: BYTE-STABLE-LAW.

**Not in this entry.** Teaching fmt to rewrite automatically or adding a second preview engine.

Entries that write `crates/vibe-cli/tests/cli_specdoc5_byte_law.rs`, `vibevm/vibespecs/common/PROP-090-specdoc5-reversible-markdown.xml` run one after another.
