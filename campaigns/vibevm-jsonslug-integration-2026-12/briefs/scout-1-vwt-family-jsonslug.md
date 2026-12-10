##subagent-quiet-clause

# Mode 1 Scout 1 — `vibe-wt` FamilyStore on `jsonslug`, First-Command Init, `vwt syncdb`, & Safe Eviction

- **Campaign:** `vibevm-jsonslug-integration-2026-12`
- **Pinned Revision:** `8bc85bde792b1e22c314c227f1d94edb3689ed7a` (`8bc85bde7`)
- **Mode:** Strictly read-only audit. Do NOT modify any repository source files, do NOT run `cargo build` or `cargo test`, and do NOT commit.
- **Output Path (ONLY file you may write):** `/data/git/vibevm/campaigns/vibevm-jsonslug-integration-2026-12/audit/raw/scout-1-vwt-family-jsonslug.md`

## Files to Inspect (Read-Only)
1. `/data/git/vibevm/campaigns/vibevm-jsonslug-integration-2026-12/VISION.md`
2. `crates/jsonslug/src/{lib.rs,error.rs,platform/mod.rs,platform/unix.rs,platform/windows.rs,store/open.rs,store/import.rs,store/mod.rs,projection/publish.rs,projection/mod.rs,daemon/options.rs,daemon/client.rs,daemon/direct.rs,daemon/dispatch.rs,query/mod.rs}`
3. `crates/vibe-wt/Cargo.toml` and `crates/vibe-wt/src/family/{mod.rs,store.rs,model.rs,journal.rs,lock.rs,reconcile.rs,inventory.rs,validate.rs,render.rs,merge_target.rs,remove_plan.rs,remove_exec.rs,tests.rs}`
4. `crates/vibe-wt/src/cli/{mod.rs,dispatch.rs,dispatch/selection.rs,family.rs}`
5. `crates/vibe-wt/src/{lib.rs,env.rs,ops_switch.rs,ops_switch/child.rs,ops_remove.rs,ops_remove/prune.rs,ops_merge.rs,ops_inspect.rs}`
6. `crates/vibe-wt/tests/{wtf_family_store.rs,wtf_family_cli.rs,wtf_dirty_transfer.rs,vfs_picker_and_store.rs}`

## Six Questions You Must Answer With Exact File:Line Citations

1. **Parent-Directory Privacy (`<git_common_dir>/vwt/` vs `jsonslug` `parents(path, true)`):**
   - Cite exact lines in `crates/jsonslug/src/platform/{mod,unix,windows}.rs` where DB parent directory permissions (`0700` vs `0755`/`0775`) and ancestor symlink checks are enforced.
   - Cite exact lines in `crates/vibe-wt/src/family/{store,lock}.rs` showing how `<git_common_dir>/vwt/` is currently created and accessed.
   - Recommend the exact storage layout and/or minimal `jsonslug` policy (e.g., creating `<git_common_dir>/vwt/` as `0700` on new creation vs tightening/existing `0755` repo dir vs `<git_common_dir>/vwt/family.db` + sibling `family.json` — remembering that sibling shadow projection requires `family.json` to be a sibling of `family.db`!). Check `projection/publish.rs` sibling validation rules!

2. **Schema Mapping, Legacy `family.json` Migration, & `_projection` Compatibility:**
   - Map `FamilyDocument` (`schema`, `revision`, `next_id`, `nodes`, `pending`) onto `jsonslug` root keys + indexed collections (`nodes`, `pending`) + `FTS5` fields (`branch`, `path`, `id`, etc.).
   - Audit `FamilyDocument`'s `#[serde(deny_unknown_fields)]` and every caller of `FamilyStore::{read, read_bounded, write, reserve_create, commit_create, reserve_remove, commit_remove, ...}` across `vibe-wt` (and `vibe-cli` callers if any — cite exact public method signatures!).
   - Specify exact atomic one-time migration when legacy unmarked `family.json` exists and `family.db` does not exist yet (including concurrent callers racing to migrate, preserving exact `next_id`, `nodes`, `pending`, `rainbow_slot`, and handling `projection_sha256` on first shadow flush).
   - How does fast lock-free/bounded `FamilyStore::read_bounded` (used by `workspace_tui` Phase A and `vwt`) work after migration (reading shadow `family.json` with `_projection` ignored vs direct read-only SQLite vs daemon query, and staying fast without blocking TUI ticks)?

3. **First-Command Initialization Inventory:**
   - List EVERY `vwt` subcommand and code path (`switch`, `switch -c`, `switch --child`, `list`, `family`, `merge`, `remove`, `prune`, `select`, `syncdb`, `hook`, `config`, `--help`, `--version`).
   - Identify which ones currently initialize `FamilyStore` and which do NOT (especially ordinary `vwt switch -c` and `vwt list`!).
   - Propose the exact clean initialization hook so the very first working `vwt` / `vibe wt` command initializes `family.db` + shadow `family.json` with `wt0..wtN` and persistent rainbow slots, while NEVER writing on `--help`, `--version`, shell-init, or failing destructively on read-only repos.

4. **`vwt syncdb` (`vibe wt syncdb`) Contract:**
   - Specify exact clap subcommand placement in `crates/vibe-wt/src/cli/mod.rs` and dispatch in `crates/vibe-wt/src/cli/dispatch.rs`.
   - Specify flags (`--json`, `--no-flush`?), exit codes, output fields, and exact interaction with `reconcile`, `PendingOp` recovery, and immediate `jsonslug` shadow `flush`.

5. **Client Mode (`Daemon` vs `DirectMode`), Test Isolation, & Windows `evict_db`:**
   - Audit `crates/jsonslug/src/daemon/{options,client,direct}.rs` and `crates/vibe-wt/src/env.rs` (`WtEnv`). How should `vibe-wt` construct `jsonslug::ClientOptions` (respecting `WtEnv` / `conform.toml` `ambient-env` rules — NEVER raw `std::env::var` in library crates!)?
   - How do the 440+ `vibe-wt` unit/integration tests avoid spawning detached daemons into the real user runtime dir?
   - Cite every destructive deletion/cleanup site in `ops_remove.rs`, `ops_remove/prune.rs`, `ops_merge.rs` where `evict_db` should be called (and confirm whether `evict_db` is needed when removing a linked worktree vs removing the last worktree / repo teardown, or on `remove` in general).

6. **Dependency Graph, Feature Flags (`default` / `--no-default-features`), & `< 600`-Line Budgets:**
   - Check `crates/vibe-wt/Cargo.toml` feature flags (`default`, `--no-default-features`) and verify adding `jsonslug.workspace = true` compiles cleanly in BOTH feature sets and keeps `crates/jsonslug` at ZERO `vibe-*` dependencies.
   - List exact current line counts (`wc -l`) for every file in `crates/vibe-wt/src/` likely to be edited, highlighting any file near 500–599 lines that needs modular extraction before editing!

Write your complete line-cited report to `/data/git/vibevm/campaigns/vibevm-jsonslug-integration-2026-12/audit/raw/scout-1-vwt-family-jsonslug.md`, then finish with a concise summary message.

Placement: this machine (local), the user named it.
