# VSDD-FOUNDATION-SPEC-FMT-3

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** A guarded staged file can be committed once through its held directory or discarded without claiming a foreign file.

**Write.** `crates/vibe-safefs/src/file.rs`, `crates/vibe-safefs/src/file/staged.rs`, `crates/vibe-safefs/src/file/staged_cases.rs`, `crates/vibe-safefs/src/lib.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-safefs --lib foundation_staged_publication && bash tools/cargo-test-ran.sh -p vibe-safefs --doc && cargo xtask conform check`

**Depends on.** none

**Read first.**
- `crates/vibe-safefs/src/file.rs`: create_unique_stage_mode, refuse_unpublishable_destination.
- `crates/vibe-safefs/src/file/create_new.rs`: exclusive stage and held hard_link no replacement.
- `crates/vibe-safefs/src/file/owned.rs`: OwnedFileReceipt and retained staging handle.
- `crates/vibe-safefs/src/file/identity.rs`: file_identity.
- `crates/vibe-safefs/src/file/project_methods.rs`: held rename, bounded verification.
- `crates/vibe-safefs/src/project.rs`: Pinned.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-FMT-CANONICAL`, `spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-CAS`. No status change.

**Decisions already made.**
- New safe API: pub struct PreparedFile, pub struct CommittedFile; Project::prepare_in(&self,parent:&Pinned,name:&str,bytes:&[u8],mode:Option<u32>) -> anyhow::Result<PreparedFile>. PreparedFile::commit_new(&mut self) and commit_replace(&mut self) -> Result<CommittedFile, CommitFailure>. CommitFailure distinguishes prepublication from published-with-receipt (including any owned stage and residual names); CommittedFile::remove_if_owned reports removed, changed, unsupported or I/O error distinctly, matches_current(&self) -> anyhow::Result<bool>. Stage holds name, held parent, open file identity and expected bytes/mode so rollback never relies on text equality. Expose via lib.rs. Never use Windows-only journal rename helpers on Linux.
- Baseline file lines (0 = new): crates/vibe-safefs/src/file.rs (267), crates/vibe-safefs/src/file/staged.rs (0), crates/vibe-safefs/src/file/staged_cases.rs (0), crates/vibe-safefs/src/lib.rs (84). Keep src files under 600 lines; maximum 500 changed lines. No production unwrap/expect in gated crates; start each new Rust module with specmark::scope! at the first fact above, annotate public functions with #[spec(implements = URI)] and tests with verifies. Compiled doctests for public lib.rs items and public traits; cargo fmt, clippy -D warnings; lead regenerates specmap.json.

**Tests and steps.**
1. Create file/staged.rs over create_unique_stage_mode: replace the restarting 0..64 name pool with a process-wide atomic sequence plus pid; draw a fresh sequence number on each create_new attempt, retry boundedly on AlreadyExists only. Retain the reserved staging prefix and no-follow mode checks. Put compiled examples on each new public type including the PreparedFile, CommittedFile and CommitFailure declarations in staged.rs, covering preparation, commit and ownership inspection (conform.toml gated_pub_doctest). Write, flush, set mode and sync before returning. Track stage and final ownership independently; validate held file identity of directory entry before rename, cleanup or reversal. Use held no-replace hard_link for commit_new and held directory rename over an admissible regular destination for commit_replace. After successful rename hand ownership receipt to caller, before any fallible post-check; on post-link failure make owned final recoverable or unwind immediately. Explicit cleanup handles late errors before Drop: recheck retained identities; for late removal of published entries use native guarded removal where supported. On POSIX Unsupported report residual paths rather than performing check-then-unlink as a substitute. Report any surviving stage too; Drop is best effort, never evidence of recovery. The bound is cooperative, not adversarial CAS. Never remove lock or target by ambient joined path.
2. Add foundation_staged_publication: at least 66 stages under the same held directory stay live with distinct names even with an occupied candidate; commit/discard them and verify foreign occupants survive; verify target absent until commit; raced-in occupant is byte-identical below yet commit_new refuses, leaves stranger intact; failed second publish can discard first only if receipt still matches. Swap in same-byte different inode between publish and cleanup; retain it. Stage under parent later replaced by symlink must not land outside the held root. Inject stage cleanup failure after link. Assert receipt survives; check exact bytes and native owned cleanup or truthful residual paths on POSIX. An identity mismatch never licenses deletion.
```text
first.xml
second.xml
same bytes
```

**Not in this entry.** Batch admission, fold, process locking, journal protocols or claiming hostile-writer atomic compare-and-swap.

Entries that write `crates/vibe-safefs/src/file.rs`, `crates/vibe-safefs/src/file/staged.rs`, `crates/vibe-safefs/src/file/staged_cases.rs`, `crates/vibe-safefs/src/lib.rs` run one after another.
