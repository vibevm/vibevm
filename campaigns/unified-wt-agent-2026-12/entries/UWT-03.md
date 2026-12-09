# UWT-03 — Specs, Docs, `specmap.json`, Full Cross-OS Gates & Live E2E Verification

Outcome: Candidate `vibe` and `vwt` binaries are built and live-verified; `PROP-074` promotes `#WORKTREE-UNIFIED-AGENT-SPEC` to `impl/done`, `PROP-076` and `docs/system-prompt/README.md` document `vibe wt agent` / `vwt agent` / `+wt` modifiers and remove live `wt exec` mentions, `specmap.json` is regenerated on `main`, Windows cross-check and structural gates pass, and `VERIFICATION-REPORT.md` records every command, binary digest, and live observation.
Write:   `vibevm/vibespecs/common/PROP-074-user-project.xml`, `vibevm/vibespecs/common/PROP-076-system-prompt-prefix.xml`, `docs/system-prompt/README.md`, `specmap.json`, `campaigns/unified-wt-agent-2026-12/VERIFICATION-REPORT.md`
Check:   `cargo build --bin vibe --bin vwt && target/debug/vibe check && cargo test -p vibe-wt && cargo test -p vibe-wt --no-default-features && cargo test -p vibe-cli --bin vibe mcp_inventory && cargo test -p vibe-cli --test cli_wt_agent --test cli_wt_agent_lifecycle --test cli_wt_parity --test cli_agent_launch && cargo check --target x86_64-pc-windows-gnu -p vibe-wt -p vibe-cli && cargo xtask fs-guard check && cargo xtask conform check && cargo xtask specmap`
State:   accepted, packets 1/6, failed checks 0/2
Note:    Depends on: UWT-02b. Coordinator-owned final closeout + live E2E against newly compiled `target/debug/vibe`, `target/debug/vwt`, and `/home/olegchir/.local/bin/agy` (`1.5.27`).

## Live E2E Verification Checklist (Executed on Candidate Binaries)
1. `target/debug/vibe wt exec --dry-run agy` and `target/debug/vibe worktree exec --dry-run agy` → both rejected cleanly!
2. `target/debug/vwt agent agy --dry-run --json` (sibling `vibe` beside `vwt` in `target/debug/`) → emits deterministic JSON plan matching `target/debug/vibe wt agent agy --dry-run --json`!
3. `target/debug/vibe agent agy +wt +keep -- --print-timeout 45s -p='...'` in disposable Git repo → creates petname worktree, hydrates, delivers 350 KB `AGENT-LANE.md` intact to live `/home/olegchir/.local/bin/agy` (`1.5.27`), exits 0, keeps worktree cleanly!
4. Source grep confirming zero live `wt exec` / `WtCommand::Exec` / `wt_exec` references outside historical campaign/change receipts and negative tests.
