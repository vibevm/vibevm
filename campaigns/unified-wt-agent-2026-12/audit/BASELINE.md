# Mode 1 Baseline — `unified-wt-agent-2026-12`

- **Revision:** `23e1176df003f5ab66e1ed2837c8894677b892d4` (`main`, pushed to `origin/main` and synced with `~/git/system-vibevm`)
- **Date:** 2026-12-09
- **Host:** Linux (`x86_64`), `/data/git/vibevm`

## Observed Gates at Baseline

| Gate / Surface | Observed State at `23e1176df` | Tag |
|---|---|---|
| `vibe agent` (`commands/agent/launch.rs`) | 593 lines; full `PROP-076` + `agents.toml` launchers + `use_prefix` + `agy` dual carriers + Pi/Hermes native + Claude `vibe-worker`; no `--worktree`, no stealth override, no external `vibedeps` store `--add-dir`, no `--dry-run`; uses Unix `CommandExt::exec()` | `observed` |
| `vibe wt exec` (`commands/wt_exec.rs`) | 428 lines; 7 `HarnessKind`s (no `agents.toml` launchers), simplified per-harness delivery, supports `--worktree`, stealth override, external `vibedeps` store `--add-dir` + `--no-store-access`, `--dry-run`/`--json`, `use_prefix`, `agy` dual carriers | `observed` |
| Standalone `vwt` (`crates/vibe-wt/src/cli/mod.rs`) | Has no `exec` or `agent` subcommand (`Exec` exists only in `crates/vibe-cli/src/cli/wt.rs:26`) | `observed` |
| `vibe check` (`target/debug/vibe`) | Exit 0 (`0 errors · 27 warnings · 17 info`) | `observed` |
| `cargo xtask fs-guard check` & `conform check` | Exit 0 (0 stale/violations; 0 new conform findings) | `observed` |
| `vibe-cli` tests (`cli_agent_launch`, `cli_wt_exec`, `mcp_inventory`) | Exit 0 (`cli_wt_exec` + `cli_agent_launch` + `mcp_inventory` all green at `23e1176df`) | `observed` |
