##subagent-quiet-clause

# Mode 1 Read-Only Audit — Scout 2: `vibe-wt` UX, Shell Installer, MiniJinja, Background Hooks, Fuzzy Picker, Recovery & `step`

**Role:** Mode 1 Read-Only Codebase & Reference Scout (DO NOT edit any tracked source file; DO NOT run `git commit`; keep your worktree clean).  
**Output file:** Write your complete Markdown audit report to `/data/git/vibevm/campaigns/vwt-parity-polish-v2-2026-12/audit/raw/scout-2-vwt-ux-features.md`, then finish with `orca orchestration worker-done` containing a concise executive summary.

## Context & Files to Read

Read ONLY these files (do not read the full 145k boot lane):
1. `/data/git/vibevm/campaigns/vwt-parity-polish-v2-2026-12/VISION.md`
2. `/data/git/vibevm/campaigns/vwt-parity-polish-v2-2026-12/audit/SCOPE.md`
3. `crates/vibe-wt/Cargo.toml` and `crates/vibe-wt/src/**` (especially `cli.rs`, `shell.rs`, `config.rs`, `hooks.rs`, `env.rs`, `ops_merge.rs`, `ops_remove.rs`, `ops_switch.rs`, `ops_list.rs`, `ops_inspect.rs`)
4. `crates/vibe-cli/src/cli/wt.rs`, `crates/vibe-cli/src/commands/wt.rs`, `crates/vibe-cli/src/commands/wt_exec.rs`
5. Worktrunk reference under `/home/olegchir/.gemini/antigravity-cli/brain/a33b0468-3d65-43f9-8657-c62bbc69fc7d/scratch/worktrunk-ref/src/` — specifically:
   - shell installer & completions (`shell/**`, `commands/config/shell.rs`)
   - MiniJinja template engine (`config/expansion.rs` or `template*`)
   - background hook pipeline (`commands/hooks.rs`, `commands/process.rs` or `run-pipeline`)
   - interactive picker (`commands/select/**`)
   - deleted-CWD recovery (`commands/recover.rs` or similar)
   - `step` subcommands (`commands/step_*.rs`)
6. `Cargo.toml` (check already-locked `ratatui-core`, `ratatui-widgets`, `ratatui-crossterm`, `console`, `indicatif`, `dialoguer`)

## Exact Questions to Answer (cite exact `file:line` for every claim!)

1. **A4 — `vwt --help` doctest leak:**
   - Identify every clap `#[command(...)]` / `#[arg(...)]` struct/enum in `crates/vibe-wt/src/cli.rs` (and `crates/vibe-cli/src/cli/wt.rs`) where Rustdoc examples leak into `--help`, and verify the exact `long_about = None` fix.
2. **B3 — Consent-Gated Shell RC Auto-Installer & Completions (bash, zsh, fish, PowerShell; NO Nushell):**
   - Compare Worktrunk's RC installer & dynamic completion protocol against our existing `crates/vibe-wt/src/shell.rs`.
   - Specify exact RC file paths per OS/shell, fenced marker blocks, interactive diff+confirm (`dialoguer`) vs `--yes`/`--apply`/`--dry-run` non-interactive rules, and dynamic completion design without Nushell.
3. **B4 — Dual Template Engine (Fast Tokens + Sandboxed `minijinja`) — Better Than Worktrunk:**
   - Catalog EVERY variable and filter Worktrunk exposes in MiniJinja.
   - Map how we preserve 100% compatibility with our existing `{repo}`/`{branch}`/`{slot}` tokens (fast path when no `{{`/`{%`) while embedding `minijinja` (Apache-2.0) with strict undefined errors, source+span diagnostics, VibeWT extras (`slot`, `port_offset`, `link_mode`, `agent`), and `vwt eval <template>`.
   - Check `minijinja` Cargo feature flags (minimal set: no `builtins` bloat or which features are needed? fuel/recursion limits?).
4. **B5 — Detached Background Hook Runner (`run-pipeline`) — Better Than Worktrunk:**
   - Audit how Worktrunk spawns detached hooks, passes env/directives, and logs output.
   - Design our improved architecture: `.git/vwt/hooks/runs/<run-id>/status.json` + bounded log rotation + `vwt hooks status|logs|cancel` + cross-OS process-group kill (Unix `pgid` / Windows Job Object or `taskkill /T`) + zero-race `ApprovedHookPlan` digest check + `--wait`/`--foreground`.
5. **B7 — Interactive Fuzzy-Picker (`vwt switch` with no args) — Better Than Worktrunk:**
   - Audit Worktrunk's `skim` picker (and why it fails/degrades on Windows).
   - Design our cross-platform native TUI picker using ONLY already-locked `ratatui-core` + `ratatui-widgets` + `ratatui-crossterm` (check exact crate versions & APIs in workspace `crates/vibe-cli/src/commands/workspace_tui/` or `tree/`!).
   - Specify non-blocking progressive population for 1,500+ worktrees, fuzzy matcher (lightweight in-crate fuzzy scorer vs crate), 4 preview tabs (Overview / Diff / Log / Locks), quick keys, and clean non-TTY/`--plain` refusal.
6. **B11 — Deleted-CWD Recovery:**
   - Inspect how Worktrunk implements deleted-CWD recovery and how our `VWT_DIRECTIVE_FILE` / shell wrapper can recover seamlessly across Linux, macOS, and Windows.
7. **B12 — Standalone Atomic `step diff` / `step push` / `step rebase` / `step squash` — Better Than Worktrunk:**
   - Inspect Worktrunk's `step_*` commands and design our improved deterministic equivalents: automatic backup refs (`refs/vwt/backup/...`), `--dry-run`, `--json`, `--plain`, zero LLM calls, safe `--force-with-lease` push semantics.
8. **File-size & `conform.toml` budget check:**
   - Note current line counts of `crates/vibe-wt/src/*.rs` and where module splits are needed to stay strictly ≤ 600 LOC/file and keep all `std::env::var` isolated in `env.rs`.
