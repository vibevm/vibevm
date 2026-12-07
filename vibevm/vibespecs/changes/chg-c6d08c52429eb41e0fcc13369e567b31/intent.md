# Cross-OS Reflink, `vibedeps` CAS, Stealth Overrides, and Standalone `vwt`

Deliver four synergistic capabilities across Linux (XFS/ext4), Windows (NTFS/ReFS), and macOS (APFS Intel & ARM64):

1. **Cross-OS 5-Mode Linking Engine (`crates/vibe-reflink`):**
   - Provide `auto` (`reflink` -> `copy`), `reflink` (strict), `hardlink`, `copy`, and `symlink` (Unix symlink / Windows unprivileged NTFS directory junction) with zero new external crates.io dependencies (`rustix::fs::ioctl_ficlone` with zero `unsafe` on Linux; `libc::clonefile` on macOS; `FSCTL_DUPLICATE_EXTENTS_TO_FILE` + `FSCTL_SET_REPARSE_POINT` on Windows).
   - Enforce 3-tier linking config precedence (`CLI > per-worktree > per-project > per-user-global`), capability probing per volume pair, Linux `EPERM` fallback, `mtime` preservation, symlink-escape guards, and vanished-source tolerance.

2. **`vibedeps` Root Hygiene, Smart `PROP-072` Diagnostics & Multi-Disk CAS Store:**
   - Emit deterministic `vibevm/vibedeps/{.gitattributes, .editorconfig, .gitignore}` during `vibe install` (preserved across `vibe clean` when committed) so formatters and `pre-commit` hooks never silently corrupt `.vibe-slot.toml` SHA-256 hashes.
   - Upgrade `PROP-072` digest mismatch diagnostics in `declared_read.rs` / `slot_verify.rs` to print the exact failing relative filename, whitespace/CRLF drift heuristic root cause, and actionable `vibe reinstall` + `.pre-commit-config.yaml` fix.
   - Extract `storage.toml` (`StorageConfig`/`Library`/`LibraryMarker`) from `vibe-app` to `vibe-core::storage` and add a per-disk immutable `vibedeps` CAS store (`<library_path>/store/vibedeps/<group>.<name>/<version>/<cas_key>/`) with same-volume auto-selection, opt-in gitignored mode (`vibe init --no-commit-deps`), and explicit opt-in `symlink` mode with narrow trusted-boundary policy in `vibe-safefs`.

3. **Stealth Out-of-Repo Mode (`project-overrides`) + All-6-Agent Delivery (`PROP-076`) + Cache-Stable Prefix Hydration:**
   - Extend `vibe user override init --stealth [--root <dir>]` (`PROP-074`) so ANY Git repository (including `.bare/` + worktrees) can bind an out-of-repo override without any `vibe.toml`, `vibe.lock`, `vibedeps/`, or `<vibevm>` block in the repository.
   - Support all 6 agents (`Claude Code`, `Codex`, `Qwen`, `OpenCode`, `Pi`, `Hermes` + `Gemini`) via zero-trace launch delivery (`vibe wt exec` / `PROP-076`) and `<git-common-dir>/info/exclude` untracked local fallback redirects (never modifying tracked `AGENTS.md`).
   - Hydrate fresh, byte-identical cache-stable `SYSTEM.md` / `SYSTEM.meta.json` / `AGENT-LANE.md` / `boot/local/*` prefix files into fresh worktrees during `vibe wt init`.

4. **Standalone Pure-Git Worktree Manager (`crates/vibe-wt`, `[[bin]] vwt`) + `vibe wt` Adapter:**
   - Zero dependency on `vibe-workspace`/`vibe-app`/`vibe-install`/`vibe-llm`; usable on any Git repo without VibeVM and free of Windows `wt.exe` collisions.
   - Cross-checked feature-by-feature against `campaigns/vwt-reflink-vibedeps-2026-12/WORKTRUNK-REFERENCE.md` (`max-sixty/worktrunk` `v0.83.0`): raw-path `VWT_DIRECTIVE_CD_FILE` (zero `eval`), hardened `shell-init` (`bash`/`zsh`/`fish`/`pwsh` simple function), `.bare/` auto-layout, 6-tier branch integration ladder, compile-time TOCTOU-safe `ApprovedHookPlan` + `approvals.toml`, 6 unconditional removal safety gates + trash staging + single-drain `_drain-trash`, safe local `merge` with CAS `update-ref` + `read-tree -m -u` rollback, `.worktreeinclude` 3-pass overlap, locked monotonic `VWT_SLOT` allocator (`<common>/vwt/state.toml`), `vwt init`/`switch`/`list --all`/`remove`/`prune`/`merge`/`df`/`for-each`/`shell-init`/`approvals`, and `commands.jsonl` audit log.
   - Thin `vibe wt` CLI adapter in `vibe-cli` wiring `vibe-wt` to Pillars 2 and 3.
