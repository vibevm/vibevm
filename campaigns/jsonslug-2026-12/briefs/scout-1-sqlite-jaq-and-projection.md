##subagent-quiet-clause

# Mode 1 Scout 1 — `jsonslug` Core Engine: SQLite WAL/JSONB/FTS5, Two-Layer `jq`/`jaq` Engine & Shadow JSON Projection

You are a **read-only** Process Neon Mode 1 scout for Cycle D1 (`jsonslug-2026-12`). Do NOT edit any product files, do NOT run `cargo build`/`cargo test`, and do NOT commit anything. Write your complete, evidence-cited audit report ONLY to:
`/data/git/vibevm/campaigns/jsonslug-2026-12/audit/raw/scout-1-sqlite-jaq-and-projection.md`

## Files to Read (Pin Every Claim to Exact File:Line)
1. `/home/olegchir/.gemini/antigravity-cli/brain/a33b0468-3d65-43f9-8657-c62bbc69fc7d/jsonslug-vision.md`
2. `/data/git/vibevm/campaigns/jsonslug-2026-12/VISION.md`
3. `/data/git/vibevm/campaigns/jsonslug-2026-12/audit/SCOPE.md`
4. `Cargo.toml` (workspace members, `[workspace.dependencies]`, edition/rust-version, lints, profiles)
5. `conform.toml`
6. `xtask/src/fs_guard.rs` and `xtask/src/specmap/` (read how new crates are gated or exempted by `fs-guard`, `conform`, and `specmap`!)
7. `crates/vibe-wt/src/family/{model.rs,store.rs}` (read-only reference for the primary Cycle D2 consumer shape so Cycle D1's collection/CAS/projection schema fits it like a glove without adding any `vibe-*` dependency!)
8. `crates/vibe-cli/src/commands/workspace_tui/tui_store/dir_meta_cache.rs` (read-only reference for the second Cycle D2 consumer shape!)

## Audit Questions to Answer with Exact Citations
1. **Workspace Dependency & Policy Seam (`Cargo.toml`, `conform.toml`, `fs_guard.rs`, `specmap`):**
   - Exact workspace Rust edition, `rust-version`, `[workspace.lints]`, and license settings that `crates/jsonslug/Cargo.toml` must inherit.
   - How `rusqlite` (`0.40.2` already cached locally in `~/.cargo/registry/cache/`) with features `["bundled", "modern_sqlite", "serde_json"]` (check whether `bundled` includes `fts5` and `JSONB` by default in SQLite 3.45+ / `libsqlite3-sys 0.38.2`!) and `jaq-core` (`3.1.2`) + `jaq-std` (`3.0.4`) + `jaq-json` (`2.0.3`) fit into `[workspace.dependencies]` cleanly with ZERO dependency on any `vibe-*` crate!
   - Exact rules in `conform.toml`, `xtask/src/fs_guard.rs`, and `specmap` for a new standalone crate under `crates/jsonslug`: how does `fs-guard` treat `crates/jsonslug`, how does `conform` check `unsafe-gate` / `ambient-env` / `no-unwrap-in-domain` / `max_file_lines = 600`, and how does `specmap` treat `crates/jsonslug` (either `specmark::scope!` or exempt list — inspect exact mechanism!).
2. **SQLite Schema, WAL/DELETE Fallback & CAS Design:**
   - Exact SQL DDL for `_meta`, `_root`, `_collections`, `_items` (JSONB), `_idx` (dynamic indexed fields), and `_fts` (`FTS5 unicode61`), plus exact PRAGMA setup (`journal_mode = WAL` with safe fallback to `DELETE` on filesystems rejecting WAL shm, `synchronous = NORMAL`, `busy_timeout = 5000`, `temp_store = MEMORY`, `foreign_keys = ON`).
   - How monotonic `revision: u64` CAS works cleanly for BOTH single-row mutations (`set`/`patch`/`del` on `_items`) and whole-document `jaq` `--write` transactions (`BEGIN IMMEDIATE`).
   - Exact path-safety pre-open validation (rejecting symlinks/reparse points on the `.db` file and parent directory before handing path to SQLite C open!).
3. **Two-Layer `jq` + `jaq` Engine:**
   - Exact fast SQL-compiled jq-path grammar subset:
     - Path reads: `.`, `.col`, `.col["k"]`, `.col.k.a.b`
     - Indexed filters: `.col[] | select(.field == <literal>)` (and `!=`, `<`, `>`, `contains` / prefix), `.col | length`, `.col | keys`
     - Atomic mutations: `set(path, val)`, `patch(path, obj)`, `del(path)` on `_items` or `_root`
     - `FTS5` search: `search(collection, query, limit)` using `bm25()` with safe FTS5 query escaping (so user/agent input with `-`, `*`, `"`, `:` NEVER triggers FTS5 syntax errors!)
   - Exact `jaq` integration (`jaq-core` + `jaq-std` + `jaq-json`) for arbitrary read queries and transactional `--write` evaluations: how to enforce bounded execution (max emitted values, max output bytes, cancellation/timeout guard so malicious/accidental infinite `jaq` generators like `repeat(1)` cannot OOM or hang the daemon!).
4. **Best-Effort Atomic Shadow JSON Projection:**
   - Exact document assembly (`_root` + all `_collections` materialized into `{ ...root_fields, "<col>": { "<k>": <doc>, ... }, "_projection": { "engine": "jsonslug", "source": "<db_name>", "revision": N, "read_only": true } }`).
   - Atomic temp-file + rename in the same directory (no blocking `fsync` on hot path), `expected_projection_rev` monotonicity so an older worker never overwrites a newer projection, and non-fatal error recording so projection failure NEVER rolls back SQLite commits!
   - Exact legacy JSON import (`import_json` — reading an existing `family.json` into collections + root atomically on first open!).
5. **Module Split Plan (Strict `< 600` lines per `.rs` file):**
   - Propose exact file tree for `crates/jsonslug/src/` (keeping storage, jq fast-path, jaq eval, projection, CLI cleanly separated).

Report clearly separating **Observed** (with exact `file:line`), **Proposed Design**, and **Open Decisions / Verification Needs**.

Placement: this machine (local), the user named it.
