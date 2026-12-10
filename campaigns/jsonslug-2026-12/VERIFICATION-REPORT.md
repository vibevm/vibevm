# Verification Report — Cycle D1 (`jsonslug-2026-12`)

- **Campaign:** `jsonslug-2026-12`
- **VibeSDD Change:** `chg-c7d087fa709baad5e0e1049952adba33`
- **Spec Anchor:** `PROP-074#JSONSLUG-ENGINE` / `PROP-074#JSONSLUG-ENGINE-SPEC` (`impl/done`)
- **Date:** 2026-12-10
- **Branch:** `main` (unpushed locally; awaiting owner push instruction)

## 1. Accepted Commit Chain

| Wave / Entry | Commit | Summary |
|---|---|---|
| Wave 0 (`JSL-00`) | `3cf76c1b2` | Declare `PROP-074#JSONSLUG-ENGINE` / `#JSONSLUG-ENGINE-SPEC` and open VibeSDD change |
| Wave 1 (`JSL-01`) | `cb4474495` | Standalone `crates/jsonslug` (zero `vibe-*` deps), private no-follow FS, SQLite 3.53.2 JSONB + FTS5 + WAL/DELETE fallback + `u64` revision CAS |
| Wave 2 (`JSL-02`) | `9bd49a381` | Parsed-AST SQL hot path, killable `jaq` 3.1.2 subprocess evaluator (`BoundedEvalUnavailable` fail-closed), transactional `eval_write`, cross-process rev-ordered shadow JSON projection |
| Wave 3 (`JSL-03`) | `14094cabb` | Cross-OS detached single-leader per-user multiplexing daemon, bidirectional HMAC-SHA256 loopback IPC, `spawn.lock`/`daemon.lock`, LRU eviction, fenced `evict_db`, `OutcomeUnknown` + transactional receipts, `DirectMode`, `jsonslug` CLI + `__eval-worker` |
| Wave 4 (`JSL-04`) | `37c3c99e2` | Canonical JTD `aggregate_distribution_manifest.jtd.json` + codegen, `vibe-wire` 2/3/4/5 component sets + substitution rejection, migrated exhaustive CLI `DistributionComponentName` matches, `xtask` dist build & release tests |
| Wave 5 (`JSL-05`) | `8b5251552` | VVM build/import/install/placer/shim/provenance integration for `jsonslug` (preserving legacy instances, active `jsonslug --version` shim witness) |
| Live-Smoke Fix | `e7b096ee7` | Support Ubuntu/Fedora User-Private-Group (`0775`) non-private ancestor/executable checks + owner/root-owned dir symlinks, and bracketed CLI paths (`.nodes["wt2"].branch`) via `jsonslug::parse_path` |
| Wave 6 (`JSL-06`) | Closeout commit | `PROP-074` `impl/done`, regenerated `specmap.json`, campaign closeout & this verification report |

## 2. Candidate Binary Artifacts (SHA-256)

| Binary | Target | SHA-256 |
|---|---|---|
| `target/debug/vibe` | `x86_64-unknown-linux-gnu` | `00aba67b8d6e426fc880d36e84b22b330f2782b2848f3d9ead210882d5160282` |
| `target/debug/vwt` | `x86_64-unknown-linux-gnu` | `490407454b889cb50f63019220a81ab192667414a8208c333bbab9ee33882df4` |
| `target/debug/jsonslug` | `x86_64-unknown-linux-gnu` | `f1ce9d1268959e363e34b6031b52cd3786eda5a6e55cf03bba80d1888801e602` |
| `target/x86_64-pc-windows-gnu/debug/jsonslug.exe` | `x86_64-pc-windows-gnu` | `3e19cee6a231dc672413fb2b4453bf15a75bdd6cf4ef115a89ec4f542212cfa6` |

## 3. Windows GNU PE32+ & Bundled SQLite Inspection

Command: `x86_64-w64-mingw32-objdump -p target/x86_64-pc-windows-gnu/debug/jsonslug.exe | grep -E 'file format|DLL Name:'`

```text
target/x86_64-pc-windows-gnu/debug/jsonslug.exe:     file format pei-x86-64
	DLL Name: bcryptprimitives.dll
	DLL Name: kernel32.dll
	DLL Name: advapi32.dll
	DLL Name: api-ms-win-core-synch-l1-2-0.dll
	DLL Name: kernel32.dll
	DLL Name: KERNEL32.dll
	DLL Name: msvcrt.dll
	DLL Name: ntdll.dll
	DLL Name: api-ms-win-core-synch-l1-2-0.dll
	DLL Name: USERENV.dll
	DLL Name: WS2_32.dll
```

- Confirmed PE32+ x86-64 (`pei-x86-64`).
- Confirmed **zero external `sqlite3.dll` import** (SQLite 3.53.2 with JSONB + FTS5 statically bundled via `rusqlite 0.40.2`).
- Note: Windows result is cross-compiled and PE-inspected on Linux; native Windows runtime ACL and `CREATE_NO_WINDOW` daemon tests remain a Windows host validation item.

## 4. Verification Gates Summary

| Gate | Result | Exact Evidence |
|---|---|---|
| `rustfmt --edition 2024 --check` | PASS | 0 formatting diffs across all Cycle D1 Rust files |
| `cargo tree -p jsonslug --edges all` | PASS | Zero `vibe-*` dependencies (standalone crate invariant held) |
| `TMPDIR=/tmp cargo test -p jsonslug` | PASS | 27 unit/integration tests passed (1 ignored) + 24 doctests passed (0 failed), including 20-process cold-start leader race and killable `jaq` `until(false; . + 1)`/`repeat(1)` |
| `cargo test -p vibe-wire` | PASS | Full suite passed (2/3/4/5 manifest component sets + substitution rejection) |
| `cargo test -p vibe-bootstrap` | PASS | Full suite passed |
| `cargo xtask check-codegen` | PASS | Canonical JTD matches generated `vibe-wire` output |
| `cargo test -p xtask dist::` | PASS | Full dist/release suite passed with `VIBE_TEST_CURRENT_CLI=target/debug/vibe` (4 unrelated `codegen` tests expect standard `target/debug/deps/libserde-*.rlib` rather than custom `CARGO_TARGET_DIR`) |
| `vibe-cli` `vvm` unit & integration | PASS | 242 unit tests (1 ignored) + 6 integration tests (`env -u NO_COLOR -u VIBE_PLAIN LANG=C.UTF-8 TERM=xterm-256color TMPDIR=/tmp`), incl. live active `jsonslug --version` shim |
| `cargo check --workspace` | PASS | Clean workspace compilation |
| `cargo xtask specmap` | PASS | `10606 spec units, 12369 tagged code items, 11238 edges, 0 suspects, 0 gated orphan(s), 0 unresolved host edge(s)` |
| `target/debug/vibe check` | PASS | `0 errors · 27 warnings · 17 info` |
| `cargo xtask fs-guard check` | PASS | `fs-guard: ok (372 calls across 256 entries; 0 stale)` |
| `cargo xtask conform check` | PASS | `0 new` (`40 crate(s) gated, 8 exempt`; `crates/jsonslug` gated + `crates/jsonslug/src/main.rs` in `env_roots`) |
| Frozen files check (`3cf76c1b2..HEAD`) | PASS | `crates/vibe-cli/src/main.rs` (594 lines) and `crates/vibe-cli/src/commands/vvm/bundle.rs` (600 lines) byte-identical |
| `< 600` physical line-count audit | PASS | `LINE AUDIT OK: max_rs=589 (<600)` across every added/modified `.rs` file in Cycle D1 |

## 5. Live Isolated Candidate Smoke (`target/debug/jsonslug`)

Executed against a fresh temporary `--runtime-dir` and `family.db`:

1. `jsonslug --version` → `jsonslug 1.0.15` (and confirmed `--runtime-dir` was **not** created on `--version`).
2. `jsonslug --runtime-dir "$RT" daemon start` → `{"pid":1704783}` (detached leader started cleanly on standard Linux UPG `0775` paths).
3. `jsonslug ... --db "$DB" import "$SRC" --collection nodes --fts branch` → `{"revision":1,"changed":true}`.
4. `jsonslug ... set '.nodes["wt2"]' '{"branch":"fix/wal-locks","parent_id":"wt1"}'` → `{"revision":2,"changed":true}`.
5. `jsonslug ... get '.nodes["wt2"].branch'` → `"fix/wal-locks"`.
6. `jsonslug ... query '.nodes[] | select(.parent_id == "wt1")'` → `{"branch":"fix/wal-locks","parent_id":"wt1"}`.
7. `jsonslug ... eval '[.nodes | to_entries[] | .key] | sort'` (killable `jaq` subprocess) → `["wt0","wt1","wt2"]`.
8. `jsonslug ... search nodes 'feat/a-b'` (FTS5 punctuation-safe literal search) → `{"branch":"feat/a-b","parent_id":"wt0"}`.
9. `jsonslug ... flush` → `{"revision":2,"projection":"published"}`, emitting sibling `family.json` containing `"wt2"` and `"_projection": {"engine":"jsonslug","source":"family.db","revision":2,"read_only":true}`.
10. `daemon status` → `{"pid":1704783}`, `daemon evict` → `{"evicted":true}`, `daemon stop` → `{"stopping":true}`.
