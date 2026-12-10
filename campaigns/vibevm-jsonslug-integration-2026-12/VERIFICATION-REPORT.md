# Verification Report — Cycle D2 (`vibevm-jsonslug-integration-2026-12`)

- **Campaign:** `vibevm-jsonslug-integration-2026-12`
- **VibeSDD Change:** `chg-e5638cf4da759ad2cecd087d9fa73c15`
- **Spec Anchor:** `PROP-074#JSONSLUG-INTEGRATION` / `PROP-074#JSONSLUG-INTEGRATION-SPEC` (`impl/done`)
- **Date:** 2026-12-10
- **Branch:** `main` (unpushed locally; awaiting owner push instruction)

## 1. Accepted Commit Chain

| Wave / Entry | Commit | Summary |
|---|---|---|
| Wave 0 (`D2-00`) | `8bc85bde7` | Declare `PROP-074#JSONSLUG-INTEGRATION` / `#JSONSLUG-INTEGRATION-SPEC` and open VibeSDD change `chg-e5638cf4da759ad2cecd087d9fa73c15` |
| Wave 1 (`D2-01`) | `4fc4ce87c` | `crates/jsonslug` domain-neutral primitives: `Durability::{Normal,Full}` + `synchronous_mode()`, genuinely non-creating `Store::open_existing` (with `immutable=1` + sidecar recheck for clean checkpointed WAL DBs under read-only dirs), `Store::snapshot`, `Store::has_init_marker`, truthful `Store::projection_revision`, atomic `Store::initialize_once`, `Store::search`, non-creating `daemon::evict_if_running`, Windows verbatim-disk normalization (ZERO `vibe-*` deps) |
| Wave 2 (`D2-02`) | `f40d971c8` | `vibe-wt::family::FamilyStore` on private sibling `family-store/family.db` (`Durability::Full`) + shadow `family-store/family.json`, atomic one-time legacy `family.json` migration preserving domain revision/slots/pending/backup, whole-doc CAS, `read_shadow`/`flush_shadow`/`search_nodes`/`evict_if_running`, ordinary `ops_remove/branch_delete.rs` source-OID CAS (`git/integration.rs`), `Cargo.lock` (`vibe-wt -> jsonslug`), and host `cli_wt_family.rs` alignment |
| Wave 3b (`D2-04`) | `ae0a7ff50` | `vibe-cli` `DirMetaCache` on per-user `workspace-db/workspace.db` (10,000-entry / 32 MiB deterministic eviction, atomic legacy schema-1 array-to-map migration preserving backup, per-key CAS delta merging, sibling shadow `dir_meta_cache.json`) + non-blocking background `workspace_worker.rs`, `Cargo.lock` (`vibe-cli -> jsonslug`) |
| Wave 3a (`D2-03`) | `5867e5fc4` | `vibe-wt` first-command initialization (`family/init.rs`), pure read-only `overlay_live_inventory` for `prune --dry-run` and read-only `family` display, targeted `register_added_worktree` on ordinary `vwt switch -c` preserving unrelated `PendingPhase::Transferring` reservations, preview-only no-write `git/audit.rs` guard, `vwt syncdb --json`, and `WtEnv` jsonslug isolation |
| Wave 4 (`D2-05`) | `b6cd97fab` | Separate latest-only debounced background `F1` Search Everywhere `FTS5` worker (`search_fts.rs`) over `workspace.db` + existing-only `family.db` with live `ProbeOwner` precedence, anti-resurrection of removed active-repo checkouts, `WT` `family_id` aliases, preserved subsequence fuzzy scoring/highlights, and host `cli_wt_syncdb.rs` parity tests |
| Wave 5 (`D2-06`) | Closeout commit | `PROP-074#JSONSLUG-INTEGRATION-SPEC` `impl/done`, regenerated `specmap.json`, campaign closeout, `VERIFICATION-REPORT.md`, and VibeSDD `closure.toml` |

## 2. Candidate Binary Artifacts (SHA-256)

| Binary | Target | SHA-256 |
|---|---|---|
| `target/debug/vibe` | `x86_64-unknown-linux-gnu` | `c604dee40927e03205606ad276d12a10d59da21e4ab2f628b372a07cd568334e` |
| `target/debug/vwt` | `x86_64-unknown-linux-gnu` | `e08024242dfabbe187b305e9e880b60ed0ac38a1647fc55d3645492e53d7cc31` |
| `target/debug/jsonslug` | `x86_64-unknown-linux-gnu` | `179818af9ac222bd6a69ae75ee541fefd81fc107b0fda7b9eca855d1d97453ac` |
| `target/x86_64-pc-windows-gnu/debug/vibe.exe` | `x86_64-pc-windows-gnu` | `4c9fcca1436c442611ff05a1fff5dd3e788be965011679cdf0e42f5e2ac3f74c` |
| `target/x86_64-pc-windows-gnu/debug/vwt.exe` | `x86_64-pc-windows-gnu` | `70742d95f950e2a359315d6bb0a39689271130e1647a4bfd2fba2073e01be306` |
| `target/x86_64-pc-windows-gnu/debug/jsonslug.exe` | `x86_64-pc-windows-gnu` | `a84f2571f7de97de69520a03d57d3096b3a95df14ee0e09ac7d85514cf13ce4d` |

> Note: Windows GNU `.exe` artifacts are cross-compiled and linked on Linux; native Windows runtime ACL and `CREATE_NO_WINDOW` handle-teardown validation remain a Windows host validation item.

## 3. Verification Gates Summary

| Gate | Result | Exact Evidence |
|---|---|---|
| `cargo build --locked --bin vibe --bin vwt --bin jsonslug` | PASS | All 3 Linux binaries built cleanly |
| `cargo build --locked --target x86_64-pc-windows-gnu -p jsonslug -p vibe-wt -p vibe-cli --bin jsonslug --bin vwt --bin vibe` | PASS | All 3 Windows GNU `.exe` binaries built and hashed above |
| `cargo check --locked --workspace` | PASS | Clean workspace compilation |
| `cargo check --locked -p vibe-wt --all-targets --no-default-features` | PASS | Clean minimal-feature compilation |
| `TMPDIR=/tmp cargo test --locked -p jsonslug` | PASS | `59 passed; 0 failed; 1 ignored` (incl. 6 `d2_prim_` witnesses) |
| `TMPDIR=/tmp RUST_TEST_THREADS=1 cargo test --locked -p vibe-wt` | PASS | `459 passed; 0 failed; 2 ignored` (incl. `d2_fam_` & `d2_sync_` witnesses) |
| `TMPDIR=/tmp RUST_TEST_THREADS=1 cargo test --locked -p vibe-wt --no-default-features` | PASS | `453 passed; 0 failed; 2 ignored` |
| `TMPDIR=/tmp cargo test --locked -p vibe-cli --bin vibe workspace_tui` | PASS | `348 passed; 0 failed; 2 ignored` (incl. `d2_wsdb_`, `vfs3_`, `d2_fts_`, `search_everywhere`, `tests_cross_nav`) |
| `TMPDIR=/tmp cargo test --locked -p vibe-cli --test cli_wt_{syncdb,family,agent,agent_lifecycle,files,parity,selector}` | PASS | `29 passed; 0 failed; 0 ignored` |
| `env -u NO_COLOR -u VIBE_PLAIN LANG=C.UTF-8 TERM=xterm-256color TMPDIR=/tmp cargo test --locked -p vibe-cli --test vvm` | PASS | `6 passed; 0 failed; 0 ignored` |
| `cargo tree --locked -p jsonslug --edges all` | PASS | Zero `vibe-*` dependencies (standalone crate invariant held) |
| Frozen files diff (`8bc85bde7..HEAD`) | PASS | `crates/vibe-cli/src/main.rs` (594) and `crates/vibe-cli/src/commands/vvm/bundle.rs` (600) byte-identical |
| Union `< 600` physical line-count audit (`8bc85bde7..HEAD` + untracked `.rs`) | PASS | `max = 548` (`crates/vibe-wt/src/cli/mod.rs`), strictly `< 600` across every changed/added `.rs` file |
| `cargo xtask specmap` | PASS | `10608 spec units, 12384 tagged code items, 11252 edges, 0 suspects, 0 gated orphan(s), 0 unresolved host edge(s)` |
| `target/debug/vibe check` | PASS | `0 errors · 27 warnings · 17 info` |
| `cargo xtask fs-guard check` | PASS | `fs-guard: ok (372 calls across 256 entries; 0 stale)` |
| `cargo xtask conform check` | PASS | `0 new` (`40 crate(s) gated, 8 exempt`) |

## 4. Live Isolated End-to-End Smoke Observations

Executed against an isolated temporary `HOME`, `VIBE_SETTINGS`, Git repository, `JSONSLUG_MODE=direct`, non-existent `JSONSLUG_RUNTIME_DIR`, and candidate binaries `/data/git/vibevm/target/debug/{vibe,vwt,jsonslug}`:

1. **Excluded verbs & dry-run preview (`SMOKE 1 PASS`):** `vwt --version` (`vwt 1.0.15`), `vwt -C "$REPO" shell-init bash`, and `vwt -C "$REPO" prune --dry-run` created **zero** `.git/vwt/` files and **zero** `runtime_dir`.
2. **First-command ordinary `vwt switch -c` (`SMOKE 2 PASS`):** `vwt -C "$REPO" switch -c feat/first --no-init` immediately created `.git/vwt/family-store/family.db` and sibling shadow `.git/vwt/family-store/family.json` containing `"wt0"`, `"wt1"`, `"feat/first"`, and `"_projection"`.
3. **Standalone `jsonslug` CLI FTS5 search (`SMOKE 3 PASS`):** `jsonslug --db "$DB" search nodes 'feat/first'` returned `{"id":"wt1","parent_id":"wt0",...,"branch":"feat/first","rainbow_slot":1,...}`.
4. **Sync parity & idempotency (`SMOKE 4 PASS`):** After external `git worktree add -b feat/external`, `vwt -C "$REPO" syncdb --json` emitted `{"ok":true,...,"revision_before":2,"revision_after":3,"changed":true,"nodes":3,"pending":0,"partial_op_ids":[],"journal_mode":"wal","projection_status":"published","projection_revision":3,"error":null}`; subsequent `vibe wt -C "$REPO" syncdb --json` and `vibe worktree -C "$REPO" syncdb --json` both emitted `"ok":true,"changed":false,"nodes":3,"projection_revision":3`.
5. **Shadow conflict safety (`SMOKE 5 PASS`):** After writing `{"custom":"do-not-clobber"}` to `family-store/family.json` and adding a 4th worktree `feat/conflict`, `vwt -C "$REPO" syncdb --json` exited `1`, committed DB reconciliation (`"revision_after":4,"nodes":4`), emitted `"ok":false,"projection_status":"conflict","projection_revision":3,"error":"shadow publication: conflict"` (reporting true last-published revision `3`, not `4`), preserved `"do-not-clobber"` verbatim, and created zero `runtime_dir` / zero daemon!
