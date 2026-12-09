# WTF-04 — Specs, `specmap.json`, Full Cross-OS Gates & Live E2E Closeout

Outcome: Candidate `vibe` and `vwt` binaries are built and verified live; `PROP-074` promotes `#WORKTREE-FAMILY-SPEC` to `impl/done`; `specmap.json` is regenerated; `vibe check`, `fs-guard`, `conform`, `vibe-wt` (default & `--no-default-features`), `vibe-cli` suites, Windows GNU cross-check, and live E2E (`vwt switch --child` dirty transfer + `vwt family | grep` + `vwt merge` into linked parent + `vibe agent agy +child +keep` with `/home/olegchir/.local/bin/agy` `1.5.27`) all pass; `VERIFICATION-REPORT.md` records exact digests and observations.
Write:   `vibevm/vibespecs/common/PROP-074-user-project.xml`, `specmap.json`, `campaigns/worktree-family-2026-12/VERIFICATION-REPORT.md`
Check:   `cargo build --bin vibe --bin vwt && target/debug/vibe check && cargo test -p vibe-wt && cargo test -p vibe-wt --no-default-features && cargo test -p vibe-cli --bin vibe mcp_inventory && cargo test -p vibe-cli --test cli_wt_family --test cli_wt_agent_lifecycle --test cli_wt_agent --test cli_wt_parity && cargo check --target x86_64-pc-windows-gnu -p vibe-wt -p vibe-cli && cargo xtask fs-guard check && cargo xtask conform check && cargo xtask specmap`
State:   accepted, packets 1/6, failed checks 0/2
Note:    Depends on: WTF-03. Coordinator-owned final closeout + live E2E.
