##subagent-quiet-clause

# Mode 3 Worker Packet — Wave 4 (`D2-05`): `F1` Search Everywhere Hybrid `FTS5` Provider (`search_fts.rs`) & Host `vibe wt syncdb` Parity

- **Campaign:** `vibevm-jsonslug-integration-2026-12`
- **Entry:** `D2-05`
- **Branch:** `d2/D2-05` (branched from merged Wave 3a+3b HEAD)
- **Worktree:** `/data/orca/workspaces/vibevm/vibevm-builder-7`
- **Spec Anchor:** `spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-INTEGRATION`

## Standing Rules (Bind This Task)
1. **Strict `< 600` physical lines** (`wc -l < 600`) on EVERY added or modified `.rs` file! Note current counts: `workspace_tui/mod.rs` (447), `shell.rs` (473), `omni.rs` (327), `search_everywhere.rs` (445), `search_worktrees.rs` (159), `worktrees/mod.rs` (253) — put all FTS worker/merging/query logic in new `search_fts.rs` and tests in `search_fts_tests.rs`!
2. **FROZEN FILES — NEVER TOUCH:** `crates/vibe-cli/src/main.rs` (594) and `crates/vibe-cli/src/commands/vvm/bundle.rs` (600) MUST remain byte-identical to `8bc85bde7`.
3. **Zero `vibe-*` dependencies** inside `crates/jsonslug`. Do NOT touch `crates/jsonslug/**` or `crates/vibe-wt/**`.
4. **No `.unwrap()`/`.expect()` in domain TUI paths** (`conform.toml`), no raw `std::env::var*` in `workspace_tui`, no `unsafe` code, zero AI/tool attribution (`Co-authored-by` forbidden), and NO `git push`.
5. **Commit locally** as one clean Conventional Commit on `d2/D2-05` once ALL mandatory gates pass.

## Available Ready-Made Read-Only Search APIs (From D2-02 & D2-04)
- `tui_store::workspace_db::workspace_db_path(root: &Path) -> PathBuf`
- `tui_store::workspace_db::search_entries(db_path: &Path, query: &str, limit: usize) -> Vec<DirMeta>` (strictly non-creating `Store::open_existing` + FTS5; returns `Vec::new()` on absent/error!)
- `vibe_wt::family::FamilyStore::new(common_dir: &Path).search_nodes(query: &str, limit: usize) -> WtResult<Vec<FamilyNode>>` (strictly non-creating `Store::open_existing` + FTS5; returns `Ok(vec![])` when DB absent!)

## Allowed Read Area
- `/data/git/vibevm/campaigns/vibevm-jsonslug-integration-2026-12/CONTRACT.md` (§§1, 6)
- `/data/git/vibevm/campaigns/vibevm-jsonslug-integration-2026-12/entries/D2-05.md`
- `crates/vibe-cli/src/commands/workspace_tui/**`
- `crates/vibe-cli/tests/{cli_wt_family.rs,cli_wt_parity.rs,cli_wt_selector.rs}`
- `crates/vibe-wt/src/family/{mod.rs,store.rs,model.rs}` (read-only)

## Allowed Write Area (EXACT — Do NOT edit files outside this list!)
- `crates/vibe-cli/src/commands/workspace_tui/mod.rs`
- `crates/vibe-cli/src/commands/workspace_tui/shell.rs`
- `crates/vibe-cli/src/commands/workspace_tui/omni.rs`
- `crates/vibe-cli/src/commands/workspace_tui/search_everywhere.rs`
- `crates/vibe-cli/src/commands/workspace_tui/search_worktrees.rs`
- `crates/vibe-cli/src/commands/workspace_tui/search_fts.rs` (new)
- `crates/vibe-cli/src/commands/workspace_tui/search_fts_tests.rs` (new)
- `crates/vibe-cli/src/commands/workspace_tui/worktrees/mod.rs`
- `crates/vibe-cli/tests/cli_wt_syncdb.rs` (new)

## Exact Implementation Specification

1. **Expose `family_id` on Checkout Snapshots & `WT` Search Items (`worktrees/mod.rs`, `search_worktrees.rs`):**
   - Preserve `family_id: Option<String>` on the checkout summary struct in `worktrees/mod.rs` (lines 81-90 currently drop `family_id` from `WorktreeRow`!).
   - In `search_worktrees.rs`, include `family_id` (e.g. `wt0`, `wt1`, ...) as an explicit searchable alias on `WT` search items (from live checkouts, `FamilyNode`, and cached `DirMeta`) so searching `wt1` hits the matching worktree directly!

2. **Separate Latest-Only Background `FTS5` Search Worker (`search_fts.rs`):**
   - Dedicated read-only latest-only background worker (independent of `workspace_worker.rs`'s writer queue!), started lazily or attached only in production `WorkspaceApp::run_with_entry` (with injectable backend/closure for deterministic unit tests including stalled/delayed worker tests!). `WorkspaceApp::new` MUST NOT spawn any background search worker or open any DB!
   - **Query eligibility & debounce:**
     - Empty queries, 1–2 Unicode scalar queries, and punctuation-only queries (no alphanumeric char) NEVER dispatch a DB search — they stay 100% synchronous in-memory fuzzy!
     - Queries with ≥3 Unicode scalars containing ≥1 alphanumeric char AND ≤4096 bytes schedule a debounced (~40 ms) latest-only request tagged with `SearchGeneration { palette_session: u64, query_seq: u64, query: String, scope: SearchScope, inventory_gen: u64, active_common_dir: Option<PathBuf> }`.
     - Opening/closing/reopening the F1 palette bumps `palette_session`; typing/clearing bumps `query_seq`. Any reply whose `(palette_session, query_seq, inventory_gen)` no longer matches current state is strictly discarded!
   - **Read-only FTS5 lookup (cap 50 per source):**
     - `workspace_db::search_entries(&workspace_db_path, &query, 50)` (non-creating!)
     - For known active/discovered repo common dirs (bounded, e.g. active common dir + up to 4 cached common dirs), `FamilyStore::new(&common_dir).search_nodes(&query, 50).unwrap_or_default()` (non-creating! NEVER initializes or creates a missing `family.db`!).
   - **Strict Merge Precedence & Anti-Resurrection (`search_worktrees.rs`, `search_fts.rs`):**
     - Merge FTS candidates with existing live `ProbeOwner` inventory and in-memory `DirMetaCache` under strict precedence:
       **live `ProbeOwner` inventory > committed `family.db` > `workspace.db`**!
     - Deduplicate within category: `WT` by normalized `(common_dir, path)`, `DIR` by normalized `path` (never merge a `WT` row with a `DIR` row just because their paths coincide!).
     - **Active-repo anti-resurrection:** Whenever an active repository's live `ProbeOwner` inventory is present, suppress ANY cached/`family.db`/`workspace.db` `WT` row belonging to that active `common_dir` whose checkout path is NOT in the live `ProbeOwner` inventory! And NEVER reclassify stale `workspace.db` rows as live inventory!
     - Preserve DIR project-eligibility metadata (`vibe_coord`, `vibe_kind`) so `Alt+Enter` `OpenProject` admission in `omni.rs` validates DB-only DIR hits identically to hot-cache hits!
   - **Hybrid Scoring & Highlights (`search_everywhere.rs`, `omni.rs`, `shell.rs`):**
     - Re-run the existing `search_everywhere.rs` subsequence DP scorer on merged items so:
       - All existing fuzzy/infix/subsequence queries (`wlk` → `wal-locks`, `all` → `smallest`, Unicode case-folding) produce identical scores and exact UTF-8 title highlight byte ranges!
       - Valid FTS-only items (e.g. tokenized matches where punctuation/separators differ from literal subsequence) are retained via a clean supplemental FTS-only flag/path at lower priority than direct subsequence matches, with empty highlight ranges (never invented invalid byte slices!).
     - Preserve selected target/scroll/tab/context when async FTS results arrive (`replace_items`), and keep `shell.rs` polling `search_fts.try_drain()` non-blocking on tick!
     - Remove `#[allow(dead_code)]` on `workspace_db::search_entries` if convenient (optional — note `workspace_db.rs` is NOT in D2-05's write area, so leave `workspace_db.rs` untouched!).

3. **Host `vibe wt syncdb` & `vibe worktree syncdb` Parity Integration Tests (`crates/vibe-cli/tests/cli_wt_syncdb.rs`):**
   - Run candidate `vibe` binary with isolated temp `HOME`/`VIBE_SETTINGS`/`JSONSLUG_MODE=direct`/private `JSONSLUG_RUNTIME_DIR` (NEVER touching developer's real home/runtime!):
     1. `vibe wt --help`, `vibe wt --version`, `vibe wt syncdb --help` create ZERO `.git/vwt/` files.
     2. `vibe wt switch -c feat/host-first` on a fresh repo initializes `family-store/family.db` + shadow `family-store/family.json` with `wt0` and `wt1` (`feat/host-first`).
     3. `vibe wt syncdb --json` reconciles an external `git worktree add` and emits valid JSON (`ok: true`, `changed: true`, `nodes: 3`, truthful `projection_revision`).
     4. `vibe worktree syncdb --json` (alias parity!) repeats idempotently (`ok: true`, `changed: false`).

## Mandatory Witnesses (`crates/vibe-cli/src/commands/workspace_tui/search_fts_tests.rs`)
Wire `#[cfg(test)] mod search_fts_tests;` in `mod.rs` and write focused tests prefixed `d2_fts_` proving:
1. `d2_fts_queries_punctuation_quotes_short_and_oversize`: FTS5 queries for `feat/a-b`, `vibe-cli`, `wt1`, quotes/`OR`/`*`, empty/1–2 scalars, and a 4097-byte query return cleanly with zero syntax errors or panics.
2. `d2_fts_preserves_fuzzy_infix_subsequence_and_highlights`: infix/subsequence queries (`wlk` → `wal-locks`, `all` → `smallest`) continue matching with exact valid UTF-8 highlight byte ranges alongside FTS results.
3. `d2_fts_live_precedence_and_no_removed_resurrection`: live `ProbeOwner` inventory overrides stale cached branch for a checkout, suppresses a removed active-repo checkout so FTS CANNOT resurrect it, and never reclassifies stale workspace rows as live inventory.
4. `d2_fts_stalled_worker_nonblocking_and_stale_session_discarded`: an injected stalled/delayed worker never blocks typing, Backspace, Escape, or palette close/reopen, and a late reply from a closed/older `(palette_session, query_seq)` cannot publish into the reopened palette!
5. `d2_fts_absent_db_creates_nothing_and_falls_back`: querying when `workspace.db` and `family.db` are absent creates ZERO files/dirs and serves pure in-memory results cleanly.

## Mandatory Verification Gates (Run ALL Before Committing)
```bash
set -euo pipefail
FILES=(
  crates/vibe-cli/src/commands/workspace_tui/mod.rs
  crates/vibe-cli/src/commands/workspace_tui/shell.rs
  crates/vibe-cli/src/commands/workspace_tui/omni.rs
  crates/vibe-cli/src/commands/workspace_tui/search_everywhere.rs
  crates/vibe-cli/src/commands/workspace_tui/search_worktrees.rs
  crates/vibe-cli/src/commands/workspace_tui/search_fts.rs
  crates/vibe-cli/src/commands/workspace_tui/search_fts_tests.rs
  crates/vibe-cli/src/commands/workspace_tui/worktrees/mod.rs
  crates/vibe-cli/tests/cli_wt_syncdb.rs
)
rustfmt --edition 2024 --check "${FILES[@]}"
for f in "${FILES[@]}"; do
  n=$(wc -l < "$f")
  echo "$f: $n"
  if [ "$n" -ge 600 ]; then echo "LINE CAP EXCEEDED: $f ($n)"; exit 1; fi
done
TMPDIR=/tmp cargo test --locked -p vibe-cli --bin vibe d2_fts_
TMPDIR=/tmp cargo test --locked -p vibe-cli --bin vibe search_everywhere
TMPDIR=/tmp cargo test --locked -p vibe-cli --bin vibe tests_cross_nav
TMPDIR=/tmp cargo test --locked -p vibe-cli --bin vibe mcp_inventory
TMPDIR=/tmp cargo test --locked -p vibe-cli --bin vibe workspace_tui
TMPDIR=/tmp cargo test --locked -p vibe-cli --test cli_wt_syncdb --test cli_wt_family --test cli_wt_parity --test cli_wt_selector
cargo check --locked -p vibe-cli --all-targets
CC_x86_64_pc_windows_gnu=x86_64-w64-mingw32-gcc \
AR_x86_64_pc_windows_gnu=x86_64-w64-mingw32-ar \
cargo check --locked --target x86_64-pc-windows-gnu -p vibe-cli --bin vibe
git diff --exit-code 8bc85bde7 -- crates/vibe-cli/src/main.rs crates/vibe-cli/src/commands/vvm/bundle.rs
FG=$(cargo xtask fs-guard check)
printf '%s\n' "$FG"
grep -E '^fs-guard: ok.*; 0 stale\)$' <<<"$FG"
cargo xtask conform check
```

When all gates pass, stage ONLY files in the Allowed Write Area, commit locally on `d2/D2-05` (Conventional Commit, zero AI attribution, NO push), and report exact commit hash, per-file line counts, and gate results.

Placement: this machine (local), the user named it.
