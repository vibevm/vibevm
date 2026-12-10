# Mode 2 Execution Plan — `unified-specdoc-dialects-2026-12`

**VibeSDD Change:** `chg-13ad0ce0c218103374dd575fdb939a00`
**Worker Pool:** Orca `vibevm-builder-6..10` (`--agent claude --model "claude-fable-5-2[1m]"`)

## Wave DAG (Strict Disjoint Write Sets)

| Wave | Entry | Builder Worktree | Branch | Owned Area | Depends On |
|---|---|---|---|---|---|
| **Wave 1** | `USD-01` | `vibevm-builder-6` | `usd/USD-01` | `vibe-specdoc` (`dialect_fragment.rs`) + `vibe-dialect` shared foundation (`blocks.rs`, `vibe_ledger.rs`, `recipe.rs`, `lib.rs` + 7 1-line `fact_origins: Vec::new()` literals) | Spec anchor commit on `main` |
| **Wave 2a** *(parallel)* | `USD-02` | `vibevm-builder-6` | `usd/USD-02` | `crates/vibe-dialect/src/openspec/**` + `crates/vibe-dialect/tests/openspec_*` | `USD-01` merged on `main` |
| **Wave 2b** *(parallel)* | `USD-03` | `vibevm-builder-7` | `usd/USD-03` | `crates/vibe-dialect/src/speckit/**` + `crates/vibe-dialect/tests/speckit_*` | `USD-01` merged on `main` |
| **Wave 2c** *(parallel)* | `USD-04` | `vibevm-builder-8` | `usd/USD-04` | `vibe-facts`, `vibe-check`, `vibe-workspace/src/where_ctx/**`, `vibe-requirements/src/sources.rs`, `vibe-trace`, `vibe-cli` (`commands/{facts,coverage,where_cmd}` + integration tests) | `USD-01` merged on `main` |
| **Wave 3** *(coordinator)* | Full Integration + Live Antigravity Subagents + Closeout | `main` | `main` | Cross-wave E2E (`USD-02` + `USD-03` + `USD-04` together), blind cold Antigravity subagents (`invoke_subagent`) authoring/reading Vibe facts in OpenSpec & SpecKit (Normal + Isolated/Overlay Stealth + Worktrees), Windows GNU, `specmap`, `fs-guard`, `conform`, `vibe check`, `PROP-081/082/083` → `impl/done`, `VERIFICATION-REPORT.md`, `vibe change close` | `USD-02`, `USD-03`, `USD-04` merged on `main` |
