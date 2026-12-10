##subagent-quiet-clause

# Mode 3 Worker Packet — Wave 2 (`D2-02`): `vibe-wt` `FamilyStore` on `jsonslug`, Host Fixture & `Cargo.lock` Alignment, & Branch-OID CAS Hardening

- **Campaign:** `vibevm-jsonslug-integration-2026-12`
- **Entry:** `D2-02`
- **Branch:** `d2/D2-02` (branched from `4fc4ce87c`)
- **Worktree:** `/data/orca/workspaces/vibevm/vibevm-builder-7`
- **Spec Anchor:** `spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-INTEGRATION`

## Standing Rules (Bind This Task)
1. **Strict `< 600` physical lines** (`wc -l < 600`) on EVERY added or modified `.rs` file.
2. **Zero `vibe-*` dependencies** inside `crates/jsonslug` (never edit `crates/jsonslug/**` in this wave!).
3. **Zero AI/tool attribution** in commit messages, code, or comments (`Co-authored-by` forbidden). Do NOT run `git push`.
4. **No `.unwrap()`/`.expect()` in domain library paths** (`conform.toml`), no raw `std::env::var*` outside `crates/vibe-wt/src/env.rs`, and no `unsafe` code.
5. **Commit locally** as one clean Conventional Commit on `d2/D2-02` once ALL mandatory gates pass (including `--locked` after regenerating the `vibe-wt -> jsonslug` edge in `Cargo.lock`).

## Available `crates/jsonslug` Public API (From Wave 1 `4fc4ce87c`)
- `jsonslug::{CollectionSpec, Durability::{Normal, Full}, InitOutcome::{Initialized { revision }, AlreadyInitialized { revision }}, JournalCapability, JsonslugError, ProjectionStatus, Store, WriteResult}`
- `Store::open_with_durability(path: &Path, durability: Durability) -> Result<Store, JsonslugError>`
- `Store::open_existing(path: &Path) -> Result<Option<Store>, JsonslugError>` (strictly non-creating read-only!)
- `Store::synchronous_mode(&self) -> Result<i64, JsonslugError>` (`2` = FULL, `1` = NORMAL)
- `Store::journal_mode(&self) -> &'static str` (check exact method name in `crates/jsonslug/src/store/mod.rs` / `open.rs` / `meta.rs`)
- `Store::revision(&self) -> Result<u64, JsonslugError>`
- `Store::snapshot(&self) -> Result<(u64, serde_json::Value), JsonslugError>`
- `Store::has_init_marker(&self, marker_key: &str) -> Result<bool, JsonslugError>`
- `Store::projection_revision(&self) -> Result<Option<u64>, JsonslugError>`
- `Store::initialize_once(&mut self, bytes: &[u8], specs: &[CollectionSpec], marker_key: &str) -> Result<InitOutcome, JsonslugError>`
- `Store::write_json(&mut self, bytes: &[u8], specs: &[CollectionSpec], expected_rev: Option<u64>) -> Result<WriteResult, JsonslugError>`
- `Store::project(&mut self, rev: u64, name: &str, force: bool) -> Result<(u64, ProjectionStatus), JsonslugError>`
- `Store::search(&self, collection: &str, text: &str, limit: usize) -> Result<Vec<serde_json::Value>, JsonslugError>`
- `jsonslug::daemon::{Options, Mode, evict_if_running}`

## Allowed Read Area
- `/data/git/vibevm/campaigns/vibevm-jsonslug-integration-2026-12/CONTRACT.md` (§§1–3)
- `/data/git/vibevm/campaigns/vibevm-jsonslug-integration-2026-12/entries/D2-02.md`
- `crates/jsonslug/src/**` (read-only API verification)
- `crates/vibe-wt/**`
- `crates/vibe-cli/tests/cli_wt_family.rs`
- `crates/vibe-cli/src/commands/workspace_tui/dir_prober/{phase_a.rs,tests.rs}` (read-only compatibility check)

## Allowed Write Area (EXACT — Do NOT edit files outside this list!)
- `Cargo.lock` (ONLY the regenerated `vibe-wt -> jsonslug` edge!)
- `crates/vibe-wt/Cargo.toml`
- `crates/vibe-wt/src/git/integration.rs`
- `crates/vibe-wt/src/family/mod.rs`
- `crates/vibe-wt/src/family/store.rs`
- `crates/vibe-wt/src/family/backend.rs` (new)
- `crates/vibe-wt/src/family/migration.rs` (new)
- `crates/vibe-wt/src/family/shadow.rs` (new)
- `crates/vibe-wt/src/family/tests.rs`
- `crates/vibe-wt/src/ops_remove.rs`
- `crates/vibe-wt/src/ops_remove/branch_delete.rs` (new)
- `crates/vibe-wt/tests/wtf_family_store.rs`
- `crates/vibe-wt/tests/wtf_dirty_transfer.rs`
- `crates/vibe-wt/tests/d2_family_jsonslug.rs` (new)
- `crates/vibe-cli/tests/cli_wt_family.rs`

## Exact Implementation Specification

1. **Cargo Dependency (`crates/vibe-wt/Cargo.toml` & `Cargo.lock`):**
   - Add `jsonslug.workspace = true` to `[dependencies]` of `crates/vibe-wt/Cargo.toml` (unconditional — NOT behind `tui`, `jinja`, or `forge-http` so `--no-default-features` works identically!).
   - Regenerate `Cargo.lock` (`cargo check -p vibe-wt`), verify `git diff Cargo.lock` adds ONLY the `vibe-wt -> jsonslug` edge, and run ALL subsequent checks with `--locked`.

2. **Private Sibling Layout & Specs (`family/backend.rs`, `family/store.rs`, `family/mod.rs`):**
   - Authoritative DB: `<git_common_dir>/vwt/family-store/family.db` opened with `Durability::Full` (`synchronous_mode() == 2` verified in tests!).
   - Sibling shadow JSON: `<git_common_dir>/vwt/family-store/family.json` published via non-forced `Store::project(new_engine_rev, "family.json", false)`.
   - NEVER `chmod` `.git/` or `<git_common_dir>/vwt/`. Let `jsonslug` create and enforce `0700`/private-DACL on `family-store/`.
   - Legacy `<git_common_dir>/vwt/family.json` stays untouched as immutable read-only backup upon migration.
   - `pub(crate) const FAMILY_INIT_MARKER: &str = "vwt_family_v1";`
   - `family_specs() -> [CollectionSpec; 2]`:
     - `nodes`: `index_paths = ["git_id", "parent_id", "branch", "path"]`, `fts_paths = ["branch", "path", "id"]`
     - `pending`: `index_paths = ["node_id", "parent_id", "kind", "phase", "expected_path", "expected_branch"]`, `fts_paths = []`

3. **Four Bootstrap States, Atomic Legacy Migration, & Direct-Only Whole-Document CAS (`family/migration.rs`, `family/backend.rs`, `family/store.rs`):**
   - Keep `FamilyDocument` (`schema`, `revision`, `prev_sha256`, `next_id`, `nodes`, `pending`) with `#[serde(deny_unknown_fields)]`, `FamilyDocument::default()`, and `doc.validate()`.
   - Four DB states via `Store::open_existing` + `has_init_marker(FAMILY_INIT_MARKER)`:
     1. **Absent** (no `family-store/family.db`): `FamilyStore::read(&self)` falls back to legacy `<common>/vwt/family.json` (1 MiB bounded no-follow read + strict decode + `doc.validate()`, preserving `dir_prober/tests.rs` malformed legacy `family.json` error behavior!), else returns `FamilyDocument::default()`.
     2. **Pristine-unmarked** (`open_existing` returns `Some(s)` with `s.revision()? == 0 && !s.has_init_marker(FAMILY_INIT_MARKER)?` — e.g. crash between `Store::open` and `initialize_once`): treated as uninitialized (`is_initialized()? == false`, `read()` falls back to legacy `family.json` or `FamilyDocument::default()`, and writers complete bootstrap via `initialize_once`).
     3. **Marked** (`has_init_marker(FAMILY_INIT_MARKER)? == true`): authoritative `FamilyDocument` is decoded strictly from `Store::snapshot()` (`FamilyDocument` with `deny_unknown_fields`!).
     4. **Non-pristine-unmarked / foreign** (`rev > 0` without marker, or foreign schema): fail closed with error; NEVER reset!
   - **One-time migration (`family/migration.rs`):** Under `<common>/vwt/family.lock`, when `family-store/family.db` is uninitialized and legacy `<common>/vwt/family.json` exists: read bounded legacy bytes (1 MiB, no-follow), parse & validate strictly (`FamilyDocument` with `deny_unknown_fields`, reject rev 0, reject `_projection`, validate graph via `doc.validate()`), serialize & commit verbatim via `store.initialize_once(&bytes, &family_specs(), FAMILY_INIT_MARKER)?` preserving exact domain `revision`, `prev_sha256`, `next_id`, `nodes`, `pending`, `rainbow_slot`, and run best-effort non-forced shadow publish (`store.project(engine_rev, "family.json", false)`). Leave legacy `<common>/vwt/family.json` untouched!
   - **Mutations (`FamilyStore::change`):**
     - Acquire `<common>/vwt/family.lock` (serializing callbacks so non-pure callbacks inspecting Git/time NEVER blindly replay!).
     - Open `family-store/family.db` with `Durability::Full` (direct-only SQLite mutations regardless of env — ZERO daemon spawn!).
     - Ensure migration if legacy `family.json` exists and DB is uninitialized; otherwise if uninitialized and no legacy exists, work from virtual `FamilyDocument::default()` (note: if the edit is a no-op and `doc == original`, return `(out, doc)` WITHOUT persisting a rev-0 document!).
     - Read `(engine_rev, current_val)` via `Store::snapshot()` (when marked) in ONE transaction.
     - Run `edit(&mut doc)?`, check no-op (`doc == original` → return unchanged without bumping domain or engine revision!), validate `doc.validate()?`, compute deterministic `prev_sha256` of the previous unmarked logical JSON (for virtual rev 0 → `prev_sha256 = None`, `revision = 1`; for `revision >= 1` → `prev_sha256 = Some(sha256_hex(prev_canonical_json))`, `revision = revision.checked_add(1)?`), then:
       - If DB was uninitialized (standalone genesis without `D2-03`): commit via `store.initialize_once(&next_bytes, &family_specs(), FAMILY_INIT_MARKER)?` (if `AlreadyInitialized`, return conflict error — do NOT blindly replay non-pure callback!).
       - If DB was already marked: commit via `store.write_json(&next_bytes, &family_specs(), Some(engine_rev))?` (on `JsonslugError::Conflict`, return explicit conflict error without replaying non-pure edits!).
     - After SQLite commit succeeds, run best-effort non-forced `store.project(new_engine_rev, "family.json", false)` (log/ignore projection I/O error so SQLite commit is NEVER rolled back!).

4. **Strict Shadow Reader, Flush Report, FTS5 Search, & Eviction (`family/shadow.rs`, `family/store.rs`, `family/mod.rs`):**
   - Preserve `FamilyStore::new(&Path) -> Self` (non-creating), `FamilyStore::read(&self) -> WtResult<FamilyDocument>` (strictly non-creating read-only!), and ALL existing free functions in `vibe_wt::family::*`.
   - Expose public methods on `FamilyStore` (and re-export `ShadowFlushReport` / `ProjectionStatus` if needed from `family/mod.rs`):
     - `pub fn db_path(&self) -> PathBuf` (`<common>/vwt/family-store/family.db`)
     - `pub fn shadow_path(&self) -> PathBuf` (`<common>/vwt/family-store/family.json`)
     - `pub fn is_initialized(&self) -> WtResult<bool>` (non-creating check: `open_existing` returns `Some(s)` && `s.has_init_marker(FAMILY_INIT_MARKER)?`)
     - `pub fn read_shadow(&self) -> WtResult<FamilyDocument>` (`family/shadow.rs`: bounded no-follow read of `family-store/family.json`, strict duplicate-key parse, validate top-level `_projection` object `{engine == "jsonslug", source == "family.db", read_only == true, revision: u64}` with NO extra keys in `_projection`, strip ONLY `_projection`, strictly decode `FamilyDocument` with `deny_unknown_fields`, and call `doc.validate()`!)
     - `pub fn flush_shadow(&self) -> WtResult<ShadowFlushReport>` (`{ engine_revision: u64, projection_status: ProjectionStatus, projection_revision: Option<u64>, journal_mode: String }`): opens initialized DB (fails cleanly if uninitialized), runs synchronous non-forced `store.project(engine_rev, "family.json", false)`, and reads `projection_revision` from `store.projection_revision()?` (the TRUE persisted last-published rev, NOT the attempted rev on `Conflict`/`Failed`!).
     - `pub fn search_nodes(&self, query: &str, limit: usize) -> WtResult<Vec<FamilyNode>>`: strictly non-creating `Store::open_existing` + `has_init_marker` check + `store.search("nodes", query, limit)?` deserialized to `Vec<FamilyNode>` (returns `Ok(vec![])` when DB is absent or pristine-unmarked!).
     - `pub fn evict_if_running(&self, opts: &jsonslug::daemon::Options) -> WtResult<bool>`: calls `jsonslug::daemon::evict_if_running(opts, &self.db_path())`.
   - Add a `pub(crate)` test/internal helper if needed to inspect `Durability::Full` (`synchronous_mode()`) on the real family write opener so `d2_fam_` verifies `synchronous == 2` on the actual family writer path!

5. **C1 / H7 Ordinary Branch-Deletion Source-OID CAS (`git/integration.rs`, `ops_remove.rs`, `ops_remove/branch_delete.rs`):**
   - In `crates/vibe-wt/src/git/integration.rs` (currently 546 lines — keep `< 600`!):
     - Add `pub source_oid: Option<String>` to `IntegrationCheck` populated from the exact evaluated unambiguous local ref `refs/heads/<branch>` during integration checking!
   - Extract `crates/vibe-wt/src/ops_remove/branch_delete.rs` (keeping `ops_remove.rs` 542 lines well below `< 600`!):
     - When deleting a local branch in ordinary (non-`--force-delete`) removal after `is_integrated()`:
       1. Require `expected_oid = integration.source_oid.as_deref()` (if `None`, refuse deletion cleanly and retain branch!).
       2. Recheck live Git checkout occupancy (`git worktree list --porcelain -z`) so a branch checked out in any other worktree is NEVER deleted!
       3. Execute `git update-ref -d refs/heads/<branch> <expected_oid>`!
       4. If `update-ref` fails (e.g. concurrent ref advance between proof and delete), retain the branch and return a clear diagnostic — NEVER fall back to name-only `git branch -D`!
     - Keep `--force-delete` behavior intact and keep all 6 safety gates, non-leaf protection, and `expected_target_oid` merge CAS untouched. Do NOT call `evict_db` on ordinary linked-worktree removal (`H8`).

6. **Fixture Alignment (`family/tests.rs`, `tests/wtf_family_store.rs`, `tests/wtf_dirty_transfer.rs`, `crates/vibe-cli/tests/cli_wt_family.rs`):**
   - Update `crates/vibe-cli/tests/cli_wt_family.rs` (lines 89-91, 152, 231, 253) to read authoritative `FamilyStore::new(&common_dir).read()` for domain assertions while preserving the dry-run no-`.git/vwt` assertion at line 116!
   - Update `crates/vibe-wt/tests/wtf_dirty_transfer.rs:208` absence assertion to also verify `!common.join("vwt/family-store/family.db").exists()` and `!common.join("vwt/family-store/family.json").exists()`.
   - Update `crates/vibe-wt/tests/wtf_family_store.rs` and `crates/vibe-wt/src/family/tests.rs` where legacy file-byte-stability or whitespace-corruption tests were asserting on old `vwt/family.json` directly: assert unchanged authoritative domain/engine revisions + shadow bytes on no-op reconcile, forced engine CAS conflict on an interleaved direct SQLite write, AND preserve separate corrupt-legacy-before-migration coverage!

## Mandatory Witnesses (`crates/vibe-wt/tests/d2_family_jsonslug.rs`)
Write focused tests prefixed `d2_fam_` proving:
1. `d2_fam_legacy_migration_race_and_crash_gap`: legacy `vwt/family.json` at domain revision `731` with nodes+pending+rainbow slots migrates atomically under multi-thread race preserving exact domain revision `731`, slots, pending, and untouched legacy `vwt/family.json`; also test pre-marker rev-0 DB crash gap recovers cleanly by migrating legacy data!
2. `d2_fam_mutation_durability_shadow_and_strict_envelope`: mutation bumps domain revision `731 -> 732`, actual family write handle reports `synchronous == 2` (`FULL`), shadow `family-store/family.json` contains valid `_projection` parsed by `read_shadow()`, while corrupted/bad `_projection` and unknown domain fields are rejected!
3. `d2_fam_forced_engine_cas_conflict_no_replay`: interleaved external engine write between snapshot and commit fails closed with conflict without replaying non-pure callback side effects, and `flush_shadow` on externally edited shadow returns `ProjectionStatus::Conflict` with truthful previous/null `projection_revision`!
4. `d2_fam_read_noncreating_and_readonly`: `FamilyStore::read()` creates zero files on a fresh repo, and reads a migrated DB cleanly even when `family-store/` is read-only (`0500`/`0400` on Unix)!
5. `d2_fam_fts_search_nodes`: `search_nodes("feat/a-b", 10)` hits indexed FTS5 node and returns empty on an uninitialized repo without creating any files!
6. `d2_fam_ordinary_remove_branch_cas_and_occupancy`: (C1) advancing `refs/heads/<branch>` between integration proof and branch deletion retains the new commit safely, and a branch checked out elsewhere is retained; (H8) ordinary linked worktree removal leaves `family-store/family.db` intact without evicting it!

## Mandatory Verification Gates (Run ALL Before Committing)
```bash
set -euo pipefail
FILES=(
  crates/vibe-wt/src/git/integration.rs
  crates/vibe-wt/src/family/mod.rs
  crates/vibe-wt/src/family/store.rs
  crates/vibe-wt/src/family/backend.rs
  crates/vibe-wt/src/family/migration.rs
  crates/vibe-wt/src/family/shadow.rs
  crates/vibe-wt/src/family/tests.rs
  crates/vibe-wt/src/ops_remove.rs
  crates/vibe-wt/src/ops_remove/branch_delete.rs
  crates/vibe-wt/tests/wtf_family_store.rs
  crates/vibe-wt/tests/wtf_dirty_transfer.rs
  crates/vibe-wt/tests/d2_family_jsonslug.rs
  crates/vibe-cli/tests/cli_wt_family.rs
)
rustfmt --edition 2024 --check "${FILES[@]}"
for f in "${FILES[@]}"; do
  n=$(wc -l < "$f")
  echo "$f: $n"
  if [ "$n" -ge 600 ]; then echo "LINE CAP EXCEEDED: $f ($n)"; exit 1; fi
done
cargo check --locked -p vibe-wt --all-targets
cargo check --locked -p vibe-wt --all-targets --no-default-features
cargo check --locked -p vibe-cli --all-targets
TMPDIR=/tmp cargo test --locked -p vibe-wt --test d2_family_jsonslug d2_fam_
TMPDIR=/tmp cargo test --locked -p vibe-wt --test wtf_family_store --test wtf_dirty_transfer
TMPDIR=/tmp RUST_TEST_THREADS=1 cargo test --locked -p vibe-wt
TMPDIR=/tmp RUST_TEST_THREADS=1 cargo test --locked -p vibe-wt --no-default-features
TMPDIR=/tmp cargo test --locked -p vibe-cli --test cli_wt_family
TMPDIR=/tmp cargo test --locked -p vibe-cli --bin vibe dir_prober
CC_x86_64_pc_windows_gnu=x86_64-w64-mingw32-gcc \
AR_x86_64_pc_windows_gnu=x86_64-w64-mingw32-ar \
cargo check --locked --target x86_64-pc-windows-gnu -p vibe-wt --all-targets
TREE=$(cargo tree --locked -p jsonslug --edges all)
if grep -E '(^|[^[:alnum:]_])vibe-' <<<"$TREE"; then exit 1; else rc=$?; [ "$rc" -eq 1 ] || exit "$rc"; fi
FG=$(cargo xtask fs-guard check)
printf '%s\n' "$FG"
grep -E '^fs-guard: ok.*; 0 stale\)$' <<<"$FG"
cargo xtask conform check
```

When all gates pass, stage ONLY files in the Allowed Write Area, commit locally on `d2/D2-02` (Conventional Commit, zero AI attribution, NO push), and report exact commit hash, per-file line counts, and gate results.

Placement: this machine (local), the user named it.
