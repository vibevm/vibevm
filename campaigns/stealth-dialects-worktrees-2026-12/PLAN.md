# Mode 2 Execution Plan — `stealth-dialects-worktrees-2026-12`

**VibeSDD Change:** `chg-27ca394277bdda80496f9fd46b9d0fe2`
**Spec Anchor:** `spec://org.vibevm.core/vibevm/common/PROP-074#STEALTH-DIALECTS-AND-WORKTREES`

## Wave Structure (Strict Disjoint Write Sets)

| Wave | Entry | Branch | Crates / Areas | Depends On |
|---|---|---|---|---|
| **Wave 1** | `SDW-01` | `sdw/SDW-01` | `vibe-core`, `vibe-facts`, `vibe-workspace` | Baseline + spec anchor commit |
| **Wave 2** | `SDW-02` | `sdw/SDW-02` | `vibe-requirements`, `vibe-check` | `SDW-01` merged on `main` |
| **Wave 3** *(parallel)* | `SDW-03` | `sdw/SDW-03` | `vibe-cli` (`cli/{init,change,inspect,spec}`, `commands/init/**`, `commands/stealth_select.rs`, `commands/{check,dialect,where_cmd,coverage,facts}`, `commands/change/**`, `commands/install/{mod,direct}`, `commands/spec/target`) | `SDW-02` merged on `main` |
| **Wave 3** *(parallel)* | `SDW-04` | `sdw/SDW-04` | `vibe-cli` (`commands/wt/{mod,hydrate,agent}`, `commands/agent/launch.rs`, `commands/agent/launch/{stealth_boot,preview,worktree_exit}`, `commands/workspace_tui/dir_prober/{phase_a,mod}`) | `SDW-02` merged on `main` |
| **Wave 4** *(coordinator)* | Integration + Live Subagent Matrix | `main` | Cross-wave integration tests, S1–S6 live cold-subagent verification, `VERIFICATION-REPORT.md`, `PROP-074` promotion to `impl/done`, `vibe change close` | `SDW-03` & `SDW-04` merged on `main` |

## Cross-Wave Integration Checkpoints
- After `SDW-01`: `cargo check --locked --workspace --all-targets`, `vibe-core`, `vibe-facts`, `vibe-workspace` unit tests.
- After `SDW-02`: `cargo check --locked --workspace --all-targets`, `vibe-requirements`, `vibe-check` unit tests.
- After `SDW-03` & `SDW-04`: full `vibe-cli` integration suites (`cli_stealth_override`, `cli_dialect_mirror`, `cli_change_dialect`, `cli_change_pin_openspec`, `cli_change_apply_openspec`, `cli_change_close_openspec`, `cli_wt_agent`, `cli_wt_family`, `cli_personal_boot`, `cli_init`, `foundation_init`), Windows GNU cross-check, `specmap`, `vibe check`, `fs-guard`, `conform`.
- Wave 4: execute all 6 live cold-subagent behavioral scenarios (S1–S6) in an isolated temp lab against the built candidate `target/debug/vibe`, then close `chg-27ca394277bdda80496f9fd46b9d0fe2`.
