# Decision Sheet — `workflow-diagnose-perf-2026-12`

All facts below are `observed` at baseline SHA `399df2bab`. Pure internal optimizations (`F-02`, `F-03`, `F-04`, `F-05`, `F-06`, `F-07`, `F-12`) have zero semantic/contract change and will be included automatically once the contract is frozen. Below are the **5 independent product/operational forks** that require owner selection before Mode 2 (Decompose).

---

### D1 — Directory Exclusions in `diagnose.rs::Tree::walk` (Nested `.git` & Agent Dirs)
**Context:** `diagnose.rs::ignored()` skips 6 names (`.git`, `.vibe`, `target`, `node_modules`, `vibedeps`, `vibepacks`), while `slop/mod.rs::excluded()` skips 12 (adding `generated`, `boot`, `.agents`, `.claude`, `.opencode`, `.qwen`). As a result, `diagnose` walks all 240 `.claude/worktrees/` (>90s hang) and emits `"slop snapshot: WF-UNSAFE-PATH"` on domains inside those 6 extra dirs. Note: `installed()` probes `.agents/.claude/.opencode/.qwen/skills` directly via `project.dir_if_present`, NOT via `Tree::walk`, and `.cursor/rules/` + `.github/` remain walked for `L3`.
- **D1-A (Advice — Recommended):** Skip any non-root directory containing a `.git` entry (linked worktrees & nested clones) AND align `diagnose.rs::ignored()` to exclude `.claude`, `.agents`, `.opencode`, `.qwen`, `.worktrees`, `.zcode` (keeping `boot` untouched only for `evidence::facts()` OR also excluding generated boot outputs in `facts()`, while never creating phantom domains inside agent/worktree dirs).
  - *Consequence:* Permanently eliminates the >90s hang on any repo with agent worktrees, fixes the `WF-UNSAFE-PATH` slop mismatch, breaks 0 existing tests. Trade-off: git submodules with `.git` won't be auto-discovered as nested consumer domains.
- **D1-B:** Exclude only agent/worktree directory names (`.claude`, `.agents`, `.opencode`, `.qwen`, `.worktrees`, `.zcode`) without skipping arbitrary non-root `.git` directories.
  - *Consequence:* Fixes `.claude/worktrees` and `.worktrees`, keeps git submodules discoverable, but a custom nested worktree directory (e.g. `wt-foo/`) would still be walked.
- **D1-C (Do nothing on exclusions):** Keep current 6-name `ignored()`.
  - *Consequence:* Any repo with `.claude/worktrees` or `.worktrees` still hangs >90s and hits `WF-UNSAFE-PATH`.

---

### D2 — Top-Down Short-Circuit in `source_level()` (`diagnose.rs:165-207`)
**Context:** Today `source_level()` reads every `.rs/.go/.py/.ts/.js/.java/.c/.cpp` file from disk even when `CLAUDE.md` (`L3`), `docs/rfc` (`L2`), or `README.md` (`L1`) is already present — returning `"unknown"` if any source file is non-UTF-8. `PROP-093:32,40` states evidence rows apply top-down and L0a/L0b exclude L1–L7 witnesses.
- **D2-A (Advice — Recommended):** Two-pass top-down evaluation — check `L3 → L2 → L1` (filenames + `docs`/`docs/rfc*` dirs) first; only read source file bytes when `L3/L2/L1` are all absent (pure `L0a/L0b` domains still fail closed on unreadable/non-UTF-8 source files).
  - *Consequence:* Eliminates thousands of unnecessary file reads on brownfield/crate domains, passes all existing tests, matches `PROP-093:32,40`. Small semantic delta: a domain with both `README.md` (`L1`) and a non-UTF-8 `.c` fixture grades as `L1` instead of `unknown` (consistent with `L5–L7`).
- **D2-B (Keep current fail-closed scan):** Continue reading every source file even on `L1–L3` domains.
  - *Consequence:* Zero behavioral delta on mixed L1 + bad-UTF-8 domains, but slower on brownfield domains with large source trees.

---

### D3 — Domain Discovery Scope on Monorepos / Rust Workspaces (`crates/*`, `fixtures/*`, `campaigns/*`)
**Context:** On clean `~/git/system-vibevm`, `diagnose` emits **90 domains** (each `crates/*/Cargo.toml`, `fixtures/*`, `campaigns/*`). Cold Skeptic observed that treating Cargo workspace members as independent child boundaries also prevents root `.` from passing `d.owns()` in `health()` if root `specmap.toml` scans `crates/`.
- **D3-A (Advice — Recommended for this campaign):** Keep current domain-discovery semantics unchanged in this performance campaign (focus strictly on speed without changing `PROP-093` domain definitions); file the Rust workspace-member folding / `L7` `d.owns()` design question as a separate focused follow-up (`BACKLOG.md` / next campaign) so this campaign stays clean, fast, and zero-spec-churn.
  - *Consequence:* Zero breaking changes to `Diagnosis.domains` or `PROP-093`; clean `vibevm` still drops from `4.16s` to **<0.5s** via pure algorithmic + parallel speedups across all 90 domains.
- **D3-B:** Fold Cargo workspace members (`[workspace].members` without their own `vibe.toml` or dialect marker) into the workspace root domain in this same campaign (amending `PROP-093#WF-CONSUMER-DIAGNOSE`).
  - *Consequence:* Cuts domain count on `vibevm` from ~90 to ~40 and unblocks `L7` on Rust workspaces, but widens scope into `PROP-093` spec edits and changes `Diagnosis.domains` output for Rust workspace consumers.

---

### D4 — CLI / MCP Scoping Flags (`--domain` / `--no-slop`)
**Context:** `vibe workflow diagnose` and MCP `workflow_diagnose` currently take no scoping flags (CLI has `--path <subdir>`; MCP is pinned to workspace root).
- **D4-A (Advice — Recommended):** Do **not** add `--no-slop` (avoids `PROP-095:9` tension) and keep CLI/MCP surface unchanged in this campaign — if full `diagnose` drops under `~0.5s` on `vibevm` and `~0.1s` on `vcode-marketplace`, extra flags aren't needed.
  - *Consequence:* Zero schema/CLI/MCP churn, 100% `PROP-093`/`PROP-095`/`PROP-096` compatibility.
- **D4-B:** Add optional `--domain <rel-path>` (CLI + MCP `workflow_diagnose` with `WF-UNSAFE-PATH` containment, mirroring `workflow slop --scope`), leaving default full-repo behavior unchanged.
  - *Consequence:* Lets agents query just `"."` in `<100ms` even on huge monorepos; adds one optional CLI flag + MCP schema property (`strict_arguments_sweep.rs` update).

---

### D5 — Local Operational Cleanup of `/data/git/vibevm/.claude/worktrees/` (240 stale worktrees)
**Context:** 240 old Claude agent worktrees (~1.94M files) sit in `/data/git/vibevm/.claude/worktrees/` (untracked/ignored by git).
- **D5-A (Advice — Recommended):** Leave deletion out of code commits and ask owner whether to prune stale `.claude/worktrees/` locally via `git worktree prune` / cleanup after verifying none are active.
- **D5-B:** Do not touch `.claude/worktrees/` at all (keep them as a live regression benchmark for D1!).
