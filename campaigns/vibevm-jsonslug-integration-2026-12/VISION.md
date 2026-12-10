# Vision — Cycle D2: `vibevm-jsonslug-integration-2026-12`

- **Parent Vision:** `/home/olegchir/.gemini/antigravity-cli/brain/a33b0468-3d65-43f9-8657-c62bbc69fc7d/jsonslug-vision.md`
- **VibeSDD Change:** `chg-e5638cf4da759ad2cecd087d9fa73c15`
- **Spec Anchor:** `PROP-074#JSONSLUG-INTEGRATION` / `PROP-074#JSONSLUG-INTEGRATION-SPEC`
- **Baseline Pin (`D2-00`):** `8bc85bde792b1e22c314c227f1d94edb3689ed7a` (`8bc85bde7`)
- **Predecessor:** Cycle D1 `jsonslug-2026-12` (`abed50cf4`, `PROP-074#JSONSLUG-ENGINE` `impl/done`)

## Goals

1. **Migrate `vibe-wt::family::FamilyStore` onto `jsonslug`:**
   - Authoritative SQLite WAL store at `<git_common_dir>/vwt/family.db` (or strict private subdir if required by audit) with indexed `nodes` and `pending` collections, monotonic `u64` revision CAS, `FTS5` search over branch/path/id, and best-effort atomic sibling shadow `family.json` (carrying `_projection`) so external agents and humans can still inspect plain JSON at any time.
   - Transparent, atomic one-time auto-import of legacy unmarked `<git_common_dir>/vwt/family.json` without losing `next_id`, `nodes`, `pending`, `rainbow_slot`, or `revision`.
   - **First-command initialization:** initialize Worktree Family metadata on the very first mutating/inspecting `vwt` / `vibe wt` command (including ordinary `vwt switch -c`, `vwt list`, `vwt family`) — never on `--help`, `--version`, or shell-init, and degrading cleanly on read-only checkouts — so every worktree gets stable `wt0..wtN` IDs and persistent rainbow slots immediately.
   - **New command `vwt syncdb` (`vibe wt syncdb`):** explicit full reconciliation against `git worktree list --porcelain -z` + immediate shadow `family.json` flush (with machine-readable `--json` output).
   - **Zero safety regression:** live Git remains the final safety authority before every destructive `remove` / `merge` / `prune` (all 6 safety gates, non-leaf protection, `expected_target_oid`, `PendingOp` durability intact), and destructive teardown calls `evict_db` to release Windows SQLite handles cleanly.

2. **Migrate `vibe-cli` `workspace_tui::DirMetaCache` onto per-user `jsonslug` (`workspace.db`):**
   - Authoritative per-user SQLite store (`workspace.db`) under the private Vibe TUI store directory with live multi-process sharing across concurrent `vibe tree`, `vibe files`, and `vwt` sessions.
   - Transparent one-time import from legacy `dir_meta_cache.json`, raised/smart bounded capacity (replacing the 1 024 exit-dump bottleneck), best-effort shadow `dir_meta_cache.json` projection, and strictly non-blocking UI event loop (zero synchronous daemon spawns or SQLite waits on the Ratatui render/key tick).

3. **Upgrade `F1` Search Everywhere with `jsonslug` `FTS5`:**
   - Instant punctuation-safe literal `FTS5` queries across cached Vibe projects/directories (`workspace.db`) and worktree branches/paths/family IDs (`family.db` + live `ProbeOwner`), seamlessly merged with existing providers and gracefully falling back to in-memory matching whenever the DB or daemon is unavailable.

## Non-Negotiable Constraints

- `crates/jsonslug` keeps **ZERO** dependencies on any `vibe-*` crate (including dev-dependencies).
- Every added or modified `.rs` file stays strictly `< 600` physical lines; `crates/vibe-cli/src/main.rs` (594) and `crates/vibe-cli/src/commands/vvm/bundle.rs` (600) stay untouched unless explicitly authorized.
- `fs-guard` (`0 stale`), `conform` (`0 new`), `vibe check` (`0 errors`), `specmap` (`0 suspects`, `0 gated orphans`, `0 unresolved host edges`), `cargo check --workspace`, and Windows GNU cross-check stay 100% green.
- Tests MUST NOT spawn leaked detached daemons into the developer's real user runtime directory or flake under parallel execution.
