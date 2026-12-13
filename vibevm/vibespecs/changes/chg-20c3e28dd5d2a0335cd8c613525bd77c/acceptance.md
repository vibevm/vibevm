# Acceptance — `vwt-ux-2026-12` (`chg-20c3e28dd5d2a0335cd8c613525bd77c`)

1. **Borrowing Safety, Leases, 24h Cache-Free Trash & `R9` Source `mtime` Sync:**
   - Hydrating a donor whose `target` is a directory symlink skips duplicating the symlink in `auto`/`copy`/`reflink`/`hardlink` modes with a warning so builds in child worktrees never overwrite `main`'s binary (`C2`), while `remove` refuses (and `merge` retains the folder) when a surviving worktree holds an incoming symlink into the target (`C1`).
   - `remove` and `merge` auto-cleanup retain non-cache user files (such as `.env.local`) in trash for `24h` by default, immediately evict confirmed regenerable caches (`CACHEDIR.TAG`, hydrated symlinks with saved `readlink`, strict dependency dirs without `.env*`/tracked files), print saved non-Git files in live and `--dry-run` output, inject `VWT_SLOT`/`VWT_PORT_OFFSET` into `pre/post_remove` and `pre/post_merge` before releasing the slot (`L1`), cancel active background hook runs on removal (`L2`), and enforce `<common>/vwt/leases/<id>.json` against concurrent `vibe agent +wt=<same>` and destructive operations (`L3`).
   - `merge --rebase --squash` executes `squash -> rebase` without intermediate-commit conflicts or leaked snapshot commits; `remove` on an unmerged branch without `-D` preserves the branch and prints commit count, local remote-tracking status, reopen command, and delete command (while `remove -D` exits non-zero if branch deletion fails); and Cargo worktree creation with hydrated `target/CACHEDIR.TAG` syncs donor `mtime` onto clean identical tracked regular files and refreshes the Git index (`R9`).

2. **Unified CLI Grammar, Flags, Selectors, Help & Entry-Point Parity:**
   - Top-level `diff`, `squash`, `rebase`, `advance` (updating checked-out destination worktrees cleanly via `read-tree -m -u`), `publish`, `swap`, `move` and subcommand groups `shell init`, `hooks approved|approve|revoke`, `family sync`, `trash restore` work with human output by default while legacy `step *`, `shell-init`, `approvals *`, and `syncdb` remain hidden compatible synonyms.
   - `--hooks foreground|background|wait` (`--background`, `--wait-hooks`), `--purge-now`, `--wait-trash`, `--wait-holders <TIME>`, and `--confirm-kill` (separate from `-y`) operate orthogonally; `@` resolves to the current worktree everywhere; `id:`/`branch:`/`path:` selectors resolve unambiguously; `family` prints real port `slot` alongside node `id`; primary non-bare worktree exposes virtual `slot = 0`.
   - Borrowed `+merge` prompts interactively with `keep: true` and fails before agent start in non-TTY/CI; `+wtui +simple` and `.bare` `is_primary` traps are eliminated; user proxy/CA configuration and `--json --quiet` / JSON error parity match across `vwt` and `vibe wt`.

3. **Operations Journal, 6-Verb `vwt undo`, `vwt status` & Unified Errors:**
   - `<common>/vwt/ops-journal.jsonl` and unified `refs/vwt/backup/...` (with `[undo] history` GC in `prune`) back `vwt undo [--list | <id> | --dry-run]` and `vwt trash restore` across `squash`, `rebase`, `advance`, `swap`, `remove`, and `merge`, refusing whenever new commits, dirty edits, or path/slot collisions would be overwritten.
   - `vwt status` and bare `vwt` in TTY report worktree state, slot, hooks, lease, resources, sleep, build owner, lifetime, and a single-source next-step hint; all CLI/TUI errors render *what failed -> why -> valid command* with zero `spec://…` leaks.

4. **Lifetimes, Sleep/Wake, Declarative Resources, Honest `df` & `doctor` Leak Detector:**
   - `--until` worktree lifetimes (`merged`, `agent-exit`, `pr-closed`, `<duration>`, `manual`, user-only `[lifetime] default` & `auto_prune`) surface in `status`/`list` and drive `vwt prune` with actionable block diagnostics.
   - `vwt sleep [--dry-run]` and `vwt wake` (plus auto-wake on `vwt switch` and user-only `sleep_after`) safely evict and re-hydrate confirmed caches while preserving `.env*` and dirty files.
   - Approval-gated `[[resource]]` (`up`, `down`, `check`) runs in lifecycle order, quarantines slots with unreleased resources on `down` failure until `vwt resources down` succeeds, and surfaces in `vwt resources status` and `--dry-run`.
   - `df` reports occupied, unique, sleep-reclaimable, deduplicated external build targets, and rustc-version drift (`R4`), and `doctor` reports build owner (`R1`), network route, and all 7 leak classes (`H6`) read-only with remediation commands.

5. **Repository Quality Gates:**
   - Every modified/added `.rs` file stays strictly `< 600` physical lines; all unit, integration, and doc tests, `cargo fmt --all -- --check`, `cargo xtask fs-guard check`, `cargo xtask conform check` (zero new findings), `vibe --offline change check`, and `vibe specmap --check --with-change` pass.
