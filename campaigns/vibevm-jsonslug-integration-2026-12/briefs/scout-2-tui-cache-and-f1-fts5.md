##subagent-quiet-clause

# Mode 1 Scout 2 — `vibe-cli` `DirMetaCache` (`workspace.db`), `F1` Search Everywhere `FTS5`, & `vibe wt syncdb` Wiring

- **Campaign:** `vibevm-jsonslug-integration-2026-12`
- **Pinned Revision:** `8bc85bde792b1e22c314c227f1d94edb3689ed7a` (`8bc85bde7`)
- **Mode:** Strictly read-only audit. Do NOT modify any repository source files, do NOT run `cargo build` or `cargo test`, and do NOT commit.
- **Output Path (ONLY file you may write):** `/data/git/vibevm/campaigns/vibevm-jsonslug-integration-2026-12/audit/raw/scout-2-tui-cache-and-f1-fts5.md`

## Files to Inspect (Read-Only)
1. `/data/git/vibevm/campaigns/vibevm-jsonslug-integration-2026-12/VISION.md`
2. `crates/jsonslug/src/{lib.rs,daemon/options.rs,daemon/client.rs,daemon/direct.rs,query/search.rs,store/fts.rs,store/import.rs,projection/publish.rs}`
3. `crates/vibe-cli/Cargo.toml` and `conform.toml`
4. `crates/vibe-cli/src/commands/workspace_tui/{mod.rs,shell.rs,tui_store/mod.rs,tui_store/dir_meta_cache.rs,dir_prober/mod.rs,dir_prober/phase_a.rs,dir_prober/worktree_inventory.rs,dir_prober/tests.rs,worktrees/mod.rs,worktrees/inventory.rs,worktrees/probe.rs,worktrees/actions.rs,worktrees/executor.rs}`
5. `crates/vibe-cli/src/commands/workspace_tui/{search_everywhere.rs,search_providers.rs,search_worktrees.rs,search_render.rs,search_everywhere_tests.rs,tests_cross_nav.rs}`
6. `crates/vibe-cli/src/cli/{wt.rs,mcp_inventory_tests.rs}` and `crates/vibe-cli/src/commands/wt/{mod.rs,agent.rs}`

## Six Questions You Must Answer With Exact File:Line Citations

1. **`DirMetaCache` Callers, Data Shape, & `workspace.db` Migration:**
   - Cite every caller of `DirMetaCache` (`load`, `save`, `get`, `insert`, iteration, eviction, path resolution) across `crates/vibe-cli`.
   - Document the current persisted JSON shape (`{schema, entries: [...]}`) vs the target `jsonslug` schema inside `<tui_store_dir>/workspace.db` (`entries` keyed collection by canonical path, indexed fields, `FTS5` fields for basename/path/project_name/branch/family_id, bounded capacity e.g. 10 000 with LRU/oldest eviction, and best-effort sibling shadow `dir_meta_cache.json` or `workspace.json` — clarify exact sibling naming constraint from `jsonslug/src/projection/publish.rs`!).
   - Specify exact transparent one-time migration from legacy `dir_meta_cache.json` → `workspace.db` without losing cached entries or breaking existing `tui_store` tests (remember `TMPDIR=/tmp` canonical-root checks!).

2. **Strictly Non-Blocking UI Event Loop & Live Cross-Process Sharing:**
   - Audit `shell.rs`, `dir_prober/mod.rs`, `worktrees/probe.rs`, and `tui_store/dir_meta_cache.rs`: where is `DirMetaCache` currently mutated and saved (note: currently `load` at startup and `save` on exit/drop)?
   - Design the exact non-blocking architecture so two concurrent `vibe tree` / `vibe files` / `vwt` windows share updates live through `workspace.db` (daemon or WAL) WITHOUT ever blocking Ratatui's 16ms UI tick on daemon election, disk I/O, or SQLite locks (e.g., background worker / `AsyncDirProber` thread owns `jsonslug` client reads/writes and publishes in-memory snapshots + incremental updates to UI; explicit bounded timeout/fallback on failure).

3. **`F1` Search Everywhere `FTS5` Integration (`WT` & `DIR` Providers):**
   - Audit `search_everywhere.rs`, `search_providers.rs`, `search_worktrees.rs`, and `search_render.rs` line by line: how queries are entered, debounced/dispatched, scored, highlighted, and converted to `SearchAction` / `NavIntent`.
   - Show exactly how `jsonslug` `FTS5` search (`workspace.db` for cached Vibe projects/directories + `family.db` when present for worktrees) integrates with existing in-memory `WT` (`ProbeOwner` live inventory) and `DIR` (`DirMetaCache`) providers:
     - Handling short queries (1–2 chars), punctuation (`feat/a-b`, `wt0`, `vibe-cli`), ranking/deduplication against live in-memory rows, and graceful fallback to pure in-memory matching when `jsonslug` DB/daemon is absent or slow.
     - Ensuring live `ProbeOwner` worktree data always overrides stale cached metadata for currently visible checkouts.

4. **Host `vibe wt` / `vibe worktree` Wiring for `syncdb` & `FamilyStore`:**
   - Audit `crates/vibe-cli/src/cli/wt.rs`, `crates/vibe-cli/src/commands/wt/mod.rs`, `crates/vibe-cli/src/commands/wt/agent.rs`, and `crates/vibe-cli/src/cli/mcp_inventory_tests.rs`.
   - Confirm whether `vibe wt syncdb` flows automatically via `Standalone(WtCommand)` forwarding or needs explicit handling in `commands/wt/mod.rs`, `command_progress.rs`, or `mcp_inventory_tests.rs`.
   - Verify whether any `vibe-cli` callers directly call `vibe_wt::family::FamilyStore` or `read_bounded` (`dir_prober/phase_a.rs`, `dir_prober/worktree_inventory.rs`, `worktrees/actions.rs`, `worktrees/executor.rs`, `commands/wt/agent.rs`) and check every signature impact!

5. **Env, `conform.toml`, `fs-guard`, & Test Isolation in `vibe-cli`:**
   - Check `conform.toml` rules (`ambient-env`, `no-unwrap-in-domain`, `unsafe-gate`, `env_roots`) and `fs-guard` registry entries for `workspace_tui` and `vibe-cli`.
   - Explain how `vibe-cli`'s 330+ `workspace_tui` tests and `cli_wt_*` integration tests run without leaking detached daemons or colliding on shared user `workspace.db` / `runtime_dir`!

6. **Exact `< 600`-Line Budgets & Frozen-File Audit:**
   - Report exact `wc -l` for EVERY file in `crates/vibe-cli/src/` that Cycle D2 might touch (`Cargo.toml`, `shell.rs`, `mod.rs`, `tui_store/**`, `dir_prober/**`, `worktrees/**`, `search_*.rs`, `commands/wt/**`, `cli/wt.rs`).
   - Confirm `crates/vibe-cli/src/main.rs` (594) and `crates/vibe-cli/src/commands/vvm/bundle.rs` (600) remain 100% untouched, and flag any file > 480 lines needing extraction!

Write your complete line-cited report to `/data/git/vibevm/campaigns/vibevm-jsonslug-integration-2026-12/audit/raw/scout-2-tui-cache-and-f1-fts5.md`, then finish with a concise summary message.

Placement: this machine (local), the user named it.
