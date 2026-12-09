# Mode 2 Plan (Post-Gate F Revised) — Cycle A: `worktree-family-2026-12`

- **Campaign:** `worktree-family-2026-12`
- **VibeSDD Change:** `chg-9976d776e8e7d69efdcfb867d18b72d6` (`vibevm/vibespecs/changes/chg-9976d776e8e7d69efdcfb867d18b72d6/`)
- **Frozen Contract:** [CONTRACT.md](CONTRACT.md)
- **Triage:** [audit/TRIAGE.md](audit/TRIAGE.md)
- **Gate F Review:** [audit/raw/gate-f-review.md](audit/raw/gate-f-review.md) (all 4 blockers resolved below)

## Execution DAG (100% Green Workspace Compilation at Every Commit, Strict `< 600`-Line Budget)

```text
Wave 0 (Coordinator): WTF-00 (PROP-074 #WORKTREE-FAMILY spec/plan anchor — accepted f1a85708f)
    │
    ▼
Wave 1:  WTF-01  (crates/vibe-wt: family/{mod,model,lock,store,reconcile,journal}.rs — locked CAS store, pending create+remove ops, strict UTF-8 admin-ID self-healing reconciliation, cycle-free reparent API)
    │
    ▼
Wave 2:  WTF-02a (crates/vibe-wt + host hydrate handoff: family/{transfer,transfer_files}.rs, ops_switch/child.rs, hydrate/protected.rs, host wt/{mod,hydrate}.rs — parent→child creation, read-only 3-state dirty transfer vs --no-stash, protected host hydration before live publication)
    │
    ▼
Wave 3:  WTF-02b (crates/vibe-wt + RemoveOptions callers: family/{render,merge_target,remove_plan,remove_exec}.rs, cli/family.rs, cli/dispatch/selection.rs, ops_merge expected_target_oid + linked parent default, centralized non-leaf remove/--reparent/--recursive guard, recover mutation classification, host worktree_exit.rs RemoveOptions literal)
    │
    ▼
Wave 4:  WTF-03  (crates/vibe-cli: +child / +wt --child / --no-stash / +no-stash grammar, pure --dry-run --json parent_worktree + transfer_dirty, host protected hydration + finalize_pending_child, family-parent + parent-edge WorktreeLease pinning & revalidation, mcp_inventory & cli_wt_family tests)
    │
    ▼
Wave 5 (Coordinator): WTF-04 (cargo build --bin vibe --bin vwt, promote PROP-074 #WORKTREE-FAMILY-SPEC to impl/done, specmap, vibe check, Windows cross-check, fs-guard, conform, live E2E + agy 1.5.27, VERIFICATION-REPORT.md)
```

## Entry Registry (All Gate F Blockers Resolved)

| Entry | Wave | Depends On | Write Area | Bounded Witness + 3-Way Compile Check | State |
|---|---|---|---|---|---|
| `WTF-00` | 0 | — | `vibevm/vibespecs/common/PROP-074-user-project.xml` | `target/debug/vibe check` | `accepted f1a85708f` |
| [WTF-01](entries/WTF-01.md) | 1 | `WTF-00` | `crates/vibe-wt/src/lib.rs`, `crates/vibe-wt/src/family/**`, `crates/vibe-wt/tests/wtf_family_store.rs` | `bash tools/cargo-test-ran.sh -p vibe-wt --lib wtf_ && bash tools/cargo-test-ran.sh -p vibe-wt --no-default-features --lib wtf_ && bash tools/cargo-test-ran.sh -p vibe-wt --test wtf_family_store wtf_ && cargo test -p vibe-wt && cargo test -p vibe-wt --no-default-features && cargo check -p vibe-cli --bin vibe` | `accepted ccd3fbc77` |
| [WTF-02a](entries/WTF-02a.md) | 2 | `WTF-01` | `crates/vibe-wt/src/lib.rs`, `crates/vibe-wt/src/family/**`, `crates/vibe-wt/src/ops_switch.rs`, `crates/vibe-wt/src/ops_switch/**`, `crates/vibe-wt/src/hydrate.rs`, `crates/vibe-wt/src/hydrate/**`, `crates/vibe-wt/src/cli/{mod.rs,dispatch.rs}`, `crates/vibe-wt/tests/wtf_dirty_transfer.rs`, `crates/vibe-cli/src/commands/wt/{mod.rs,hydrate.rs}` | `bash tools/cargo-test-ran.sh -p vibe-wt --lib wtf_ && bash tools/cargo-test-ran.sh -p vibe-wt --test wtf_dirty_transfer wtf_ && cargo test -p vibe-wt && cargo test -p vibe-wt --no-default-features && cargo check -p vibe-cli --bin vibe` | `accepted a6ca9f94e` |
| [WTF-02b](entries/WTF-02b.md) | 3 | `WTF-02a` | `crates/vibe-wt/src/lib.rs`, `crates/vibe-wt/src/family/**`, `crates/vibe-wt/src/cli/{mod.rs,dispatch.rs,family.rs}`, `crates/vibe-wt/src/cli/dispatch/selection.rs`, `crates/vibe-wt/src/ops_merge.rs`, `crates/vibe-wt/src/ops_remove.rs`, `crates/vibe-wt/src/ops_remove/**`, `crates/vibe-wt/src/recover/**`, `crates/vibe-wt/tests/wtf_family_cli.rs`, `crates/vibe-cli/src/commands/agent/launch/worktree_exit.rs` | `bash tools/cargo-test-ran.sh -p vibe-wt --lib wtf_ && bash tools/cargo-test-ran.sh -p vibe-wt --test wtf_family_cli wtf_ && cargo test -p vibe-wt && cargo test -p vibe-wt --no-default-features && cargo check -p vibe-cli --bin vibe` | `accepted ca496399d` |
| [WTF-03](entries/WTF-03.md) | 4 | `WTF-02b` | `crates/vibe-cli/src/cli/{wt.rs,mcp_inventory_tests.rs}`, `crates/vibe-cli/src/commands/agent/launch/**`, `crates/vibe-cli/src/commands/wt/**`, `crates/vibe-cli/tests/{cli_wt_family.rs,cli_wt_agent_lifecycle.rs,cli_wt_parity.rs}` | `bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe mcp_inventory && bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe wtf_ && bash tools/cargo-test-ran.sh -p vibe-cli --test cli_wt_family wtf_ && cargo test -p vibe-cli --test cli_wt_family --test cli_wt_agent_lifecycle --test cli_wt_agent --test cli_wt_parity && cargo check -p vibe-wt && cargo check -p vibe-wt --no-default-features && cargo check -p vibe-cli --bin vibe` | `accepted ac3f06847` |
| [WTF-04](entries/WTF-04.md) | 5 | `WTF-03` | `vibevm/vibespecs/common/PROP-074-user-project.xml`, `specmap.json`, `campaigns/worktree-family-2026-12/VERIFICATION-REPORT.md` | `cargo build --bin vibe --bin vwt`, `target/debug/vibe check`, Windows GNU cross-check, `fs-guard`, `conform`, `specmap`, live E2E (`vwt switch --child` + `vwt family \| grep` + `vwt merge` + `vibe agent agy +child +keep` with `agy 1.5.27`) | `accepted` |
