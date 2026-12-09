##subagent-quiet-clause

Do NOT run the repository boot sequence (`CLAUDE.md`, `AGENTS.md`, `GEMINI.md`, `vibevm/vibespecs/boot/**`). Read ONLY the files named in this packet and the source/test files inside your Write area (plus read-only inspection of `crates/vibe-wt/src/slots.rs`, `crates/vibe-wt/src/ops_promote/journal.rs`, `crates/vibe-wt/src/git/` for existing crate patterns).

# Mode 3 Bounded Executor Packet — `WTF-01` (`crates/vibe-wt` Family Store, Locking, Pending Intents & Reconciliation)

- **Campaign:** `worktree-family-2026-12`
- **Entry:** `/data/git/vibevm/campaigns/worktree-family-2026-12/entries/WTF-01.md`
- **Frozen Contract:** `/data/git/vibevm/campaigns/worktree-family-2026-12/CONTRACT.md`
- **Branch:** `wtf/WTF-01` (branched from `f1a85708f`)
- **Write Area (EXCLUSIVE):**
  - `crates/vibe-wt/src/lib.rs`
  - `crates/vibe-wt/src/family/**` (NEW modules)
  - `crates/vibe-wt/tests/wtf_family_store.rs` (NEW integration suite)
- **Zero edits outside your Write Area!** Do NOT touch `Cargo.toml`, `ops_switch.rs`, `ops_merge.rs`, `ops_remove.rs`, `cli/**`, or `crates/vibe-cli/**`.

## Standing Rules Binding This Task
1. **No AI attribution:** Never add `Co-authored-by`, `Co-authored-with`, or any AI/tool mention in commits, code, or comments.
2. **Conventional Commit, unpushed:** Make ONE clean, atomic Conventional Commit on branch `wtf/WTF-01` (e.g. `feat(vibe-wt): add concurrent versioned worktree family store and reconciliation`). **NEVER run `git push`.**
3. **Strict conform, `#![deny(unsafe_code)]`, and feature parity:**
   - Every new file in `crates/vibe-wt/src/family/**` MUST stay **strictly `< 350` lines** (`lib.rs` `< 150`, `tests/wtf_family_store.rs` `< 550`).
   - Every new module in `crates/vibe-wt/src/family/**` MUST carry `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-FAMILY")` and compiling doc examples on public items.
   - Zero `unsafe`, zero new Cargo dependencies, zero direct `std::env::var` reads (`conform` `ambient-env` rule!).
   - Must compile and pass tests cleanly under BOTH default features AND `--no-default-features` AND `cargo check -p vibe-cli --bin vibe`.
4. **Reuse proven crate idioms:**
   - Persistent ordinary `<git_common_dir>/vwt/family.lock` (never unlinked/truncated/replaced, symlink/reparse check on lock and parent dir) using safe `std::fs::File::try_lock()` with bounded monotonic backoff (10, 20, 40, 80, 100 ms up to 2 s deadline).
   - Durable atomic write following `crates/vibe-wt/src/ops_promote/journal.rs`: `NamedTempFile::new_in → write_all → sync_all → persist` + Unix parent `sync_dir`.
   - Exact previous-bytes SHA-256 (`prev_sha256`), monotonic `revision: u64`, never-reused `next_id: u64`, stable `rainbow_slot: u64`, strict graph invariant validator, NEVER resetting corrupt/malformed/unknown-schema JSON to empty!
   - Strict raw-byte NUL `git worktree list --porcelain -z` parser diagnosing/refusing non-UTF-8 paths in v1 rather than silently lossy-decoding them.

## Required Reading (Read These First)
1. `/data/git/vibevm/campaigns/worktree-family-2026-12/CONTRACT.md`
2. `/data/git/vibevm/campaigns/worktree-family-2026-12/entries/WTF-01.md`

## Verification Gates (ALL MUST EXIT 0 BEFORE COMMIT)
1. `cargo fmt -p vibe-wt -- --check`
2. `bash tools/cargo-test-ran.sh -p vibe-wt --lib wtf_`
3. `bash tools/cargo-test-ran.sh -p vibe-wt --no-default-features --lib wtf_`
4. `bash tools/cargo-test-ran.sh -p vibe-wt --test wtf_family_store wtf_`
5. `cargo test -p vibe-wt`
6. `cargo test -p vibe-wt --no-default-features`
7. `cargo check -p vibe-cli --bin vibe`
8. `cargo clippy --no-deps -p vibe-wt --tests -- -D warnings`
9. `cargo clippy --no-deps -p vibe-wt --no-default-features --tests -- -D warnings`
10. `cargo xtask fs-guard check`
11. `cargo xtask conform check`

If any ambiguity or blocker arises, STOP and ask via `orca orchestration ask` before committing.

## Completion Report
When all 11 gates exit 0 and your single commit is clean (`git status --short` empty, nothing pushed), call `worker_done` summarizing: commit SHA, exact line counts of every modified/new file, key public API signatures exposed in `vibe_wt::family` for `WTF-02a`/`WTF-02b`, and gate counts.

Placement: this machine (local), the user named it.
