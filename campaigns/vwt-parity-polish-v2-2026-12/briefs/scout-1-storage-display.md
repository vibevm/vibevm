##subagent-quiet-clause

# Mode 1 Read-Only Audit — Scout 1: Core Storage, Reflink, Partial Hydration & PROP-060 Display

**Role:** Mode 1 Read-Only Codebase Scout (DO NOT edit any tracked source file; DO NOT run `git commit`; keep your worktree clean).  
**Output file:** Write your complete Markdown audit report to `/data/git/vibevm/campaigns/vwt-parity-polish-v2-2026-12/audit/raw/scout-1-storage-display.md`, then finish with `orca orchestration worker-done` containing a concise executive summary.

## Context & Files to Read

Read ONLY these files (do not read the full 145k boot lane):
1. `/data/git/vibevm/campaigns/vwt-parity-polish-v2-2026-12/VISION.md`
2. `/data/git/vibevm/campaigns/vwt-parity-polish-v2-2026-12/audit/SCOPE.md`
3. `crates/vibe-reflink/src/lib.rs`, `tree.rs`, `ops.rs`, `macos.rs`, `linux.rs`, `windows.rs`, `Cargo.toml`
4. `crates/vibe-install/src/` (locate materialization entrypoints, `fs-guard` usage, CAS usage, `--link-mode` wiring)
5. `crates/vibe-workspace/src/` (locate CAS helpers `ensure_cas_entry` / `materialize_slot_from_cas`, `is_symlink` / junction checks, `vibe.lock` reader)
6. `crates/vibe-cli/src/commands/install.rs` (and `install/`), `reinstall.rs` (and `reinstall/`), `wt.rs`, `clean.rs`, `prune.rs` (or `cache/`), `cli.rs` (install/reinstall args)
7. `crates/vibe-cli/src/command_progress.rs`, `crates/vibe-cli/src/output.rs` (PROP-060 display/spinner/pseudographics patterns)
8. `conform.toml` (only sections mentioning `vibe-reflink`, `vibe-install`, `vibe-wt`, `fs-guard`, `env_roots`)

## Exact Questions to Answer (cite exact `file:line` for every claim!)

1. **A1 — Per-disk CAS + `--link-mode` in `vibe install` / `vibe reinstall`:**
   - Trace the exact call path from `vibe install` / `vibe reinstall` CLI args → `vibe-orchestrator` / `vibe-install` → disk write.
   - How does `vibe-install` maintain strict-zero `fs-guard` (0 raw `std::fs`) while `vibe-reflink` / CAS uses OS linking syscalls? Where does the clean boundary sit (`vibe-workspace` / `vibe-safefs` / trait callback)?
   - What exact CLI flags & config precedence (`--link-mode` > `storage.toml` > default `auto`) must be wired without breaking `1.0.15` defaults or MCP inventory?
2. **A2 — APFS O(1) directory `clonefile(2)` fast path in `vibe-reflink::tree.rs`:**
   - Inspect `macos::clonefile_entry` and `tree::link_tree`. Where exactly should the directory-level `clonefile(2)` attempt happen before `WalkDir`?
   - What edge cases must fall back to recursive walk (non-empty/existing dest, exclude filters, cross-volume `EXDEV`, non-APFS `ENOTSUP`, symlinks)? How should `LinkSummary` report O(1) cloned dir stats?
3. **A3 — Per-slot partial-lock donor hydration in `vibe wt init`:**
   - Inspect `crates/vibe-cli/src/commands/wt.rs` where donor `vibe.lock` is currently compared.
   - What is the exact schema of `vibe.lock` packages (`group`, `name`, `version`, `content_hash`, slot path) so we can hydrate matching packages individually from donor/CAS and only fall back to `vibe install` for changed/missing slots?
4. **A5 — Unified `vibe_reflink::is_symlink_or_junction(&Metadata) -> bool`:**
   - List EVERY call site across `crates/vibe-wt`, `crates/vibe-workspace`, `crates/vibe-cli` (`wt.rs`, `clean.rs`, `prune.rs`, etc.) that checks `.is_symlink()` or `FILE_ATTRIBUTE_REPARSE_POINT`, and confirm safe replacement semantics on Windows junctions + Unix symlinks.
5. **B6 — Parallel non-CoW `COPY_POOL` + background I/O priority + streaming progress callback:**
   - Design the exact API addition in `vibe-reflink` (`LinkOptions` / `CopyProgress` / `ProgressSink` / `concurrency`) with ZERO new external crates (`std::thread::scope` + bounded queue) vs `rayon` tradeoff.
   - Confirm exact cross-OS background I/O priority APIs (`libc` / `windows-sys` already in workspace!) and ensure non-fatal fallback on restricted containers/kernels.
6. **B2 — PROP-060 visual alignment between `vibe install` and standalone `vibe-wt`:**
   - Summarize `vibe-cli`'s exact visual grammar (colors, glyphs, ASCII fallback, spinner styles, TTY/NO_COLOR rules, `--json` behavior) from `output.rs` + `command_progress.rs`.
   - Propose how `vibe-wt` (standalone, using only already-locked `console` + `indicatif`) can achieve 100% visual harmony with `vibe install` AND expose a crisp agent-mode switch (`--plain` / `--simple` / `--agentic`).
