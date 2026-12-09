##subagent-quiet-clause

Do NOT run the repository boot sequence (`CLAUDE.md`, `AGENTS.md`, `GEMINI.md`, `vibevm/vibespecs/boot/**`). Read ONLY the files named in this brief and the crates you inspect. Make ZERO edits to product/source files — this is a strictly read-only Mode 1 audit!

# Mode 1 Scout 1 — Family Store, Concurrency Locking & Parent→Child Dirty Transfer

- **Campaign:** `worktree-family-2026-12`
- **Write ONLY this report:** `/data/git/vibevm/campaigns/worktree-family-2026-12/audit/raw/scout-1-family-store-and-git.md`
- **Read first:**
  - `/data/git/vibevm/campaigns/worktree-family-2026-12/VISION.md`
  - `/data/git/vibevm/campaigns/worktree-family-2026-12/audit/SCOPE.md`
  - `/data/git/vibevm/campaigns/worktree-family-2026-12/audit/BASELINE.md`

## Audit Questions (Line-Cited Evidence Required)
1. **Existing locking, atomic file writes, and `<git_common_dir>` state in `crates/vibe-wt`:**
   - Inspect `crates/vibe-wt/src/slots.rs` (and `slots/`), `ops_trash.rs`, `git/audit.rs`, `git/mod.rs`, `crates/vibe-wt/Cargo.toml`.
   - How does `vibe-wt` currently acquire exclusive file locks without `unsafe` (`#![deny(unsafe_code)]`) on Linux, macOS, and Windows? Does it use Rust std `File::lock` / `try_lock`, `O_CREAT|O_EXCL` lockfiles, or something else?
   - Where do `slots.json`, `audit.jsonl`, and lock files live today? Propose the exact path (`<git_common_dir>/vwt/family.json` + `family.lock`), schema (with `schema`, `revision: u64`, `prev_sha256`, `next_id`, `nodes` including `rainbow_slot`), lock wait/backoff/timeout semantics, CAS retry loop, atomic temp-file + `sync_all` + rename, and self-healing reconciliation with `git worktree list --porcelain -z`.
2. **Exact Git mechanics for read-only parent → child dirty transfer (default vs `--no-stash`):**
   - Inspect `crates/vibe-wt/src/ops_switch.rs`, `git/mod.rs`, `hydrate.rs`, `crates/vibe-reflink/src/lib.rs`.
   - Verify the exact sequence of Git plumbing commands to copy parent's:
     a. staged tracked changes (index vs `HEAD`),
     b. unstaged tracked changes (worktree vs index),
     c. untracked non-ignored files (`git ls-files --others --exclude-standard -z` copied via `vibe-reflink` / safe copy),
     into the new child worktree **WITHOUT modifying the parent worktree, parent index, or `refs/stash`**!
   - Check how binary files, deleted files, renames, executable bit (`+x`), symlinks, empty directories, and submodules behave under temp `GIT_INDEX_FILE` + `git diff --binary` / `git apply` vs `git checkout-index` / `git read-tree`. Identify the cleanest, most faithful, cross-OS (Linux + macOS + Windows) plumbing sequence!
   - Check how `ops_switch.rs` interacts with `hydrate_worktree` (`.worktreeinclude` gitignored artifacts) so dirty transfer and CoW hydration never clash or overwrite each other (what order should they run in?).
3. **`vibe-wt` module & conform budget:**
   - Check `crates/vibe-wt/src/lib.rs`, `ops_switch.rs` (538 lines!), `ops_merge.rs`, `ops_remove.rs` line counts and `conform.toml` rules (`ambient-env`, `fs-guard`, `< 600` lines).
   - Recommend the exact new module tree (`crates/vibe-wt/src/family/{mod.rs,store.rs,lock.rs,transfer.rs,render.rs}` etc.) keeping every file well below 600 lines and compiling cleanly under both default and `--no-default-features`.

## Output Format
Write a concise, line-cited Markdown report to `/data/git/vibevm/campaigns/worktree-family-2026-12/audit/raw/scout-1-family-store-and-git.md` separating **Observed (line-cited)** from **Proposed Design** and **Open Risks**. When finished, call `worker_done` with `reportPath`.

Placement: this machine (local), the user named it.
