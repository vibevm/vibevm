# Scope — `workflow-diagnose-perf-2026-12`

- **Baseline SHA:** `399df2babfabc586bfb1070aa972a7d6d78b81a6` (`main`, tag `v1.0.15`)
- **Campaign directory:** `campaigns/workflow-diagnose-perf-2026-12/`
- **Mode:** Mode 1 (Audit) — read-only investigation, zero edits to product code or normative specs.

## Question

How do we eliminate the `>90s` hang (on trees containing agent worktrees) and optimize `vibe workflow diagnose` (and its underlying `vibe-workflow` diagnosis + `slop` observation pipeline) from `~4.16s` on a clean monorepo down to sub-second latency, without weakening any security, TOCTOU, `safefs`, or `PROP-093`/`PROP-095`/`PROP-096` provenance guarantees?

## In Scope

1. `crates/vibe-workflow/src/diagnose.rs`, `diagnose/evidence.rs`, `diagnose/import.rs`
2. `crates/vibe-workflow/src/slop/` (`mod.rs`, `spec_smells.rs`, `code_signals.rs`, `test_signals.rs`, `ratchet.rs`)
3. `crates/vibe-workflow/src/accelerator/` (`mod.rs`, `ai_native.rs`, `intake.rs`, `findings.rs`)
4. `crates/vibe-workflow/src/tracks/adopt.rs` (only the read-only `attach` / `cohort_marker` hot paths invoked by `diagnose`)
5. CLI/MCP surface for `vibe workflow diagnose` / `workflow_diagnose` (`crates/vibe-cli/src/cli/workflow.rs`, `crates/vibe-cli/src/commands/workflow/`, `crates/vibe-mcp/src/`)
6. Relevant normative specs (`PROP-093`, `PROP-095`, `PROP-096`) and existing tests (`crates/vibe-workflow`, `crates/vibe-cli/tests/trinity_*`) to verify every contract invariant before any optimization choice is made.

## Out of Scope

- Changing Ed25519 signing / `workflow decide` trust boundaries.
- Changing `vibe change` / `vibe process` (already `<1s`).
- Modifying `vibe-safefs` security invariants or weakening TOCTOU / symlink-rejection guarantees.
- Publishing packages or pushing to remotes.
