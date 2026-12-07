# Entry `VWT-05b` — `crates/vibe-wt` Hooks, Commands, Trash Drain, CLI & `[[bin]] vwt`

- **Milestone:** M3 (Worktree Manager Commands & Binary) · **Wave:** 3 · **Depends on:** `VWT-05a` (100% disjoint from `VWT-04`!)
- **Live `specmark` Anchor (Waves 1–5):** `spec://org.vibevm.core/vibevm/common/PROP-074#OVERRIDE-CONTROLS`
- **MANDATORY Reference Consultation:** Consult `campaigns/vwt-reflink-vibedeps-2026-12/WORKTRUNK-REFERENCE.md` §1 & §2 for EVERY command (`switch`, `remove`, `prune`, `merge`, `list`, `df`, `for-each`, `approvals`, `ApprovedHookPlan`, `ops_trash`). **NEVER copy code from Worktrunk.**
- **Owned Write Area:**
  - `crates/vibe-wt/Cargo.toml` (add `[[bin]] name = "vwt"`)
  - `crates/vibe-wt/src/{lib.rs, hooks.rs, ops_switch.rs, ops_remove.rs, ops_trash.rs, ops_merge.rs, ops_inspect.rs, cli.rs, main.rs}`
  - `crates/vibe-wt/tests/**` (comprehensive standalone E2E suite)

## Exact Scope & API Contract (Every File ≤ 600 LOC, Zero `.unwrap()`/`.expect()` in `src/`)
1. **`hooks.rs` (Compile-Time TOCTOU-Safe `ApprovedHookPlan`):**
   - Phases: `pre-switch`, `post-switch`, `pre-init`, `post-init`, `pre-merge`, `post-merge`, `pre-remove`, `post-remove`.
   - Opaque `ApprovedHookPlan` constructible ONLY via `HookPlan::approve(...)` / `ApprovedHookPlan::empty()`: reads `.vwt.toml` once at command gate, validates raw template strings against `approvals.toml`, fails closed on non-TTY, `--yes` is ephemeral one-shot (never writes `approvals.toml`), scrubs `INHERITED_GIT_PATH_VARS` before spawning hooks.
2. **`ops_switch.rs` (`init` & `switch`):**
   - `vwt init [--link-mode] [--from] [--dry-run] [--json]`: works cleanly inside ANY externally created worktree (Orca setup hook, `git worktree add`, bare or normal clone) — allocates slot, hydrates `.worktreeinclude`/`.vwt.toml`, writes `.env.vwt`, runs approved hooks.
   - `vwt switch [-c|--create] [--base <ref>] [--path <dir>] [--clobber] [--link-mode] [--no-init] [-x|--execute <cmd> -- <args...>] [--no-cd] [--json] <branch|path>`:
     - Shorthands `^` (default branch), `@` (current worktree), `-` (previous via `<common>/vwt/switch-history.json`).
     - Branch-first then path resolution; trailing slash stripped; `--path` refuses overlapping `git_common_dir` or existing worktrees; `--clobber` atomically renames blocking non-worktree path to `<path>.bak.<timestamp>` (never deletes!); no destructive branch rollback on failed `git worktree add`; direct TTY `-x` spawn + `withdraw_missing_cd_target()`.
3. **`ops_trash.rs` (No-Follow / Junction-Safe Deletion + Single-Drain Serialization — Gate F P1-2!):**
   - `remove_tree_nofollow(path: &Path)`: NEVER follows symlinks or Windows NTFS junctions at root or below! (Unix: `openat(..., O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC)` or `symlink_metadata()` leaf unlink before dir recursion; Windows: detects reparse points via `symlink_metadata().file_type().is_symlink()` / `FILE_ATTRIBUTE_REPARSE_POINT` and unlinks junction without recursing into target!).
   - Trash staging `<common>/vwt/trash/<reg_id>-<epoch>` + single-drain serialization via `<common>/vwt/trash.lock` (`vwt internal _drain-trash`) + current-worktree empty placeholder dir + delayed `rmdir`.
4. **`ops_remove.rs` (`remove` & `prune`):**
   - **All 6 unconditional safety gates re-checked right before rename:**
     1. Ownership backlink (`<path>/.git` ↔ `<common>/worktrees/<id>` — `--force` never skips!)
     2. Locked on disk (`<git_dir>/locked` — `--force` never overrides!)
     3. Main worktree guard
     4. Nested worktree guard (`BTreeSet` range check — `--force` never skips!)
     5. Default branch guard (unless `-D`)
     6. Dirty worktree check — with `--force`, commits dirty tree via temp index into `refs/vwt-backup/<branch>` FIRST (refusing removal if backup fails!).
   - Stops `git fsmonitor--daemon` BEFORE rename (prevents Windows directory handle lock!).
   - Unlinks ONLY single `<common>/worktrees/<id>` (NEVER repo-wide `git worktree prune`!).
   - `vwt prune [--dry-run] [--min-age <dur, default 1d>] [--foreground] [--json]` uses 6-tier integration + min-age guard + reclaims `VWT_SLOT`!
5. **`ops_merge.rs` (`merge`):**
   - Pre-flight: no op in progress (`MERGE_HEAD`/rebase/cherry-pick/revert/bisect), no unmerged paths (`diff-files --diff-filter=U`), clean tree (or `--squash` with `refs/vwt-backup/<branch>` safety commit — NO LLM bloat!), stale-local-target check vs upstream.
   - Optional `--rebase` (`--no-update-refs`).
   - Safe local target advance: non-overlapping dirty file check on target worktree + CAS `update-ref` + `git -c submodule.recurse=false read-tree -m -u <old> <new>` + CAS rollback on sync failure.
   - Preserves worktree under all 6 safety conditions (`--keep`, on_target, primary, locked, nested, default_branch).
6. **`ops_inspect.rs` (`list`, `df`, `for-each`, `approvals`) + `cli.rs` + `main.rs`:**
   - `vwt list [--all] [--json]` (with `Tri` absent/null/known JSON, slot, base, dirty, ahead/behind, integration status, link mode).
   - `vwt df [--all] [--json]` (apparent vs physical CoW blocks).
   - `vwt for-each -- <argv...>` (direct argv, scrubbed git env, JSON context on stdin).
   - `vwt approvals <list|add|clear>`.
   - Standalone `[[bin]] vwt` + clean `pub fn run_cli(...)` / `WtEngine` library API for `vibe-cli`.

## Verification (Fail-Before / Pass-After)
- `rustfmt --edition 2024 --check crates/vibe-wt/src/**/*.rs crates/vibe-wt/tests/**/*.rs`
- `bash tools/cargo-test-ran.sh -p vibe-wt` (full E2E tests covering normal & `.bare/` repos, Orca-style external `vwt init`, `switch` `^`/`@`/`-`/`--clobber`, all 6 removal gates + `refs/vwt-backup`, **no-follow trash drain preserving symlinked target dir contents!**, `prune` squash-merge + `--min-age`, `merge` CAS & rollback, `ApprovedHookPlan` non-TTY refusal, `list --all --json`, `df`, `for-each`, `shell-init`!)
- `cargo xtask specmap && cargo xtask specmap --check && cargo xtask conform check` (0 new findings)
