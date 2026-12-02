# VSDD-FOUNDATION-SPEC-FMT-4

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Spec fmt rewrites a whole validated XML or specdoc/5 Markdown batch and, on a late failure, restores only verified replacements or reports residual paths.

**Write.** `crates/vibe-cli/src/commands/spec/fmt.rs`, `crates/vibe-cli/src/commands/spec/fmt/preflight.rs`, `crates/vibe-cli/src/commands/spec/fmt/publish.rs`, `crates/vibe-cli/tests/foundation_spec_fmt.rs`, `vibevm/vibespecs/common/PROP-086-native-sdd-foundation.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test foundation_spec_fmt foundation_fmt_batch_publish && bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe foundation_fmt_batch_publish`

**Depends on.** `VSDD-FOUNDATION-SPEC-FMT-2`, `VSDD-FOUNDATION-SPEC-FMT-3`, `VSDD-SPECDOC5-GRAMMAR`

**Read first.**
- `crates/vibe-cli/src/commands/spec/fmt.rs`: report and rendering.
- `crates/vibe-cli/src/commands/spec/fmt/preflight.rs`: retained inputs.
- `crates/vibe-safefs/src/file/staged.rs`: PreparedFile and CommittedFile.
- `crates/vibe-specdoc/src/md_in.rs`: from_markdown.
- `crates/vibe-specdoc/src/md_out.rs`: to_markdown.
- `crates/vibe-cli/tests/foundation_spec_fmt.rs`: check-mode fixture.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-FMT-CANONICAL`, `spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-FMT-CHECK`, `spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-FMT-COMMENT-LOSS`. Status: `PROP-086#SPEC-FMT-CANONICAL`, `PROP-086#SPEC-FMT-CHECK`, `PROP-086#SPEC-FMT-COMMENT-LOSS` becomes impl/done in this entry.

**Decisions already made.**
- Use from_markdown/to_markdown for MD; comments [] regardless of XML-like text in Markdown. Never write check mode or a byte-identical file. Diagnostic format-would-drop-comments for write with unapproved loss: message "formatting {path} would drop XML comments"; fix "run vibe spec fmt with --allow-comment-loss to drop the listed comments". List each occurrence in files even on refusal. Global write failure = refused with all written flags false; never describe partial output as a successful batch or imply an unrestored file is back to its original bytes. List exact unresolved paths in diagnostics.
- Baseline file lines (0 = new): crates/vibe-cli/src/commands/spec/fmt.rs (0), crates/vibe-cli/src/commands/spec/fmt/preflight.rs (0), crates/vibe-cli/src/commands/spec/fmt/publish.rs (0), crates/vibe-cli/tests/foundation_spec_fmt.rs (0). Keep src files under 600 lines; maximum 500 changed lines. No production unwrap/expect in gated crates; start each new Rust module with specmark::scope! at the first fact above, annotate public functions with #[spec(implements = URI)] and tests with verifies. Compiled doctests for public lib.rs items and public traits; cargo fmt, clippy -D warnings; lead regenerates specmap.json.

**Tests and steps.**
1. Complete preflight for all files, including Markdown. Stage ALL changed outputs and rollback copies of all retained preimages through prepare_in before first rename. Preserve original mode. Recheck all admitted paths, identities, bytes and source selection against held snapshot immediately before any publication. Commit in normalized byte order, remember CommittedFile receipts. On later failure restore retained originals in reverse order only after matches_current; never clobber foreign replacement; also handle an error carrying a just-published receipt before unwinding earlier commits. Use bounded cooperative identity recheck before restoring by held rename, not hostile-writer atomic CAS. If safe restoration or guarded cleanup is unavailable (in particular remove_child_expected on POSIX), preserve affected names, never blindly unlink, and report exact residual paths and the failing operation. Make a deterministic pre-publish hook a private function parameter in publish_batch, no environment failpoint. Write success outputs only rewritten paths; JSON file flags true only for completed commits. No filesystem side effects from --check.
2. Test foundation_fmt_batch_publish with UserScratch: 33 changed siblings in one directory (all 66 stages live before commit), a canonical no-op, later invalid XML or comment loss leave every byte untouched. Allow loss succeeds and lists exact dropped locations. Mixed XML/Markdown rounds trip and second --check is clean; compare inode/mtime of untouched file where supported. Add a unit test with same filter stem for injected failure at second replacement, verify original bytes restored for still-owned earlier replacements and same-byte foreign replacement preserved; explicitly check names reported when restoration/cleanup cannot be proved on POSIX. Run that libtest via cargo-test-ran.sh -p vibe-cli --bin vibe foundation_fmt_batch_publish as a separate focused gate. Literal Markdown and command:
```text
# Payments {#root}

## Pay {#PAY kind=req}

spec fmt --allow-comment-loss a.xml b.md
```
3. Change only the start-tag status from spec/done to impl/done on `PROP-086#SPEC-FMT-CANONICAL`, `PROP-086#SPEC-FMT-CHECK`, `PROP-086#SPEC-FMT-COMMENT-LOSS` in the listed PROP files.

**Not in this entry.** Format migration, global crash recovery or writes to dependency trees.

Entries that write `crates/vibe-cli/src/commands/spec/fmt.rs`, `crates/vibe-cli/src/commands/spec/fmt/preflight.rs`, `crates/vibe-cli/src/commands/spec/fmt/publish.rs`, `crates/vibe-cli/tests/foundation_spec_fmt.rs`, `vibevm/vibespecs/common/PROP-086-native-sdd-foundation.xml` run one after another.
