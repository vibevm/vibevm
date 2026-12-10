# Mode 2 Plan (Post-Gate F Revised) — Cycle D1: `jsonslug-2026-12`

- **Campaign:** `jsonslug-2026-12`
- **VibeSDD Change:** `chg-c7d087fa709baad5e0e1049952adba33`
- **Master Vision:** `/home/olegchir/.gemini/antigravity-cli/brain/a33b0468-3d65-43f9-8657-c62bbc69fc7d/jsonslug-vision.md`
- **Frozen Contract:** [CONTRACT.md](CONTRACT.md)
- **Triage:** [audit/TRIAGE.md](audit/TRIAGE.md)
- **Gate F Review:** [audit/raw/gate-f-review.md](audit/raw/gate-f-review.md) (all 8 blockers resolved below)
- **Baseline Pin:** `3cf76c1b26a2f917bde280d48fcdbb0f012d774f` (`JSL-00`)

## Execution DAG (100% Green Compilation per Wave, Strict `< 600`-Line Cap on Every Added/Modified `.rs`, Zero `vibe-*` Deps in `crates/jsonslug`)

```text
Wave 0 (Coordinator): JSL-00 (PROP-074 #JSONSLUG-ENGINE anchor — accepted 3cf76c1b2)
    │
    ▼
Wave 1: JSL-01 (Workspace Cargo.toml + conform.toml gated enrollment + standalone crates/jsonslug scaffold: platform private no-follow FS, SQLite 3.53.2 WAL + confirmed-shm-unsupported DELETE fallback, JSONB _root/_collections/_items, type-tagged _idx, FTS5, u64 revision CAS, import_json + Windows GNU --lib build)
    │
    ▼
Wave 2: JSL-02 (Two-layer jq + jaq engine & cross-process ordered shadow JSON projection: parsed AST SQL fast-path + result/byte caps + EXPLAIN QUERY PLAN point+indexed + quoted literal FTS5 + strict killable-helper jaq evaluator returning BoundedEvalUnavailable without helper + transactional eval_write + cross-process rev-ordered shadow projection with SHA-256 conflict guard)
    │
    ▼
Wave 3: JSL-03 (Cross-OS detached per-user single-leader multiplexing daemon + bidirectional HMAC-SHA256 loopback IPC + spawn.lock/daemon.lock + LRU idle close + fenced evict_db + DirectMode + conform.toml env_roots for jsonslug/src/main.rs + jsonslug CLI binary + __eval-worker + 20-process stress & Windows GNU --bin jsonslug.exe link!)
    │
    ▼
Wave 4: JSL-04 (Distribution wire schema & native dist producer: canonical JTD -> cargo xtask codegen -> check-codegen; vibe-wire 2/3/4/5 sets; migrate 3 exhaustive DistributionComponentName CLI matches in vvm/{store_names,store,bundle/{archive,unpacked}}.rs; extract xtask/src/dist/build/components.rs & add jsonslug to xtask dist build + release tests + vibe-bootstrap tests)
    │
    ▼
Wave 5: JSL-05 (VVM packaging, shims & provenance: extract vvm/provenance/which.rs; wire jsonslug across vvm/{builder,install,import,placer,placer_integrity,env_shim,error,provenance}, cli/vvm.rs, tests/vvm.rs — executing active jsonslug --version shim)
    │
    ▼
Wave 6 (Coordinator): JSL-06 (cargo build --bin vibe --bin vwt --bin jsonslug, Windows GNU jsonslug.exe link + PE32+/DLL import inspection, promote PROP-074 #JSONSLUG-ENGINE to impl/done, specmap, vibe check, cargo check --workspace, check-codegen, fs-guard 0 stale, conform 0 new, full test suites + live isolated CLI/daemon/jaq/FTS5/shadow smoke, VERIFICATION-REPORT.md)
```

## Entry Registry (Executable Line-Budget + Non-Pipefail-Safe `fs-guard` / `cargo tree` / `conform` Gates)

| Entry | Wave | Depends On | Write Area | Bounded Witness + Structural Gates | State |
|---|---|---|---|---|---|
| `JSL-00` | 0 | — | `vibevm/vibespecs/common/PROP-074-user-project.xml`, `vibevm/vibespecs/changes/chg-c7d087fa709baad5e0e1049952adba33/**` | `target/debug/vibe check` | `accepted 3cf76c1b2` |
| [JSL-01](entries/JSL-01.md) | 1 | `JSL-00` | `Cargo.toml`, `Cargo.lock`, `conform.toml`, `crates/jsonslug/{Cargo.toml,src/{lib,error,model/**,platform/**,store/**}.rs,src/store/schema_v1.sql,tests/jsl1_storage.rs}` | `jsl1_` + `cargo test -p jsonslug` + `cargo tree` zero `vibe-*` + Windows GNU `--lib` + `<600` line audit + `fs-guard` exact `0 stale` + `conform` `0 new` | `accepted cb4474495` |
| [JSL-02](entries/JSL-02.md) | 2 | `JSL-01` | `crates/jsonslug/src/{lib.rs,query/**,eval/**,projection/**}`, `crates/jsonslug/tests/{jsl2_query_and_jaq.rs,jsl2_projection.rs}` | `jsl2_` + `cargo test -p jsonslug` + Windows GNU `--lib` + `<600` line audit + `fs-guard` exact `0 stale` + `conform` `0 new` | `accepted 9bd49a381` |
| [JSL-03](entries/JSL-03.md) | 3 | `JSL-02` | `conform.toml`, `crates/jsonslug/{Cargo.toml,src/{lib.rs,main.rs,daemon/**,cli/**},tests/{jsl3_daemon_leader.rs,jsl3_cli_and_direct.rs}}` | `jsl3_` + `cargo test -p jsonslug` + `cargo build --bin jsonslug` + Windows GNU `--bin jsonslug` link + `<600` line audit + `fs-guard` exact `0 stale` + `conform` `0 new` | `accepted 14094cabb` |
| [JSL-04](entries/JSL-04.md) | 4 | `JSL-03` | `schemas/distribution/e1/aggregate_distribution_manifest.jtd.json`, `crates/vibe-wire/src/generated/distribution/e1/aggregate_distribution_manifest/mod.rs`, `crates/vibe-wire/src/behaviour/release_manifest{,.rs,/validation.rs,/error.rs}`, `xtask/src/dist/{build.rs,build/components.rs,build/tests.rs,release/tests.rs}`, `crates/vibe-bootstrap/tests/validation.rs`, `crates/vibe-cli/src/commands/vvm/{store_names.rs,store.rs,bundle/{archive.rs,unpacked.rs}}` | `cargo xtask check-codegen` + `vibe-wire` + `vibe-bootstrap` + `xtask` + `cargo check -p vibe-cli --bin vibe` + `main.rs`/`bundle.rs` diff + `<600` line audit + `fs-guard` exact `0 stale` + `conform` `0 new` | `accepted 37c3c99e2` |
| [JSL-05](entries/JSL-05.md) | 5 | `JSL-04` | `crates/vibe-cli/src/cli/vvm.rs`, `crates/vibe-cli/src/commands/vvm/{store_tests.rs,builder.rs,install.rs,install/freshness/tests.rs,import.rs,import_tests.rs,placer.rs,placer_integrity.rs,placer_tests.rs,env_shim.rs,env_tests.rs,error.rs,provenance.rs,provenance/which.rs,remove_tests.rs,bundle/{tests.rs,integrity_tests.rs}}`, `crates/vibe-cli/tests/vvm.rs` | `vibe-cli` `vvm` unit + integration + `cargo check -p vibe-cli --all-targets` + `main.rs`/`bundle.rs` diff + `<600` line audit + `fs-guard` exact `0 stale` + `conform` `0 new` | `accepted 8b5251552` |
| [JSL-06](entries/JSL-06.md) | 6 | `JSL-05` | `vibevm/vibespecs/common/PROP-074-user-project.xml`, `specmap.json`, `campaigns/jsonslug-2026-12/VERIFICATION-REPORT.md` | `cargo build --bin vibe --bin vwt --bin jsonslug`, Windows GNU `jsonslug.exe` link + PE32+/import inspection, `specmap`, `vibe check`, `cargo check --workspace`, `check-codegen`, `fs-guard` exact `0 stale`, `conform` `0 new`, full test suites + live isolated CLI/daemon/jaq/FTS5/shadow smoke | `accepted` |
