# Mode 2 Plan (Post-Gate F Revised) — Cycle D2: `vibevm-jsonslug-integration-2026-12`

- **Campaign:** `vibevm-jsonslug-integration-2026-12`
- **VibeSDD Change:** `chg-e5638cf4da759ad2cecd087d9fa73c15`
- **Spec Anchor:** `PROP-074#JSONSLUG-INTEGRATION` / `#JSONSLUG-INTEGRATION-SPEC`
- **Frozen Contract:** [CONTRACT.md](CONTRACT.md)
- **Triage:** [audit/TRIAGE.md](audit/TRIAGE.md)
- **Gate F Review:** [audit/raw/gate-f-review.md](audit/raw/gate-f-review.md) (all 8 blockers resolved below)
- **Baseline Pin (`D2-00`):** `8bc85bde792b1e22c314c227f1d94edb3689ed7a` (`8bc85bde7`)

## Execution DAG (100% Green Locked Compilation per Wave, Strict `< 600`-Line Cap, Zero `vibe-*` Deps in `crates/jsonslug`)

```text
Wave 0 (Coordinator): D2-00 (PROP-074 #JSONSLUG-INTEGRATION anchor + VibeSDD change — accepted 8bc85bde7)
    │
    ▼
Wave 1: D2-01 (crates/jsonslug generic primitives: Durability::{Normal,Full} + synchronous_mode, genuinely non-creating Store::open_existing + Windows verbatim-disk normalization, Store::snapshot, Store::has_init_marker, Store::projection_revision, Store::initialize_once, Store::search, genuinely non-creating daemon::evict_if_running — ZERO vibe-* deps!)
    │
    ▼
Wave 2: D2-02 (vibe-wt FamilyStore on jsonslug + Cargo.lock vibe-wt->jsonslug + host cli_wt_family.rs & wtf_dirty_transfer.rs alignment + ops_remove/branch_delete.rs & git/integration.rs source-OID CAS hardening)
    │
    ├──────────────────────────────────────────┐
    ▼                                          ▼
Wave 3a: D2-03 (vibe-wt first-command init,   Wave 3b: D2-04 (vibe-cli Cargo.toml + Cargo.lock
  read-only overlay vs full reconcile in        vibe-cli->jsonslug, DirMetaCache on
  reconcile/prune/family, targeted post-add     workspace-db/workspace.db + shadow
  on ordinary switch -c, vwt syncdb --json      dir_meta_cache.json, 10k/32MiB cap, atomic
  with truthful projection_revision, WtEnv)     legacy array->map migration, non-blocking
    │                                           workspace_worker.rs, zero UI blocking)
    └────────────────────┬─────────────────────┘
                         ▼
Wave 4: D2-05 (vibe-cli separate latest-only F1 FTS5 search_fts.rs over workspace.db + existing-only family.db with live ProbeOwner precedence & fuzzy reranking, WT family_id aliases, host vibe wt/worktree syncdb parity tests in cli_wt_syncdb.rs)
    │
    ▼
Wave 5 (Coordinator): D2-06 (Native + real Windows GNU builds vibe/vwt/jsonslug, workspace/crate test suites, PROP-074 #JSONSLUG-INTEGRATION impl/done, specmap, vibe check, fs-guard 0 stale, conform 0 new, <600 union line audit, frozen files diff, live isolated end-to-end smoke, VERIFICATION-REPORT.md, VibeSDD change close)
```

> **Wave 3 Parallelism Proof:** `D2-03` writes ONLY under `crates/vibe-wt/**`; `D2-04` writes ONLY `Cargo.lock` (its own `vibe-cli -> jsonslug` edge), `crates/vibe-cli/Cargo.toml`, and `crates/vibe-cli/src/commands/workspace_tui/**`. Zero file overlap!

## Entry Registry

| Entry | Wave | Depends On | Write Area | Bounded Witnesses & Structural Gates | State |
|---|---|---|---|---|---|
| `D2-00` | 0 | — | `vibevm/vibespecs/common/PROP-074-user-project.xml`, `vibevm/vibespecs/changes/chg-e5638cf4da759ad2cecd087d9fa73c15/**` | `target/debug/vibe check` | `accepted 8bc85bde7` |
| [D2-01](entries/D2-01.md) | 1 | `D2-00` | `crates/jsonslug/src/{lib.rs,platform/mod.rs,store/{mod.rs,open.rs,transaction.rs,import.rs},query/mod.rs,daemon/{mod.rs,client.rs,state.rs}}`, `crates/jsonslug/tests/d2_primitives.rs` | `d2_prim_` + `cargo test --locked -p jsonslug` + `cargo tree` zero `vibe-*` + Windows GNU `--bin jsonslug` + `<600` + `fs-guard` `0 stale` + `conform` `0 new` | `accepted 4fc4ce87c` |
| [D2-02](entries/D2-02.md) | 2 | `D2-01` | `Cargo.lock`, `crates/vibe-wt/Cargo.toml`, `crates/vibe-wt/src/git/integration.rs`, `crates/vibe-wt/src/family/{mod.rs,store.rs,backend.rs,migration.rs,shadow.rs,tests.rs}`, `crates/vibe-wt/src/ops_remove.rs`, `crates/vibe-wt/src/ops_remove/branch_delete.rs`, `crates/vibe-wt/tests/{wtf_family_store.rs,wtf_dirty_transfer.rs,d2_family_jsonslug.rs}`, `crates/vibe-cli/tests/cli_wt_family.rs` | `d2_fam_` + `wtf_family_store` + `wtf_dirty_transfer` + `vibe-wt` default & `--no-default-features` + `vibe-cli` `--all-targets` + `cli_wt_family` + `dir_prober` + Windows GNU + `<600` + `fs-guard` `0 stale` + `conform` `0 new` | `accepted f40d971c8` |
| [D2-03](entries/D2-03.md) | 3a | `D2-02` | `crates/vibe-wt/src/{env.rs,git/audit.rs,family/{mod.rs,init.rs,reconcile.rs},cli/{mod.rs,dispatch.rs,dispatch/commands.rs,family.rs,syncdb.rs},ops_switch.rs,ops_remove/prune.rs,recover/mod.rs}`, `crates/vibe-wt/tests/{wtf_family_cli.rs,d2_syncdb_and_init.rs}` | `d2_sync_` + `wtf_family_cli` + `vibe-wt` default & `--no-default-features` + `vibe-cli --all-targets` + `cli_wt_family` + Windows GNU + `<600` + `fs-guard` `0 stale` + `conform` `0 new` | `accepted 5867e5fc4` |
| [D2-04](entries/D2-04.md) | 3b | `D2-02` | `Cargo.lock`, `crates/vibe-cli/Cargo.toml`, `crates/vibe-cli/src/commands/workspace_tui/{mod.rs,shell.rs,dir_prober/mod.rs,tui_store.rs,tui_store/{dir_meta_cache.rs,workspace_db.rs,workspace_worker.rs,workspace_db_tests.rs}}` | `d2_wsdb_` + `vfs3_` + `workspace_tui` (`TMPDIR=/tmp`) + `vibe-cli --all-targets` + Windows GNU bin check + frozen `main.rs`/`bundle.rs` + `<600` + `fs-guard` `0 stale` + `conform` `0 new` | `accepted ae0a7ff50` |
| [D2-05](entries/D2-05.md) | 4 | `D2-03`, `D2-04` | `crates/vibe-cli/src/commands/workspace_tui/{mod.rs,shell.rs,omni.rs,search_everywhere.rs,search_worktrees.rs,search_fts.rs,search_fts_tests.rs,worktrees/mod.rs}`, `crates/vibe-cli/tests/cli_wt_syncdb.rs` | `d2_fts_` + `search_everywhere` + `tests_cross_nav` + `cli_wt_syncdb` + `cli_wt_family` + `mcp_inventory` + `workspace_tui` + Windows GNU + frozen `main.rs`/`bundle.rs` + `<600` + `fs-guard` `0 stale` + `conform` `0 new` | `accepted b6cd97fab` |
| [D2-06](entries/D2-06.md) | 5 | `D2-05` | `vibevm/vibespecs/common/PROP-074-user-project.xml`, `vibevm/vibespecs/changes/chg-e5638cf4da759ad2cecd087d9fa73c15/closure.toml`, `specmap.json`, `campaigns/vibevm-jsonslug-integration-2026-12/VERIFICATION-REPORT.md` | Native + Windows GNU binary builds (`jsonslug`, `vwt`, `vibe`), `jsonslug` + `vibe-wt` (default + no-default) + `vibe-cli` (`workspace_tui`, `cli_wt_*`, `vvm`) suites, `specmap`, `vibe check`, `fs-guard`, `conform`, union `<600` audit, frozen files diff, executable isolated live smoke | `accepted` |
