# Mode 2 Plan (Revised Post-Gate F) — `unified-wt-agent-2026-12`

Campaign: `unified-wt-agent-2026-12`
VibeSDD Change: `chg-a691bdac045ce075c07c83b68ad0de9f` (document-only intent/acceptance; `PROP-074` anchor `#WORKTREE-UNIFIED-AGENT` landed in Wave 0 `07beca9a1`)
Contract: [CONTRACT.md](CONTRACT.md)
Gate F Review: [audit/raw/gate-f-review.md](audit/raw/gate-f-review.md) (all 10 blockers resolved below)

## Execution DAG (100% Green Workspace Compilation at Every Commit, Strict < 600-Line Budget)

```text
Wave 0 (Coordinator): UWT-00 (PROP-074 #WORKTREE-UNIFIED-AGENT spec/plan anchor — accepted 07beca9a1)
    │
    ▼
Wave 1:  UWT-01 (crates/vibe-wt: non-Jinja petname, branch_created + require_new_branch, pinned-OID integration, single shared WtCommand::Agent, vwt agent & Ctrl-E sibling delegation; verified with cargo check -p vibe-cli --bin vibe!)
    │
    ▼
Wave 2:  UWT-02a (crates/vibe-cli: unified launch engine, paths/store_access/process extraction, Result<i32> exit plumbing through main.rs, delete wt_exec.rs & WtCommand::Exec, intercept shared WtCommand::Agent, Ctrl-E picker, mcp_inventory, cli_wt_parity, cli_wt_agent)
    │
    ▼
Wave 3:  UWT-02b (crates/vibe-cli: +wt/+wt <name>/+wt=<name>/+wtui/+ask/+keep/+merge[/force]/+remove[/force] grammar & symmetric long flags, WorktreeLease + pinned base OID, pre-launch & lock-before-merge safety, guarded post-exit finalizer, cli_wt_agent_lifecycle tests)
    │
    ▼
Wave 4 (Coordinator): UWT-03 (cargo build --bin vibe --bin vwt, promote PROP-074 & update PROP-076/README, specmap.json, Windows cross-check, full gates, live E2E vibe + vwt + agy 1.5.27, VERIFICATION-REPORT.md)
```

## Entry Registry (Authoritative Write Areas Match Each Entry Verbatim)

| Entry | Wave | Depends On | Write Area | Bounded Witness + Regression Check | State |
|---|---|---|---|---|---|
| `UWT-00` | 0 | — | `vibevm/vibespecs/common/PROP-074-user-project.xml` | `vibe check` | `accepted 07beca9a1` |
| [UWT-01](entries/UWT-01.md) | 1 | `UWT-00` | `crates/vibe-wt/src/**`, `crates/vibe-wt/tests/**` | `bash tools/cargo-test-ran.sh -p vibe-wt --lib uwt_ && bash tools/cargo-test-ran.sh -p vibe-wt --no-default-features --lib uwt_ && bash tools/cargo-test-ran.sh -p vibe-wt --test uwt_agent_forward uwt_ && cargo test -p vibe-wt && cargo test -p vibe-wt --no-default-features && cargo check -p vibe-cli --bin vibe` | `accepted 8654c0bef` |
| [UWT-02a](entries/UWT-02a.md) | 2 | `UWT-01` | `crates/vibe-cli/src/main.rs`, `crates/vibe-cli/src/cli/{agent.rs,wt.rs,mcp_inventory_tests.rs}`, `crates/vibe-cli/src/commands/{mod.rs,agent.rs,wt_exec.rs}`, `crates/vibe-cli/src/commands/agent/**`, `crates/vibe-cli/src/commands/prompt/flags.rs`, `crates/vibe-cli/src/commands/wt/**`, `crates/vibe-cli/tests/{cli_wt_exec.rs,cli_wt_agent.rs,cli_wt_parity.rs,cli_agent_launch.rs}` | `bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe mcp_inventory && bash tools/cargo-test-ran.sh -p vibe-cli --test cli_wt_agent uwt_ && bash tools/cargo-test-ran.sh -p vibe-cli --test cli_agent_launch uwt_ && cargo test -p vibe-cli --test cli_wt_agent --test cli_wt_parity --test cli_agent_launch` | `accepted 85dd4d8ac` |
| [UWT-02b](entries/UWT-02b.md) | 3 | `UWT-02a` | `crates/vibe-cli/src/commands/agent/**`, `crates/vibe-cli/src/commands/wt/**`, `crates/vibe-cli/tests/{cli_wt_agent_lifecycle.rs,cli_agent_launch.rs}` | `bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe uwt_ && bash tools/cargo-test-ran.sh -p vibe-cli --test cli_wt_agent_lifecycle uwt_ && cargo test -p vibe-cli --test cli_wt_agent_lifecycle --test cli_wt_agent --test cli_agent_launch` | `accepted 57bce89bd` |
| [UWT-03](entries/UWT-03.md) | 4 | `UWT-02b` | `vibevm/vibespecs/common/PROP-074-user-project.xml`, `vibevm/vibespecs/common/PROP-076-system-prompt-prefix.xml`, `docs/system-prompt/README.md`, `specmap.json`, `campaigns/unified-wt-agent-2026-12/VERIFICATION-REPORT.md` | `cargo build --bin vibe --bin vwt`, candidate `target/debug/vibe check`, `cargo fmt --check`, `cargo clippy`, Windows cross-check, `fs-guard`, `conform`, `specmap`, zero live `wt exec` grep, live E2E `vibe` + `vwt` + `/home/olegchir/.local/bin/agy` (`1.5.27`) | `accepted` |
