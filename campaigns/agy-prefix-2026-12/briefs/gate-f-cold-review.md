##subagent-quiet-clause

# Mode 2 Gate F — Fresh Cold Entry Review (`agy-prefix-2026-12`)

You are an independent Fresh Cold Entry Reviewer for Process Neon Mode 2 Gate F (`neon-decompose.md` §5).
**Baseline SHA:** `dfeac84f70d6e83aaa0257780a16f05a0b984b5d` (checked out in your worktree).

## Strict Rules
- **DO NOT edit any product code, Cargo files, tests, or specs.**
- **DO NOT read `VISION.md` or `audit/` design discussions** — evaluate the plan and entries **cold** against `CONTRACT.md`, the actual baseline codebase at `dfeac84f70d6e83aaa0257780a16f05a0b984b5d`, and the bounded executor rules (`vibevm/vibedeps/org.vibevm.sdd.bounded/1.0.15/rules/worker.md` & `decomposing.md`)!
- **Write ONLY ONE file:** `/data/git/vibevm/campaigns/agy-prefix-2026-12/audit/raw/gate-f-review.md`.
- Do NOT spawn subagents.

## Inputs to Review Cold
1. `/data/git/vibevm/campaigns/agy-prefix-2026-12/CONTRACT.md`
2. `/data/git/vibevm/campaigns/agy-prefix-2026-12/PLAN.md`
3. `/data/git/vibevm/campaigns/agy-prefix-2026-12/entries/AGY-01.md` through `AGY-06.md`
4. `/data/git/vibevm/vibevm/vibespecs/changes/chg-8d40db27b527ece0cab5bc9735265092/{intent.md,acceptance.md,delta.toml}`
5. Verify against actual files in `/data/git/vibevm` at `dfeac84f70d6e83aaa0257780a16f05a0b984b5d`!

## Gate F Cold Checklist
For EVERY entry `AGY-01`..`AGY-06`, check cold:
1. **Disjoint Write Areas:** Are parallel entries (`AGY-02 || AGY-03` and `AGY-04 || AGY-05`) 100% file-disjoint? Does ANY entry need to edit a file outside its declared `Write` area to make its `Check` compile and pass?
   - **CRITICAL CHECK:** After `AGY-01` removes `AgentId::Gemini` and adds `AgentId::Agy` / `CondAgent::Agy` / `AgyHarness`, will `cargo test -p vibe-core -p vibe-secrets -p vibe-specdoc -p vibe-app` compile cleanly WITHOUT touching `vibe-workspace`, `vibe-agent-projection`, or `vibe-cli`? Check every `match AgentId::*` and `match CondAgent::*` across those 4 crates!
   - **CRITICAL CHECK:** After `AGY-02` adds `Agent::Agy` and `AGY-03` adds `HarnessKind::Agy`, check every exhaustive `match Agent::*` / `match HarnessKind::*` inside `vibe-agent-projection`, `vibe-mcp`, `vibe-lifecycle`, `vibe-workspace`, and `vibe-cli` (`AGY-04` vs `AGY-05`) — is there ANY file in `vibe-cli` NOT covered by either `AGY-04` or `AGY-05`, OR covered by BOTH?!
2. **Compilation & Test Integrity per Wave:** Will each entry's `Check` command compile and execute real tests (>0 tests) at its point in the DAG? Check if `AGY-04` and `AGY-05` can compile independently in `vibe-cli` (remember: `vibe-cli` is ONE crate — if `AGY-04` edits `vibe-cli` while `wt_exec.rs` still has an un-updated `match HarnessKind::*` missing `HarnessKind::Agy` or `AgentId::Gemini`, `cargo test -p vibe-cli` in `AGY-04` will FAIL TO COMPILE unless `wt_exec.rs` compiles first or `AGY-04`/`AGY-05` are ordered or handled cleanly!!). **VERIFY THIS CAREFULLY!**
3. **Closed Vocabulary & Contract Fidelity:** Do all names, paths, flags, precedence rules, and non-goals (`GEMINI.md` untouched, `use_prefix` user-only, `agy` 1.5.27 pin, 14 tools, 24 KB chunking, `rootConversationId` guard, `~/.gemini/config/mcp_config.json`, `~/.gemini/config/skills/`, `.agents/skills/`) match `CONTRACT.md` verbatim?
4. **Hidden Traps:** Any `fs-guard`, `conform`, `mcp_inventory`, doctests, or `vibe-cli` binary vs library target gotchas?

## Deliverable
Write `/data/git/vibevm/campaigns/agy-prefix-2026-12/audit/raw/gate-f-review.md` with:
- Clear **VERDICT**: `PASS` or `REVISE` (with exact numbered blockers).
- Per-entry cold audit table (`AGY-01`..`AGY-06`).
- Exact list of any missing files, overlapping files, or crate-compilation ordering blockers (especially `AGY-04` vs `AGY-05` in `vibe-cli`!).

When done, report concise summary via `worker_done`.
Placement: this machine (local), the user named it.
