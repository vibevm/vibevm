# AGY-05 — `PROP-076` Promotion, Docs, `specmap.json`, Full Workspace Gates & Live `agy 1.5.27` E2E Verification

Outcome: `PROP-076-system-prompt-prefix.xml` promotes `#SYS-AGY` and `#SYS-USER-USE-PREFIX` to `impl/done` with observed evidence, `docs/system-prompt/README.md` documents `agy` dual carriers and universal `use_prefix`, `specmap.json` is regenerated on `main`, all workspace/cross-OS/structural gates pass using the newly compiled binary, live end-to-end tests against `/home/olegchir/.local/bin/agy` (`1.5.27`) pass for `hook`, `agent`, and `--no-prefix`, and `VERIFICATION-REPORT.md` records every command and result.
Write:   `vibevm/vibespecs/common/PROP-076-system-prompt-prefix.xml`, `docs/system-prompt/README.md`, `specmap.json`, `campaigns/agy-prefix-2026-12/VERIFICATION-REPORT.md`
Check:   `/data/git/vibevm/target/debug/vibe check && cargo fmt --all -- --check (touched packages) && cargo clippy -p vibe-core -p vibe-secrets -p vibe-specdoc -p vibe-app -p vibe-agent-projection -p vibe-mcp -p vibe-lifecycle -p vibe-workspace -p vibe-cli --tests -- -D warnings && cargo check --target x86_64-pc-windows-gnu -p vibe-core -p vibe-app -p vibe-agent-projection -p vibe-workspace -p vibe-cli && cargo xtask fs-guard check && cargo xtask conform check && cargo xtask specmap && /data/git/vibevm/target/debug/vibe change review chg-8d40db27b527ece0cab5bc9735265092 --against HEAD`
State:   accepted (final closeout)
Note:    Depends on: AGY-04. Coordinator-owned final closeout + live E2E against `/home/olegchir/.local/bin/agy` (`1.5.27`).

## Required Verification & Closeout Steps

1. Update `vibevm/vibespecs/common/PROP-076-system-prompt-prefix.xml` (`#SYS-AGY` and `#SYS-USER-USE-PREFIX` promoted from `spec/plan` → `impl/done` with observed evidence).
2. Update `docs/system-prompt/README.md`: add `agy` (`hook` default / `agent` alternate, `--agy-carrier`), document `~/.vibe/config.toml` `[system_prompt]` / `[system_prompt.harness.<kind>] use_prefix` and `--use-prefix` / `--no-prefix`, retire stale `gemini` references while keeping `GEMINI.md` documented.
3. Regenerate `specmap.json` via `cargo xtask specmap` on `main`.
4. Run all structural, test, format, clippy, Windows cross-check, and VibeSDD gates using the newly built `/data/git/vibevm/target/debug/vibe`:
   - `cargo test` across all 9 affected crates (`vibe-core`, `vibe-secrets`, `vibe-specdoc`, `vibe-app`, `vibe-agent-projection`, `vibe-mcp`, `vibe-lifecycle`, `vibe-workspace`, `vibe-cli` integration + `--bin vibe` unit tests including `mcp_inventory`)
   - `cargo clippy` (`-D warnings`) across all touched crates (respecting any pre-existing unrelated crate warnings outside touched crates)
   - `cargo check --target x86_64-pc-windows-gnu` across touched crates
   - `cargo xtask fs-guard check` (0 stale, 0 violations) & `cargo xtask conform check` (0 new findings)
   - `/data/git/vibevm/target/debug/vibe check` (0 errors) & `vibe change review chg-8d40db27b527ece0cab5bc9735265092 --against HEAD`
5. Run **live end-to-end qualification** using the newly compiled `/data/git/vibevm/target/debug/vibe` launching `/home/olegchir/.local/bin/agy` (`1.5.27`) in a disposable `/tmp` opted-in synthetic project with a >310 KB `AGENT-LANE.md`:
   - `vibe agent agy -- -p='...'` (`hook` default): begin/mid/end markers arrive intact, child/missing-ID hook call returns `{}`, `--conversation` resume fires hook once.
   - `vibe agent agy --agy-carrier agent -- -p='...'` (`agent` mode): begin/mid/end markers + verified 14 tools arrive intact.
   - `vibe agent agy --no-prefix -- -p='...'`: zero carrier created, clean `read` fallback.
   - `vibe wt exec --dry-run --json agy`, `--agy-carrier agent`, `--no-prefix`, and `vibe wt exec gemini` (rejected!).
   - `vibe mcp install --agent agy --scope user` (with isolated temp `HOME`) → writes `~/.gemini/config/mcp_config.json` (`mcpServers`) + `~/.gemini/config/skills/vibevm/SKILL.md`.
6. Record every command, exit status, binary digest, and live output in `campaigns/agy-prefix-2026-12/VERIFICATION-REPORT.md`.
