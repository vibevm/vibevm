# Mode 1 Audit Scope — `vwt-parity-polish-v2-2026-12`

**Baseline HEAD:** `a4eddc4c8` (`main`, local)  
**Vision:** [VISION.md](../VISION.md)  
**Worktrunk Reference:** `/home/olegchir/.gemini/antigravity-cli/brain/a33b0468-3d65-43f9-8657-c62bbc69fc7d/scratch/worktrunk-ref` (`v0.83.0`) & [Campaign 1 WORKTRUNK-REFERENCE.md](../../vwt-reflink-vibedeps-2026-12/WORKTRUNK-REFERENCE.md)  
**VibeSDD Dogfood Journal:** `/home/olegchir/temp/VIBESDD.md`

---

## Audit Scout Partitioning (4 Parallel Read-Only Orca Workers)

1. **Scout 1 — Core Storage, Reflink & Rich Display Foundations (`vibevm-builder-8`)**
   - Audit `crates/vibe-reflink`, `crates/vibe-install`, `crates/vibe-workspace`, `crates/vibe-cli/src/commands/{install,reinstall,wt,clean,prune}.rs`, and `crates/vibe-cli/src/{output.rs,command_progress.rs}` (PROP-060 display).
   - Map exact hook points for:
     - A1: per-disk CAS + `--link-mode` in `vibe install` / `vibe reinstall` (preserving `vibe-install` strict-zero `fs-guard`!).
     - A2: APFS O(1) directory `clonefile(2)` fast path in `vibe-reflink::tree.rs`.
     - A3: per-slot partial-lock donor hydration in `vibe wt init`.
     - A5: unified `vibe_reflink::is_symlink_or_junction` across all call sites.
     - B6: parallel non-CoW `COPY_POOL` + background I/O priority + streaming progress callback.
     - B2: how `vibe-cli` PROP-060 progress rendering works and how `vibe-wt` can match its visual polish while staying standalone (zero `vibe-*` deps).

2. **Scout 2 — `vibe-wt` UX, Templates, Detached Hooks, Picker, Recovery & `step` (`vibevm-builder-9`)**
   - Audit `crates/vibe-wt/src/**` AND `worktrunk-ref/src/**` for:
     - A4: `vwt --help` doctest leak (`cli.rs`).
     - B3: Shell RC auto-installer & completions (bash, zsh, fish, PowerShell; skipping Nushell) — exact consent/diff/fenced-block design.
     - B4: `minijinja` + fast native tokens — exact Worktrunk variables/filters vs VibeWT extensions (`slot`, `port_offset`, `vwt eval`), crate feature flags & binary size impact.
     - B5: Detached background hook runner (`run-pipeline`) — Worktrunk's approach vs our structured `.git/vwt/hooks/runs/` ledger + cross-OS process-group cancel + `vwt hooks status/logs/cancel`.
     - B7: Interactive fuzzy-picker (`vwt switch`) using already-locked `ratatui-core` + `ratatui-widgets` + `ratatui-crossterm` vs `worktrunk-ref`'s `skim` picker.
     - B11: Deleted-CWD recovery (`worktrunk-ref/src/commands/recover.rs` + shell wrapper handoff).
     - B12: Standalone atomic `step diff` / `step push` / `step rebase` / `step squash` + backup refs.

3. **Scout 3 — Scale/Caches/CI/Forges (incl. GitVerse), IDE-Safe `promote/relocate/--reap`, & 5 VibeSDD UX Fixes (`vibevm-builder-6`)**
   - Audit `worktrunk-ref/src/commands/list/**`, `worktrunk-ref/src/git/ci/**`, `worktrunk-ref/src/commands/step_promote.rs` / `relocate` / `remove`, AND our host VibeSDD crates (`crates/vibe-workflow`, `crates/vibe-requirements`, `crates/vibe-cli/src/{cli.rs,commands/change*,commands/workflow*,commands/units.rs,commands/process*}`, `xtask/src/specmap.rs`):
     - B8: Forge abstraction (`gh`, `glab`, `tea`, `az`, **GitVerse** `api.gitverse.ru` native REST client) — auth, URL formats (`/pulls/`), refspecs, `reqwest` impact on standalone `vwt`.
     - B9: Progressive TTY `list`, 8 disk SHA caches, CI column, `statusline`, and 100 GB / 1,500-worktree scale bottlenecks.
     - B13: `step promote`, `step relocate`, `remove --reap` — exact conflict surfaces with IntelliJ IDEA, Orca, VS Code, `rust-analyzer`, and Windows file locking.
     - A6: Exact file:line root causes and clean fix plans for all 5 VibeSDD UX fixes from `/home/olegchir/temp/VIBESDD.md`.

4. **Cold Skeptic — Adversarial Architecture, Dependency & Risk Review (`vibevm-builder-7`)**
   - Read `VISION.md`, `Cargo.toml`, `conform.toml`, `crates/vibe-wt/**`, and `crates/vibe-reflink/**`.
   - Challenge every risky assumption:
     - Dependency & compile-time footprint (`minijinja`, `reqwest`, `ratatui-*`, `indicatif`, `console`, `dialoguer` in standalone `vwt` — should any be Cargo features or default-on?).
     - 1,500-worktree scale traps (FD exhaustion, unbounded git spawns, cache lock contention, slow `du` on 100 GB `target/`).
     - IDE/Orca/Windows traps (`step promote` with dirty index or IDEA open, `relocate` breaking Orca worktree registry or `.idea/` absolute paths, Windows Restart Manager API / handle contention, detached hook orphan leaks).
     - CLI ergonomics & agent-mode traps (flag naming `--plain` vs `--simple` vs `--agentic`, `vibe wt` vs `vwt` flag parity, `mcp_inventory_tests.rs`, `conform.toml` `env_roots` & 600-line file cap).
     - Surface the exact 4–6 irreversible Product Freeze forks for `DECISION-SHEET.md`!
