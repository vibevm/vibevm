# Plan — `workflow-diagnose-perf-2026-12` (Frozen after Gate F Cold Review)

- **Contract:** `campaigns/workflow-diagnose-perf-2026-12/CONTRACT.md` (FROZEN & CONFIRMED 2026-12-07)
- **Baseline SHA:** `399df2babfabc586bfb1070aa972a7d6d78b81a6` (`main`, tag `v1.0.15`)
- **Full Gate:** `cargo xtask specmap && cargo xtask fs-guard check && cargo xtask conform check && cargo test -p vibe-workflow && cargo test -p vibe-mcp && bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe mcp_inventory_tests && bash tools/cargo-test-ran.sh -p vibe-cli --test workflow_cli && bash tools/cargo-test-ran.sh -p vibe-cli --test workflow_mcp_parity && vibe check --path .`

## Execution DAG

```
WDP-01 (diagnose/tree split, D1-A, D2-A, D3-B, O(F·depth) partition, PROP-093)
  ├── WDP-02 (evidence.rs: in-process blob hash, O(E+F+D), revision/xml_facts)   [parallel with WDP-03]
  └── WDP-03 (slop/accelerator: O(N) XML, indexed edges, streamed hash, D1-A/D3-B walk, parallel attach)
        └── WDP-04 (vibe-workflow: diagnose_held_domain + import_dialect PreviewContext)
              └── WDP-05a (vibe-mcp: workflow_diagnose.domain + skill_template + PROP-096)
                    └── WDP-05b (vibe-cli: diagnose --domain + CLI↔MCP parity + PROP-093)
```

*(Operational step D5-A — pruning 240 stale `.claude/worktrees/` — runs AFTER benchmarking D1-A live against those 240 worktrees, and is strictly local/outside git commits.)*

## Completion List

### WDP-01
Outcome: `diagnose` skips non-root `.git` and agent/worktree dirs (D1-A), evaluates `source_level()` top-down (D2-A), folds Cargo workspace members into workspace root (D3-B), pre-partitions `tree.{files,dirs,errors}` in `O(F·depth)`, extracts `diagnose/tree.rs` (keeping `diagnose.rs` <500 lines), and amends `PROP-093#WF-CONSUMER-DIAGNOSE`.
Write:   crates/vibe-workflow/src/diagnose.rs, crates/vibe-workflow/src/diagnose/tree.rs, crates/vibe-workflow/tests/diagnose_perf_and_scope.rs, vibevm/vibespecs/common/PROP-093-workflow-driver-and-control-levels.xml
Check:   bash tools/cargo-test-ran.sh -p vibe-workflow --test diagnose_perf_and_scope
State:   accepted 703d0de55
Note:    campaigns/workflow-diagnose-perf-2026-12/entries/WDP-01.md

### WDP-02
Outcome: `evidence.rs` deduplicates `w.blobs` by `(path, sha256, mode)`, verifies tracked blobs in-process via `ring` SHA-1 and `sha2` SHA-256 with strict `blob` type and regular-file mode checks (0 `git cat-file` forks), pre-indexes `entries`/`derived` by parent dir, removes redundant inner `revision(root)`, skips `revision()` when `requirements` is empty and `specmap.toml` absent, and fast-paths attribute-less tags in `xml_facts()`.
Write:   crates/vibe-workflow/src/diagnose/evidence.rs, crates/vibe-workflow/tests/evidence_blob_verification.rs
Check:   bash tools/cargo-test-ran.sh -p vibe-workflow --test evidence_blob_verification
State:   accepted 9c8aefe21
Note:    campaigns/workflow-diagnose-perf-2026-12/entries/WDP-02.md

### WDP-03
Outcome: `spec_smells.rs` slices XML opening tags to `>` (`O(N)`), deduplicates `w.blobs`, and indexes edges (`O(N)`); `slop/mod.rs` streams `serde_json::to_writer` into `Sha256`, exposes `pub(crate) fn excluded`, skips non-root `.git`/`.worktrees`/`.zcode`, folds Cargo workspace members identically to `diagnose`, shares `Workspace::discover_selected` + held `Project` with `accelerator::inspect_with`, optimizes `code_signals::measure`; `diagnose_held` runs `slop::attach` via bounded `std::thread::scope` (`available_parallelism()`) with deterministic sorted output.
Write:   crates/vibe-workflow/src/slop/mod.rs, crates/vibe-workflow/src/slop/spec_smells.rs, crates/vibe-workflow/src/slop/code_signals.rs, crates/vibe-workflow/src/accelerator/mod.rs, crates/vibe-workflow/src/accelerator/ai_native.rs, crates/vibe-workflow/src/diagnose.rs, crates/vibe-workflow/tests/slop_perf_and_workspace.rs
Check:   bash tools/cargo-test-ran.sh -p vibe-workflow --test slop_perf_and_workspace
State:   accepted db2bed0e1
Note:    campaigns/workflow-diagnose-perf-2026-12/entries/WDP-03.md

### WDP-04
Outcome: `vibe-workflow` exposes `diagnose_domain(root, domain)` and `diagnose_held_domain(project, domain: Option<&str>)` (returning `WF-UNSAFE-PATH` on escape/symlink/excluded segments and `WF-PREREQUISITE-MISSING` on absent/non-dir target, scoping diagnosis cleanly to one domain including mounted rows), and caches `head(project)` + root `vibe.toml` lazily via `PreviewContext` across `import_dialect::finish_preview()` calls.
Write:   crates/vibe-workflow/src/diagnose.rs, crates/vibe-workflow/src/diagnose/import.rs, crates/vibe-workflow/src/tracks/import_dialect.rs, crates/vibe-workflow/tests/diagnose_domain_scope.rs
Check:   bash tools/cargo-test-ran.sh -p vibe-workflow --test diagnose_domain_scope
State:   accepted 6d844803d
Note:    campaigns/workflow-diagnose-perf-2026-12/entries/WDP-04.md

### WDP-05a
Outcome: MCP `workflow_diagnose` accepts optional `domain` property with `WF-UNSAFE-PATH` containment, updates `skill_template.md`, `strict_arguments_sweep.rs`, and `PROP-096#MCP-WORKFLOW-TOOLS`.
Write:   crates/vibe-mcp/src/tools/workflow.rs, crates/vibe-mcp/src/tools/workflow/read.rs, crates/vibe-mcp/src/skill_template.md, crates/vibe-mcp/tests/strict_arguments_sweep.rs, vibevm/vibespecs/common/PROP-096-mcp-prompts-and-external-migration.xml
Check:   bash tools/cargo-test-ran.sh -p vibe-mcp --test strict_arguments_sweep workflow_diagnose_accepts_domain_and_refuses_escape
State:   accepted 50bc407e0
Note:    campaigns/workflow-diagnose-perf-2026-12/entries/WDP-05a.md

### WDP-05b
Outcome: CLI `vibe workflow diagnose --domain <rel>` delegates to `diagnose_held_domain`, achieves byte-for-byte CLI↔MCP JSON parity on valid domains and `WF-UNSAFE-PATH` escapes, and updates `PROP-093#WF-CLI-SURFACE`.
Write:   crates/vibe-cli/src/cli/workflow.rs, crates/vibe-cli/src/commands/workflow/mod.rs, crates/vibe-cli/tests/workflow_mcp_parity.rs, vibevm/vibespecs/common/PROP-093-workflow-driver-and-control-levels.xml
Check:   bash tools/cargo-test-ran.sh -p vibe-cli --test workflow_mcp_parity workflow_diagnose_domain_cli_mcp_parity_and_escape_refusal
State:   accepted 6c75d1990
Note:    campaigns/workflow-diagnose-perf-2026-12/entries/WDP-05b.md
