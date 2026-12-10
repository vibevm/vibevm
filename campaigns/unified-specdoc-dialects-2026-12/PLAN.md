# Mode 2 Execution Plan (Post-Gate-F Rev 2) — `unified-specdoc-dialects-2026-12`

**VibeSDD Change:** `chg-13ad0ce0c218103374dd575fdb939a00`
**Worker Pool:** Orca `vibevm-builder-6..10` (`--agent claude --model "claude-fable-5-2[1m]"`)

## Wave DAG (Strict Disjoint Write Sets)

| Wave | Entry | Builder Worktree | Branch | Owned Area | Depends On |
|---|---|---|---|---|---|
| **Wave 1a** *(parallel)* | `USD-01` | `vibevm-builder-6` | `usd/USD-01` | `vibe-specdoc` (`dialect_fragment/**`) + `vibe-dialect` shared foundation (`blocks.rs`, `vibe_ledger.rs`, `recipe.rs`, `lib.rs` + 7 1-line `fact_origins: Vec::new()` literals) | Gate F Rev 2 commit on `main` |
| **Wave 1b** *(parallel)* | `USD-05` | `vibevm-builder-9` | `usd/USD-05` | `vibevm/vibepacks/org.vibevm.world/spec-annotate/v1.0.15/**` (`vibe-annotate-specs` skill + 4 reference guides) + `crates/vibe-cli/tests/cli_spec_annotate_skill.rs` | Gate F Rev 2 commit on `main` |
| **Wave 2a** *(parallel)* | `USD-02` | `vibevm-builder-6` | `usd/USD-02` | `crates/vibe-dialect/src/openspec/**` + `crates/vibe-dialect/tests/openspec_*` | `USD-01` merged on `main` |
| **Wave 2b** *(parallel)* | `USD-03` | `vibevm-builder-7` | `usd/USD-03` | `crates/vibe-dialect/src/speckit/**` + `crates/vibe-dialect/tests/speckit_*` | `USD-01` merged on `main` |
| **Wave 2c** *(parallel)* | `USD-04` | `vibevm-builder-8` | `usd/USD-04` | `vibe-facts`, `vibe-check`, `vibe-workspace/src/where_ctx/**`, `vibe-requirements/src/sources.rs`, `vibe-trace`, `vibe-cli` (`commands/{facts,coverage,where_cmd}` + Wave 2 consumer tests) | `USD-01` merged on `main` |
| **Wave 3** *(coordinator / `vibevm-builder-6`)* | Combined Cross-Edition CLI Witnesses + Live Antigravity Subagents + Closeout | `main` | `main` | Merge `USD-02` + `USD-03` + `USD-04`; run combined CLI E2E suite asserting exact physical authored fact lines on real OpenSpec & SpecKit files across linked worktrees (`cli_unified_specdoc_e2e.rs`); run blind cold Antigravity subagents (`invoke_subagent`); run Windows GNU, `specmap`, `fs-guard`, `conform`, `vibe check`; promote `PROP-081/082/083` → `impl/done`, write `VERIFICATION-REPORT.md`, close `chg-13ad0ce0c218103374dd575fdb939a00` | `USD-02`, `USD-03`, `USD-04` merged on `main` |
