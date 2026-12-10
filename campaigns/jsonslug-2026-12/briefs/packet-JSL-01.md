##subagent-quiet-clause

# Mode 3 Execution Packet — `JSL-01` (Standalone `crates/jsonslug` Scaffold, Private No-Follow FS, SQLite 3.53.2 WAL/JSONB/FTS5 Engine & `u64` CAS)

You are executing **Wave 1 (`JSL-01`)** of Cycle D1 (`jsonslug-2026-12`) on branch `jsl/JSL-01` rooted at `3cf76c1b26a2f917bde280d48fcdbb0f012d774f`.

## Required Reading (Read Only What Is Listed)
1. `/data/git/vibevm/campaigns/jsonslug-2026-12/CONTRACT.md` (Sections 1, 2, and 6)
2. `/data/git/vibevm/campaigns/jsonslug-2026-12/entries/JSL-01.md`
3. `Cargo.toml` (members, default-members, `[workspace.package]`, `[workspace.dependencies]`)
4. `conform.toml` (`[rust]` `gated`, `gated_pub_doctest`, `env_roots`)
5. Read-only reference for Windows private-ACL / Unix no-follow patterns (do NOT depend on any `vibe-*` crate!):
   - `crates/vibe-wt/src/family/store.rs` (lines 1-60)
   - `crates/vibe-safefs/src/windows_private_file.rs` (if it exists, read-only pattern reference only!)

## Permitted Write Area (Edit ONLY These Files)
- `Cargo.toml`
- `Cargo.lock`
- `conform.toml`
- `crates/jsonslug/Cargo.toml` (NEW)
- `crates/jsonslug/src/lib.rs` (NEW)
- `crates/jsonslug/src/error.rs` (NEW)
- `crates/jsonslug/src/model/mod.rs` (NEW)
- `crates/jsonslug/src/model/revision.rs` (NEW)
- `crates/jsonslug/src/model/collection.rs` (NEW)
- `crates/jsonslug/src/model/path.rs` (NEW)
- `crates/jsonslug/src/model/limits.rs` (NEW)
- `crates/jsonslug/src/platform/mod.rs` (NEW)
- `crates/jsonslug/src/platform/unix.rs` (NEW)
- `crates/jsonslug/src/platform/windows.rs` (NEW)
- `crates/jsonslug/src/platform/replace.rs` (NEW)
- `crates/jsonslug/src/store/mod.rs` (NEW)
- `crates/jsonslug/src/store/schema_v1.sql` (NEW)
- `crates/jsonslug/src/store/open.rs` (NEW)
- `crates/jsonslug/src/store/journal.rs` (NEW)
- `crates/jsonslug/src/store/meta.rs` (NEW)
- `crates/jsonslug/src/store/items.rs` (NEW)
- `crates/jsonslug/src/store/index.rs` (NEW)
- `crates/jsonslug/src/store/fts.rs` (NEW)
- `crates/jsonslug/src/store/transaction.rs` (NEW)
- `crates/jsonslug/src/store/import.rs` (NEW)
- `crates/jsonslug/tests/jsl1_storage.rs` (NEW)

## Detailed Deliverables
1. **Workspace & Conform Enrollment:**
   - In `Cargo.toml`: add `"crates/jsonslug"` to `workspace.members` AND `workspace.default-members`; add under `[workspace.dependencies]`:
     - `jsonslug = { path = "crates/jsonslug", version = "1.0.15" }`
     - `rusqlite = { version = "=0.40.2", features = ["bundled", "modern_sqlite", "serde_json"] }`
     - `jaq-core = "=3.1.2"`
     - `jaq-std = "=3.0.4"`
     - `jaq-json = "=2.0.3"`
   - In `conform.toml`: enroll `"jsonslug"` in `rust.gated` (and check whether `gated_pub_doctest` should include it or follow repo convention; pass `cargo xtask conform check` with `0 new`!).
   - In `crates/jsonslug/Cargo.toml`: inherit `version`, `edition`, `rust-version`, `license-file`, `authors`, `publish`, `repository` from workspace (do **NOT** add `[lints] workspace = true` — root `Cargo.toml` has no `[workspace.lints]`!). Depend ONLY on non-`vibe-*` crates: `rusqlite`, `jaq-core`, `jaq-std`, `jaq-json`, `serde`, `serde_json`, `thiserror`, `clap`, `sha2`, `getrandom`, `tempfile`, `specmark` (`core-ai-native-specmark`), plus `[target.'cfg(unix)'.dependencies] libc.workspace = true` and `[target.'cfg(windows)'.dependencies] windows-sys = { workspace = true, features = ["Win32_Foundation", "Win32_Security", "Win32_Security_Authorization", "Win32_Storage_FileSystem", "Win32_System_Threading", "Win32_System_JobObjects", "Win32_System_Memory"] }`. **ZERO `vibe-*` dependencies** (including `[dev-dependencies]`!).
   - Put `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");` in every module, add clean public doctests on public types/functions as required by `conform`, and include REQ edges on `JsonslugError`!
2. **Standalone Private No-Follow Platform Layer (`crates/jsonslug/src/platform/**`):**
   - Reject relative paths, URI/special names, NUL bytes, traversal (`..`), and symlink/reparse points on parents, DB file, sidecars (`-wal`, `-shm`, `-journal`), and target leaves before any SQLite call.
   - Unix: `0700` dir creation, `0600` private file creation (`O_NOFOLLOW | O_CLOEXEC`), owner/type/mode inspection via opened fd.
   - Windows: private user-SID non-inheriting DACL at creation (`#[allow(unsafe_code)]` ONLY on narrowly audited functions carrying `#[specmark::spec(deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules", reason = "...")]`!), checking `FILE_ATTRIBUTE_REPARSE_POINT` via handle.
   - Atomic same-directory exclusive temp-file write + rename (`replace.rs`).
3. **SQLite 3.53.2 Storage Engine (`crates/jsonslug/src/store/**` + `schema_v1.sql`):**
   - Implement exact `schema_v1.sql` from `CONTRACT.md` §2 (`_meta`, `_root`, `_collections`, `_items`, `_idx` + `_idx_by_item`, `_fts` FTS5 `unicode61`).
   - Safe open (`SQLITE_OPEN_READ_WRITE | SQLITE_OPEN_CREATE | SQLITE_OPEN_NO_FOLLOW`, no `OPEN_URI`), reject foreign / newer-schema (`schema_version != "1"`) DBs cleanly without mutating them (`H2`).
   - Journal negotiation (`journal.rs`): `busy_timeout=5000`, `foreign_keys=ON`, `temp_store=MEMORY`, `synchronous=NORMAL`, `journal_mode=WAL` with returned-mode check + write/read probe; fall back to `DELETE` ONLY on confirmed WAL/shm-unsupported capability error (never on `BUSY`/`LOCKED`/permissions/corruption!), expose `effective_journal_mode()` and a clean injectable capability hook so `H7` tests both confirmed shm-unsupported fallback AND refusal to flip on ordinary busy/permission errors!
   - Atomic single-txn `BEGIN IMMEDIATE` CAS engine (`transaction.rs`, `meta.rs`, `items.rs`, `index.rs`, `fts.rs`):
     - `_meta.revision` stored as canonical decimal `u64`, checked with `checked_add(1)` (rejecting `u64::MAX` overflow!), per-item `rev` stored as 8-byte BE `BLOB`; `expected_rev` checked even on no-ops; logical no-op preserves revision without bumping (`H4`).
     - `_idx` type-tagged `(collection, field, kind, v, item_key)` with `0=null/missing`, `1=false`, `2=true`, `3=i64`, `4=UTF-8 string` — updated atomically with `_items` and `_fts` (rowid = `_items.id`) in ONE transaction!
     - Strict JSON parsing rejecting duplicate keys recursively and rejecting `_projection` as a collection/root key.
   - One-time `import_json(source_path, collection_specs)` checked via `_meta.init_marker` (never `db.exists()`), no-follow bounded read, strict duplicate-key rejection, leaving source untouched on error.

## Hard Constraints
- Every added/modified `.rs` file (including `tests/jsl1_storage.rs`) MUST be strictly **`< 600` physical lines**.
- ZERO `vibe-*` crates anywhere in `cargo tree -p jsonslug --edges all`.
- ZERO production `.unwrap()` / `.expect()`, ZERO unapproved `std::env` reads in `src/`.
- Zero `Co-authored-by` or AI/tool attribution. Do NOT `git push`.

## Mandatory Verification Gates (Run ALL Before Committing Locally on `jsl/JSL-01`)
1. `rustfmt --edition 2024 --check` on every added/modified `.rs` file.
2. `TMPDIR=/tmp bash tools/cargo-test-ran.sh -p jsonslug jsl1_` (must run real `jsl1_` witnesses proving: SQLite 3.53.2 runtime probe for `sqlite_version`, `jsonb`, and `FTS5`; WAL activation + confirmed shm-unsupported DELETE fallback vs refusal to flip on ordinary busy/permission error; `u64` revision CAS conflict + stale no-op + `u64::MAX` overflow; atomic rollback of `_root`/`_items`/`_idx`/`_fts` on failure; newer-schema DB refusal without mutation; symlink rejection on DB/parent/sidecar; duplicate-key rejection & idempotent one-time `import_json`).
3. `cargo test -p jsonslug` (including doctests!).
4. `set -euo pipefail; TREE=$(cargo tree -p jsonslug --edges all); if printf '%s\n' "$TREE" | grep -E '\bvibe-'; then exit 1; fi`
5. `CC_x86_64_pc_windows_gnu=x86_64-w64-mingw32-gcc AR_x86_64_pc_windows_gnu=x86_64-w64-mingw32-ar cargo build --target x86_64-pc-windows-gnu -p jsonslug --lib`
6. `set -euo pipefail; FG=$(cargo xtask fs-guard check); printf '%s\n' "$FG"; printf '%s\n' "$FG" | grep -E '; 0 stale\)'`
7. `cargo xtask conform check` (verify `0 new`).
8. `wc -l` on every added/modified `.rs` file (verify ALL `< 600` and report exact final line counts in your completion message!).

Commit cleanly on `jsl/JSL-01` with a Conventional Commit message (no `Co-authored-by`, no push) and report exact commit hash, line counts, and gate results.

Placement: this machine (local), the user named it.
