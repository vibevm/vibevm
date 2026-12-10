##subagent-quiet-clause

# Mode 3 Worker Packet — Wave 3a (`D2-03`): `vibe-wt` First-Command Initialization, Read-Only Overlay vs Recovery Reconcile, `vwt syncdb`, & `WtEnv` Isolation

- **Campaign:** `vibevm-jsonslug-integration-2026-12`
- **Entry:** `D2-03`
- **Branch:** `d2/D2-03` (branched from `f40d971c8`)
- **Worktree:** `/data/orca/workspaces/vibevm/vibevm-builder-6`
- **Spec Anchor:** `spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-INTEGRATION`

## Standing Rules (Bind This Task)
1. **Strict `< 600` physical lines** (`wc -l < 600`) on EVERY added or modified `.rs` file! Watch tight files: `cli/mod.rs` (543), `cli/dispatch.rs` (518), `ops_switch.rs` (486) — keep new logic in `family/init.rs` and `cli/syncdb.rs`!
2. **Zero AI/tool attribution** in commit messages, code, or comments (`Co-authored-by` forbidden). Do NOT run `git push`.
3. **No `.unwrap()`/`.expect()` in domain library paths** (`conform.toml`), no raw `std::env::var*` outside `crates/vibe-wt/src/env.rs`, and no `unsafe` code.
4. **Do NOT touch `Cargo.lock`, `crates/jsonslug/**`, or `crates/vibe-cli/**`** (Wave 3b `D2-04` runs in parallel on `vibe-cli` and `Cargo.lock`!).
5. **Commit locally** as one clean Conventional Commit on `d2/D2-03` once ALL mandatory gates pass.

## Allowed Read Area
- `/data/git/vibevm/campaigns/vibevm-jsonslug-integration-2026-12/CONTRACT.md` (§§1, 4)
- `/data/git/vibevm/campaigns/vibevm-jsonslug-integration-2026-12/entries/D2-03.md`
- `crates/vibe-wt/**`
- `crates/jsonslug/src/{lib.rs,store/mod.rs,projection/status.rs}` (read-only)

## Allowed Write Area (EXACT — Do NOT edit files outside this list!)
- `crates/vibe-wt/src/env.rs`
- `crates/vibe-wt/src/family/mod.rs`
- `crates/vibe-wt/src/family/init.rs` (new)
- `crates/vibe-wt/src/family/reconcile.rs`
- `crates/vibe-wt/src/cli/mod.rs`
- `crates/vibe-wt/src/cli/dispatch.rs`
- `crates/vibe-wt/src/cli/dispatch/commands.rs`
- `crates/vibe-wt/src/cli/family.rs`
- `crates/vibe-wt/src/cli/syncdb.rs` (new)
- `crates/vibe-wt/src/ops_switch.rs`
- `crates/vibe-wt/src/ops_remove/prune.rs`
- `crates/vibe-wt/src/recover/mod.rs`
- `crates/vibe-wt/tests/wtf_family_cli.rs`
- `crates/vibe-wt/tests/d2_syncdb_and_init.rs` (new)

## Exact Implementation Specification

1. **Factor `family/reconcile.rs` into Three Explicit Operations (Gate F #2):**
   - `pub fn overlay_live_inventory(store: &FamilyStore) -> WtResult<FamilyDocument>` (or taking `(doc: &FamilyDocument, live: &[GitWorktree]) -> FamilyDocument` plus a store wrapper): pure, side-effect-free live Git overlay using `store.read()?` + live `git worktree list --porcelain -z` WITHOUT calling `FamilyStore::change`, WITHOUT creating DB/lock/shadow, and WITHOUT mutating any `PendingOp` phase to `Partial`!
     - Use this in `ops_remove/prune.rs` when `dry_run == true` (so fresh `vwt prune --dry-run` creates ZERO `vwt/` files, and initialized `vwt prune --dry-run` changes NEITHER revision NOR pending ops!).
     - Use this as the read-only fallback in `cli/family.rs` when unprivileged read-only filesystem permissions prevent initializing/reconciling `family.db`!
   - `pub fn register_added_worktree(store: &FamilyStore, added_path: &Path) -> WtResult<FamilyDocument>`: targeted post-add registration for ordinary `vwt switch -c`! Calls `FamilyStore::change` to discover ONLY the newly added checkout from live Git inventory, assigning it the next monotonic `wtN` + rainbow slot (attached to primary if primary exists) while **preserving ALL existing `PendingOp` phases untouched** (NEVER flipping an unrelated in-flight `PendingPhase::Transferring` op to `Partial`!).
   - Keep `pub fn reconcile(store: &FamilyStore) -> WtResult<FamilyDocument>` as explicit full recovery reconciliation (used by `syncdb`, `remove`, `merge`, `switch --child`).

2. **First-Command Initialization (`crates/vibe-wt/src/family/init.rs`):**
   - Export `InitReport { pub initialized: bool, pub migrated: bool, pub revision: u64 }` and `pub fn ensure_initialized(common_dir: &Path) -> WtResult<InitReport>` (re-exported from `family/mod.rs`):
     - First check `store.is_initialized()?`: if `true`, return `Ok(InitReport { initialized: false, migrated: false, revision: store.read()?.revision })` immediately as a fast no-op (NEVER touching live `PendingOp`s or bumping revision!).
     - If legacy `<common_dir>/vwt/family.json` exists, trigger atomic migration via `store.migrate_legacy_if_needed()` (or a single `FamilyStore` helper inside `init.rs` / `store.rs` — remember `store.rs` is NOT in D2-03's write area! Check `backend.rs`/`store.rs`/`migration.rs` visibility first: `FamilyStore::change` already acquires `family.lock`, opens `family.db` with `Durability::Full`, and runs `self.migrate(&mut db)?`! So a no-op `store.change(|_| Ok(()))` when legacy exists migrates legacy cleanly AND returns the migrated doc, while when NO legacy exists, seeding live Git inventory inside `store.change(...)` initializes `family.db` at domain rev 1 with `wt0..wtN` + rainbow slots and publishes shadow `family.json`!). Double-check exact `FamilyStore::change` lines in `crates/vibe-wt/src/family/store.rs` — notice `store.rs:57-59` returns early if `before == after` AFTER calling `self.migrate(&mut db)?`! That means `self.migrate(&mut db)?` ALREADY runs and persists the migrated DB + shadow inside `change` even when `edit` is a no-op! And if no legacy exists, `before` is `FamilyDocument::default()` (empty), so seeding `wt0..wtN` from live Git inventory makes `before != after`, commits genesis at rev 1, and flushes shadow `family.json`! That's SO clean!
   - Add a helper `is_readonly_fs_error(err: &WtError) -> bool` that distinguishes genuine read-only / `EACCES` / `EROFS` permission errors from symlink/corruption/invalid-schema/unsafe-path errors (NEVER mask corrupt `family.json`, symlinks, or foreign DB errors as read-only fallback!).
   - **Hook `ensure_initialized` on validated repo-scoped verbs:**
     - `switch` (and after ordinary `switch -c` succeeds in `ops_switch.rs`, call `register_added_worktree` so the newly created checkout immediately receives `wtN` + rainbow slot without touching unrelated in-flight pending ops — do NOT run it on `switch --child`, which already handles its own `reserve_create`/`commit_create`!)
     - `list`, `df`, `doctor`, `for-each`, `family`, `merge`, `remove`, `prune` (ONLY when `!dry_run`!), `step`, `eval`, `hooks`, `trash`.
     - For read-only inspection verbs (`list`, `df`, `family` display): if `ensure_initialized` fails with confirmed `is_readonly_fs_error(&e)`, emit a concise warning on stderr and continue rendering live Git / `overlay_live_inventory`! For mutating verbs (`switch`, `remove`, `merge`, `prune`, `syncdb`), fail closed!
     - **Strictly EXCLUDED (ZERO DB/lock/shadow creation):** `--help`, `--version`, parse errors, `shell-init`, `shell`, `statusline`, `recover`, `approvals`, hidden `internal ...`, and `--dry-run` previews (`prune --dry-run`)!

3. **`vwt syncdb` (`crates/vibe-wt/src/cli/syncdb.rs`, `cli/mod.rs`, `cli/dispatch.rs`, `recover/mod.rs`):**
   - Add `Syncdb(SyncDbArgs)` (`#[command(name = "syncdb")]`) in `crates/vibe-wt/src/cli/mod.rs` (reusing global `--json`, NO `--force`, NO `--no-flush`, NO extra duplicate `--json` flag!).
   - Add one dispatch arm in `crates/vibe-wt/src/cli/dispatch.rs` bypassing the general init hook so `syncdb` runs `ensure_initialized` ONCE and threads its exact `InitReport` through!
   - Verify `crates/vibe-wt/src/recover/mod.rs` classifies `Syncdb` as mutating (not read-only).
   - In `crates/vibe-wt/src/cli/syncdb.rs`:
     1. Resolve verified `RepoContext` (`common_dir`).
     2. Run `let init = ensure_initialized(&common_dir)?;`
     3. Capture `revision_before = init.revision` (domain revision BEFORE reconciliation — or pre-reconcile `store.read()?.revision`).
     4. Run full `let doc = family::reconcile(&store)?;` (`revision_after = doc.revision`, `changed = revision_after != revision_before`).
     5. Run synchronous non-forced `let flush = store.flush_shadow()?;` (reading truthful `flush.projection_revision: Option<u64>`, `flush.projection_status`, `flush.journal_mode`).
     6. Determine `ok`: `true` iff `matches!(flush.projection_status, ProjectionStatus::Published | ProjectionStatus::Unchanged)` (check exact `ProjectionStatus` variants in `crates/jsonslug/src/projection/status.rs`!). If `Conflict` / `Failed` / `Stale`, DB stays committed, `ok = false`, `error = Some(...)`, and process exits `1` (still emitting the single valid JSON object on stdout when `--json` is set!).
     7. Exact `--json` fields: `ok`, `db_path`, `shadow_path`, `initialized`, `migrated`, `revision_before`, `revision_after`, `changed`, `nodes` (count), `pending` (count), `partial_op_ids` (sorted `Vec<String>`), `journal_mode`, `projection_status`, `projection_revision` (`Option<u64>`), `error` (`Option<String>`).
     8. Deterministic human summary when not `--json` (respecting `--quiet`).

4. **`WtEnv` jsonslug Isolation (`crates/vibe-wt/src/env.rs`):**
   - Capture optional `jsonslug_mode: Option<String>` (`JSONSLUG_MODE`) and `jsonslug_runtime_dir: Option<PathBuf>` (`JSONSLUG_RUNTIME_DIR`) ONLY in `crates/vibe-wt/src/env.rs` (already in `conform.toml` `env_roots`), defaulting to `None` in `WtEnv::empty()` with clean accessors and ZERO implicit daemon spawning!

## Mandatory Witnesses (`crates/vibe-wt/tests/d2_syncdb_and_init.rs`)
Write focused tests prefixed `d2_sync_` proving:
1. `d2_sync_ordinary_switch_c_initializes_and_preserves_inflight_pending`: ordinary `vwt switch -c feat/first` on a brand-new repo creates `family-store/family.db` + shadow `family-store/family.json` with BOTH `wt0` (primary) and `wt1` (`feat/first`, slot 1); and running another ordinary `vwt switch -c feat/second` while an unrelated `PendingPhase::Transferring` reservation exists registers `wt2` while leaving that unrelated reservation's phase `Transferring` (NOT flipped to `Partial`!).
2. `d2_sync_first_command_list_and_excluded_verbs`: `vwt list` on a fresh repo initializes `family-store/family.db` (`wt0`); while `vwt --help`, `vwt --version`, `vwt shell-init bash`, and fresh `vwt prune --dry-run` create ZERO `vwt/` files! Also assert initialized `vwt prune --dry-run` changes NEITHER revision NOR pending op phases!
3. `d2_sync_syncdb_reconciles_and_is_idempotent`: `vwt syncdb --json` reconciles an externally created `git worktree add`, bumps domain revision once, reports truthful `projection_revision`, publishes shadow `family-store/family.json`, and repeat `vwt syncdb --json` reports `changed: false` with identical `revision_before == revision_after`.
4. `d2_sync_syncdb_shadow_conflict_exits_one_and_preserves_bytes`: editing shadow `family-store/family.json` externally and running `vwt syncdb --json` after an external `git worktree add` commits DB reconciliation, emits ONE valid JSON object with `ok: false`, exact prior `projection_revision` (NOT attempted rev!), exits `1`, and leaves the user's edited shadow bytes untouched!
5. `d2_sync_readonly_repo_degrades_list_and_family_but_fails_syncdb`: on an unprivileged read-only `.git` repo (`0555`/`0500` on Unix), `vwt list` AND `vwt family` succeed cleanly from live Git overlay while `vwt syncdb` fails cleanly with exit `1`!

## Mandatory Verification Gates (Run ALL Before Committing)
```bash
set -euo pipefail
FILES=(
  crates/vibe-wt/src/env.rs
  crates/vibe-wt/src/family/mod.rs
  crates/vibe-wt/src/family/init.rs
  crates/vibe-wt/src/family/reconcile.rs
  crates/vibe-wt/src/cli/mod.rs
  crates/vibe-wt/src/cli/dispatch.rs
  crates/vibe-wt/src/cli/dispatch/commands.rs
  crates/vibe-wt/src/cli/family.rs
  crates/vibe-wt/src/cli/syncdb.rs
  crates/vibe-wt/src/ops_switch.rs
  crates/vibe-wt/src/ops_remove/prune.rs
  crates/vibe-wt/src/recover/mod.rs
  crates/vibe-wt/tests/wtf_family_cli.rs
  crates/vibe-wt/tests/d2_syncdb_and_init.rs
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
TMPDIR=/tmp cargo test --locked -p vibe-wt --test d2_syncdb_and_init d2_sync_
TMPDIR=/tmp cargo test --locked -p vibe-wt --test wtf_family_cli
TMPDIR=/tmp RUST_TEST_THREADS=1 cargo test --locked -p vibe-wt
TMPDIR=/tmp RUST_TEST_THREADS=1 cargo test --locked -p vibe-wt --no-default-features
TMPDIR=/tmp cargo test --locked -p vibe-cli --test cli_wt_family
CC_x86_64_pc_windows_gnu=x86_64-w64-mingw32-gcc \
AR_x86_64_pc_windows_gnu=x86_64-w64-mingw32-ar \
cargo check --locked --target x86_64-pc-windows-gnu -p vibe-wt --all-targets
FG=$(cargo xtask fs-guard check)
printf '%s\n' "$FG"
grep -E '^fs-guard: ok.*; 0 stale\)$' <<<"$FG"
cargo xtask conform check
```

When all gates pass, stage ONLY files in the Allowed Write Area, commit locally on `d2/D2-03` (Conventional Commit, zero AI attribution, NO push), and report exact commit hash, per-file line counts, and gate results.

Placement: this machine (local), the user named it.
