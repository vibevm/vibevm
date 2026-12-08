##subagent-quiet-clause

# Mode 2 Mandatory Gate F — Fresh Cold Entry Review (`vwt-parity-polish-v2-2026-12`)

**Role:** Fresh Cold Entry Reviewer (STRICTLY READ-ONLY — DO NOT edit any tracked source file; DO NOT commit).  
**Output file:** Write your complete Gate F review verdict (`PASS` or `FAIL` with exact blockers) to `/data/git/vibevm/campaigns/vwt-parity-polish-v2-2026-12/audit/raw/gate-f-review.md`, then finish via `orca orchestration worker-done` with your verdict and concise findings.

## Context & Files to Read
Read ONLY these files (skip the full 145k boot lane):
1. `/data/git/vibevm/campaigns/vwt-parity-polish-v2-2026-12/audit/DECISION-SHEET.md` (FROZEN owner selections!)
2. `/data/git/vibevm/campaigns/vwt-parity-polish-v2-2026-12/CONTRACT.md`
3. `/data/git/vibevm/campaigns/vwt-parity-polish-v2-2026-12/PLAN.md`
4. ALL 11 entries under `/data/git/vibevm/campaigns/vwt-parity-polish-v2-2026-12/entries/VWT2-*.md`

## Exact Gate F Checks to Audit
1. **Owner Freeze Fidelity:** Do `CONTRACT.md`, `PLAN.md`, and all 11 entries faithfully implement ALL 4 frozen owner decisions (1A workstation defaults + `--no-default-features` lean + `vibe-net` injection; 2A `--plain` + hidden `--simple`; 3A local FF `step push` + `--remote`/`step publish`; 4C cross-device copy+verify+quarantine `relocate` + explicit opt-in identity-verified `--kill-holders`) AND all 8 auto-locked Part 2 defaults?
2. **Disjoint Write-Surface Verification (ZERO Merge Conflicts Within Any Wave):**
   - Check Wave 1 (`VWT2-01`, `VWT2-02`, `VWT2-03`): are their owned write surfaces 100% disjoint?
   - Check Wave 2 (`VWT2-04`, `VWT2-05`, `VWT2-06`, `VWT2-07`): are their owned write surfaces 100% disjoint? Can `VWT2-05`, `06`, `07` compile and test cleanly against the empty module stubs created in `VWT2-03` without touching `lib.rs`, `Cargo.toml`, or `cli/dispatch.rs`?
   - Check Wave 3 (`VWT2-08`, `VWT2-09`): are their owned write surfaces 100% disjoint? Check if `picker` (`VWT2-09`, Preview Tab `[4] Locks`) needs any type from `lock_guard` (`VWT2-08`) — if so, flag the exact compile seam or dependency!
   - Check Wave 4 (`VWT2-10`, `VWT2-11`): check `VWT2-10` vs `VWT2-11` dependency on `run_from_args_with_host` / `HostHooks` and `mcp_inventory_tests.rs` overlap with `VWT2-02` (W1)!
3. **Compile-Break Traps Across Waves:**
   - Look closely at `VWT2-03` changing `SwitchArgs.target: String` → `Option<String>`: will `crates/vibe-cli/src/commands/wt.rs` or `crates/vibe-wt/src/ops_switch.rs` fail to compile during W1 if `VWT2-03` cannot touch `vibe-cli`? Flag exact fix!
   - Look closely at `VWT2-03` adding `minijinja = "=3.1.0"`: check whether `minijinja` 3.1.0 is fetchable or if offline/cargo lock needs attention, and whether `Cargo.toml` / `crates/vibe-wt/Cargo.toml` feature gates cleanly cover every optional crate.
   - Look closely at `conform.toml` 600-LOC cap, `env_roots` (`crates/vibe-wt/src/env.rs`), `gated_pub_doctest` (portable Windows+Unix doctests), `vibe-install` strict `fs-guard`, and `1.0.15` backwards compatibility (`storage.toml`, `workflow diagnose --json`, `vibe.lock`).
4. **Verdict:**
   - Emit `PASS` (zero blocking execution hazards) OR `PASS_WITH_FIXES` / `FAIL` listing ONLY concrete, surgical entry/plan adjustments needed before Wave 1 launches.
