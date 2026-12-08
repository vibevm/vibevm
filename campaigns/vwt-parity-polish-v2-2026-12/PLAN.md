# Mode 2 Execution Plan — `vwt-parity-polish-v2-2026-12` (Gate F Amended)

**Contract:** [CONTRACT.md](CONTRACT.md)  
**Workers:** ONLY Orca `vibevm-builder[-N]` slots (`--agent claude --model "claude-fable-5-2[1m]" --keep-open`). Zero native subagents.  
**Execution Model:** 5 strictly disjoint coding sub-waves (`W1`, `W2`, `W3`, `W4a`, `W4b` — 11 entries, ZERO manifest/file overlap within any wave!) + `W5` Lead cross-OS live verification (`Linux` + Windows `base` + macOS Intel `flash` + macOS ARM64 `wmac`, including cold-build & stripped binary-size comparison for full vs `--no-default-features`), VibeSDD fold/close, parity report update, and Quickplan closure.

---

## Wave DAG & Strictly Disjoint Write Matrix

| Wave | Entry | Scope (Items) | Owned Write Surface (100% Disjoint Within Wave) | Depends On |
|---|---|---|---|---|
| **W1** | `VWT2-02` | A6 (all 5 VibeSDD UX fixes) | `crates/vibe-workflow/**`, `crates/vibe-requirements/**`, `xtask/src/{specmap.rs,main.rs}`, `crates/vibe-cli/src/{cli.rs,cli/workflow.rs,cli/change/**,cli/mcp_inventory_tests.rs,commands/workflow/**,commands/units.rs,commands/change/**,commands/process*}`, related VibeSDD tests | — |
| **W1** | `VWT2-03` | Manifests (`minijinja` + reflink/wt target deps) + `Cargo.lock`, A4 (`--help` fix), B2 (`display/` + `--plain`/`--simple`), `env.rs`, `vibe-wt` CLI split + stubs + `Option<String>` compat hunk | `Cargo.toml`, `Cargo.lock`, `crates/vibe-reflink/Cargo.toml`, `crates/vibe-wt/{Cargo.toml,src/lib.rs,src/error.rs,src/env.rs,src/cli.rs,src/cli/**,src/display/**,src/ops_switch.rs}` (compat hunk only), `crates/vibe-cli/src/commands/wt.rs` (compat hunk only) + empty W2/W3 module stubs | — |
| **W2** | `VWT2-01` | A2 (APFS dir `clonefile`), A5 (`is_symlink_or_junction`), B6 (parallel `COPY_POOL` + bg I/O + `ProgressSink`) | `crates/vibe-reflink/src/**`, `crates/vibe-reflink/tests/**` (manifest already pre-wired by `VWT2-03`!) | W1 (`VWT2-03`) |
| **W2** | `VWT2-05` | B4 (`minijinja` + `eval`), B5 (detached `run-pipeline` + `hooks`) | `crates/vibe-wt/src/template/**`, `crates/vibe-wt/src/hooks.rs`, `crates/vibe-wt/src/hooks/**`, `crates/vibe-wt/src/config/approvals.rs`, `crates/vibe-wt/tests/template_and_hooks.rs` | W1 (`VWT2-03`) |
| **W2** | `VWT2-06` | B8 (5 forges incl. GitVerse), B9 (bounded caches + statusline table, progressive `list`, CI, `statusline`) | `crates/vibe-wt/src/cache/**`, `crates/vibe-wt/src/forge/**`, `crates/vibe-wt/src/list/**`, `crates/vibe-wt/tests/cache_list_forge.rs` | W1 (`VWT2-03`) |
| **W2** | `VWT2-07` | B3 (RC installer + completions), B11 (`recover`), B12 (`step diff/rebase/squash/push/publish`) | `crates/vibe-wt/src/shell.rs`, `crates/vibe-wt/src/shell/**`, `crates/vibe-wt/src/recover.rs`, `crates/vibe-wt/src/step/**`, `crates/vibe-wt/tests/shell_recover_step.rs` | W1 (`VWT2-03`) |
| **W3** | `VWT2-04` | A1 (per-disk CAS + `--link-mode` in `vibe install`/`reinstall`), A5 (workspace + non-wt CLI symlink migration) | `crates/vibe-workspace/**`, `crates/vibe-orchestrator/src/install/**`, `crates/vibe-cli/src/cli/pkg.rs`, `crates/vibe-cli/src/commands/{install,reinstall,clean,cache,uninstall,app,vvm,workspace_tui,refactor,mcp}` (dirs & `.rs`), related tests | W2 (`VWT2-01`) |
| **W3** | `VWT2-08` | B13 (`lock_guard`, `promote`, same+cross-dev verified `relocate`, `--reap`, opt-in `--kill-holders`, `trash`) + A5 (`ops_trash`) | `crates/vibe-wt/src/lock_guard/**`, `crates/vibe-wt/src/ops_promote{,.rs,/**}`, `crates/vibe-wt/src/ops_relocate{,.rs,/**}`, `crates/vibe-wt/src/ops_remove{,.rs,/**}`, `crates/vibe-wt/src/ops_trash{,.rs,/**}`, `crates/vibe-wt/tests/promote_relocate_reap.rs` | W2 (`VWT2-01`, `07`) |
| **W3** | `VWT2-09` | B7 (cross-OS `ratatui` fuzzy-picker with injected `LocksPreviewSummary` callback), wire B6 into `hydrate.rs` & B8 into `ops_switch.rs` | `crates/vibe-wt/src/picker/**`, `crates/vibe-wt/src/ops_switch{,.rs,/**}`, `crates/vibe-wt/src/hydrate.rs`, `crates/vibe-wt/src/ops_inspect.rs`, `crates/vibe-wt/tests/picker_and_switch.rs` | W2 (`VWT2-01`, `06`, `07`) |
| **W4a** | `VWT2-10` | Final `vwt` dispatch wiring (`statusline` pre-Git fast path, `lock_guard`→`picker` adapter, `hooks`→`list` badges, public `HostHooks`/`run_from_args_with_host`) + full/lean/single-feature E2E matrix | `crates/vibe-wt/src/cli/dispatch{,.rs,/**}`, `crates/vibe-wt/src/main.rs`, `crates/vibe-wt/tests/**` | W2, W3 (`VWT2-05..09`) |
| **W4b** | `VWT2-11` | A3 (partial-lock hydration), A5 (`commands/wt`), `vibe wt` host adapter (`vibe-net`, `--plain`, pre-canon `recover`, picker `Ctrl-E` `exec`) + `mcp_inventory_tests.rs` | `crates/vibe-cli/src/cli/wt.rs`, `crates/vibe-cli/src/commands/wt{,.rs,/**}`, pre-canon startup hook in `crates/vibe-cli/src/main.rs` (only if needed), `crates/vibe-cli/src/cli/mcp_inventory_tests.rs`, `crates/vibe-cli/tests/cli_wt*.rs` | W3 (`VWT2-04`), W4a (`VWT2-10`) |
| **W5** | Lead | Cross-OS live verification (`Linux`, `base` Windows, `flash` macOS Intel, `wmac` macOS ARM64) + cold-build/binary-size delta (default vs `--no-default-features`), VibeSDD fold/close, strict `specmap --check`, HTML parity report update, `VIBESDD.md`, Quickplan closure | Main integration + verification artifacts | W4b |

---

## Coordinator Integration Gates (After Every Wave)

1. Verify worker commit on its branch has zero out-of-scope edits, zero `Co-authored-by`, every touched `src/**/*.rs` ≤ 600 LOC, zero `.unwrap()`/`.expect()` in non-test `src/`.
2. Fast-forward / cherry-pick onto local `main` (unpushed).
3. Run Lead gates on `/data/git/vibevm`:
   - `rustfmt --edition 2024 --check <touched files>`
   - `cargo test` on touched crates (and for `vibe-wt`: default, `--no-default-features`, `--no-default-features --features tui`, `--no-default-features --features jinja`, `--no-default-features --features forge-http`!)
   - `cargo test -p vibe-cli --lib mcp_inventory` (nonzero executed cases!)
   - `cargo xtask fs-guard`
   - `cargo xtask conform` (zero NEW findings vs baseline set — not just count ≤ 151!)
   - `cargo xtask specmap --check --with-change chg-6fb61dbacd4f94095e4fed7632432296` (starting after W1 `VWT2-02` lands!)
4. Run `cargo fetch --locked` once after `VWT2-03` updates `Cargo.lock` so all builder worktrees have `minijinja 3.1.0` warm offline!
5. Re-sync next-wave `vibevm-builder-*` slots to updated `main` before launching the next wave.
