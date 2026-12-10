##subagent-quiet-clause

# Mode 1 Cold Skeptic — Hazards, Security, Concurrency, Windows Handles, & Regression Audit (Cycle D2)

- **Campaign:** `vibevm-jsonslug-integration-2026-12`
- **Pinned Revision:** `8bc85bde792b1e22c314c227f1d94edb3689ed7a` (`8bc85bde7`)
- **Mode:** Strictly read-only adversarial audit. Do NOT modify any repository source files, do NOT run `cargo build` or `cargo test`, and do NOT commit.
- **Output Path (ONLY file you may write):** `/data/git/vibevm/campaigns/vibevm-jsonslug-integration-2026-12/audit/raw/cold-skeptic.md`

## Files to Inspect (Read-Only)
1. `/data/git/vibevm/campaigns/vibevm-jsonslug-integration-2026-12/VISION.md`
2. `crates/jsonslug/src/{platform/mod.rs,platform/unix.rs,platform/windows.rs,store/open.rs,store/import.rs,store/transaction.rs,projection/publish.rs,daemon/options.rs,daemon/client.rs,daemon/direct.rs,daemon/pool.rs,daemon/dispatch.rs}`
3. `crates/vibe-wt/src/family/{store.rs,model.rs,journal.rs,lock.rs,reconcile.rs,remove_plan.rs,remove_exec.rs}`
4. `crates/vibe-wt/src/{ops_remove.rs,ops_remove/prune.rs,ops_merge.rs,ops_switch.rs,ops_switch/child.rs}`
5. `crates/vibe-cli/src/commands/workspace_tui/{tui_store/dir_meta_cache.rs,dir_prober/mod.rs,dir_prober/phase_a.rs,worktrees/inventory.rs,worktrees/actions.rs,search_everywhere.rs,search_worktrees.rs,search_providers.rs,shell.rs}`

## Adversarial Hunt — Severity-Ranked Findings (CRITICAL / HIGH / MEDIUM) + Concrete Mode 3 Witnesses

Hunt ruthlessly for every way Cycle D2 can break in production, under concurrency, on Windows, in sandboxes, or in CI tests. For EVERY finding, cite exact `file:line`, explain the failure mechanism, prescribe the exact invariant/contract fix, and name a concrete Mode 3 verification witness!

Focus on these six high-risk surfaces (and report anything else you uncover):

1. **Repo Directory Permissions & Read-Only Checkouts (`<git_common_dir>/vwt/` vs `jsonslug` privacy gate):**
   - Does `jsonslug`'s `parents(path, true)` (`0700` check on DB parent directory) break on real Git repos where `.git/vwt/` already exists with `0755`/`0775` (created by `WTF-01` or `git`) or under a group-writable shared repo, or on read-only repos when `vwt list` / `vwt family` runs?
   - What happens if `vwt` runs inside a repo where `<git_common_dir>` is read-only or owned by another user (e.g. root-owned test fixture or mounted volume)?

2. **Concurrent Legacy Migration Race (`family.json` → `family.db`, `dir_meta_cache.json` → `workspace.db`) & Hand-Edited JSON:**
   - What happens if two `vwt` processes run simultaneously when legacy `family.json` exists and `family.db` does NOT exist yet? Could one initialize an empty DB and overwrite legacy `family.json` with its shadow projection before the other imports it?
   - What if a user or external tool hand-edited legacy `family.json` or an existing shadow `family.json`? How does `projection_sha256` conflict protection interact with `vwt` writes and `vwt syncdb`?
   - Remember: `FamilyDocument` currently has `#[serde(deny_unknown_fields)]`, while `jsonslug` shadow projection adds `"_projection": {...}`! Trace EVERY place that parses `family.json` directly (including legacy readers, tests, `read_bounded`, `vibe-cli`).

3. **Destructive Git Safety, `PendingOp` Crash Recovery, & `jsonslug` `OutcomeUnknown`:**
   - `WTF-01` writes durable `pending` ops BEFORE Git mutations and reconciles crash residue. If `FamilyStore` talks to the `jsonslug` daemon over loopback IPC, what happens on `OutcomeUnknown` (daemon died mid-commit of `reserve_create` or `reserve_remove`)?
   - Does `FamilyStore` still honor atomic compare-and-swap (preventing lost updates between `read` → mutate → `write` across two concurrent `vwt switch --child` or `vwt remove` calls)? Notice: `jsonslug` `set`/`patch`/`del` operate per-item, whereas `FamilyStore` mutations allocate `next_id`, `rainbow_slot`, and `pending` together! Audit whether `FamilyStore` needs a single atomic transaction/CAS (`expected_rev` / `eval_write` / multi-op transaction) or risks split-brain between `next_id` and `nodes`!
   - Verify live Git remains the sole final safety authority before `remove` / `merge` / `prune` — can stale DB state EVER cause silent deletion of dirty files, unmerged commits, or a non-leaf parent?

4. **Windows SQLite Handles, `evict_db` Races, & Repo/Worktree Deletion:**
   - On Windows, an open `family.db` / `family.db-wal` handle held by the long-lived `jsonslug` daemon prevents deleting `<git_common_dir>` (or temp dirs in tests!).
   - What if Process A calls `evict_db` before deleting a repo/temp dir while Process B simultaneously re-opens `family.db`? What about `remove` of a *linked* worktree (which does NOT delete `<git_common_dir>/vwt/family.db`, vs removing/cleaning up the entire repo or test tempdir)?

5. **Test Suite Daemon Storms, Runtime-Dir Isolation, & `DirectMode` Fallback:**
   - Hundreds of `vibe-wt` and `vibe-cli` tests run in parallel. If they default to spawning/connecting to `~/.local/share/.../jsonslug` (the real user daemon!), they will pollute the developer's real `workspace.db`, race on real daemon locks, or leave orphan daemons holding temp dirs open on Windows!
   - Audit how `vibe-wt` and `vibe-cli` resolve `jsonslug` runtime dir and mode in production vs tests, and check whether `crates/jsonslug` itself has any subtle bugs under high-concurrency `DirectMode` WAL contention (`SQLITE_BUSY` / busy_timeout).

6. **TUI Event-Loop Latency, Stale Shadow Reads, & `F1` `FTS5` Edge Cases:**
   - Could `workspace_tui` freeze on startup, keypress, or `F1` typing if `jsonslug` daemon is starting, blocked, or unresponsive?
   - Could `workspace.db` grow unbounded across thousands of visited directories, or could `FTS5` fail to match substring queries like `cli` inside `vibe-cli` or partial branch names like `wal` inside `fix/wal-locks` (remember FTS5 default unicode61 tokenizer splits on punctuation and does prefix matching, NOT arbitrary mid-word substring matching unless handled carefully!)?

Write your complete severity-ranked, line-cited adversarial report to `/data/git/vibevm/campaigns/vibevm-jsonslug-integration-2026-12/audit/raw/cold-skeptic.md`, then finish with a concise summary message.

Placement: this machine (local), the user named it.
