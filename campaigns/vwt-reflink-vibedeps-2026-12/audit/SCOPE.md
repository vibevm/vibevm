# Mode 1 Audit Scope — `vwt-reflink-vibedeps-2026-12`

**Date:** 2026-12-07
**Repository:** `/data/git/vibevm`
**Branch:** `main`
**Baseline SHA:** `b63012295` (post-`exe-runner-launchers-2026-12`, mirrored to GitHub & GitVerse)
**Mode:** Mode 1 — Strictly Read-Only Audit (ZERO edits to product code, manifests, or specs until Owner Decision Sheet + `CONTRACT.md` Architectural Gate confirmation).

## Problem Statement & Synergistic Goals
Combine two tightly coupled real-world developer/agent workflows into one coherent, synergistic architecture:

1. **Cross-OS CoW Reflink & Configurable Linking Engine:**
   - Five strategies: `auto` (`reflink` → `copy`), `reflink`, `hardlink` (read-only `0444`), `copy`, `symlink` (directory junction on Windows, symlink on Unix — explicitly supporting `--yolo` workflows).
   - 3-tier precedence: `CLI > per-worktree > per-project > per-user-global`.
   - Native OS implementations: Linux XFS/btrfs/bcachefs `FICLONE` (+ `ext4` loopback fallback verification), macOS APFS `clonefile(2)` (`flash` Intel + `wmac` ARM64), Windows ReFS `FSCTL_DUPLICATE_EXTENTS_TO_FILE` + NTFS fallback + directory junctions (`base`).

2. **`vibevm` `vibedeps` Hygiene, Diagnostics & Multi-Disk Shared Store:**
   - Fix real user bug report on `1.0.13` (Arch Linux + `pre-commit` `end-of-file-fixer`/`trailing-whitespace` breaking `.vibe-slot.toml` SHA-256 digests on committed `vibevm/vibedeps/`):
     - Write `vibevm/vibedeps/.gitattributes` (`* -text`) and `vibevm/vibedeps/.editorconfig` (`trim_trailing_whitespace = false`, `insert_final_newline = false`) at the `vibedeps/` root boundary (mirroring `build_ignore.rs`).
     - Upgrade `PROP-072` digest mismatch diagnostics in `declared_read.rs` / `slot_verify.rs` (exact failing path + heuristic detection of EOF `\n`, CRLF↔LF, trailing-whitespace drift + actionable `vibe reinstall` & `.pre-commit-config.yaml` exclude guidance).
   - Multi-disk immutable content-addressed store `<library_path>/store/vibedeps/<group>.<name>/<version>/<spec_format>-<hash8>/` integrated with existing `storage.toml` libraries (`st_dev`/volume matching), enabling zero-copy worktree materialization, optional gitignored `vibedeps/`, safe concurrency/pruning across parallel worktrees, and explicit trusted-root handling for `symlink` mode.

3. **Standalone Git Worktree Manager (`crates/vibe-wt` + `vwt` binary + `vibe wt` subcommand):**
   - Build-first from first principles (clean IP; follow-up `comparative-research` + `vibesdd-adopt` pass against `max-sixty/worktrunk` and competitors comes AFTER our v1 lands!).
   - **100% standalone pure-Git core** usable WITHOUT `vibevm` (`crates/vibe-wt` has ZERO dependency on `vibe-workspace`/`vibe-app`), plus a thin `vibevm` adapter in `vibe wt` (auto-wires `vibedeps` store, `storage.toml`, `vibe-llm`, `vibe reinstall`).
   - Core standalone capabilities: branch-centric `switch`/`list`/`remove`/`merge`/`init`/`df`/`gc`, `.bare/` + normal clones + multi-repo `--all`, stacked-branch custom base tracking, `.vwt.toml` + `.worktreeinclude` gitignored hydration (using the 5-mode linking engine), deterministic port offset / `COMPOSE_PROJECT_NAME` / `.env` templating, cross-shell `cd` integration without Windows `wt.exe` conflict, and `vwt init` / `vibe wt init` for external worktree creators (Orca setup hooks, `claude --worktree`, `git worktree add`).

## Explicitly Out of Scope for This Campaign
- Total EOF/trailing-whitespace normalization & version bump of all `vibepacks` to `1.0.15` + algorithmic publish hygiene gate (owner explicitly scheduled this as the final follow-on campaign after `vwt` + reflink).
- Reverse-engineering `max-sixty/worktrunk` source code prior to our v1 build (owner explicitly directed build-first, then comparative semantic review!).

## Cross-Platform Test Targets
- Local Linux `x86_64` (native XFS/btrfs/ext4 + loopback `ext4` fallback test)
- `ssh base` — Windows NT `10.0.26300.0` (`x86_64`, `rustc 1.93.1`)
- `ssh flash` — macOS `15.7.7` (`x86_64` Intel, APFS, `rustc 1.99.1`)
- `ssh wmac` — macOS `27.2.1` (`arm64` Apple Silicon, APFS, `rustc 1.100.1`)
