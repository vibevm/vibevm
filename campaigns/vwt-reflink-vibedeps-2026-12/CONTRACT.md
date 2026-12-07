# Frozen Product & Architectural Contract — `vwt-reflink-vibedeps-2026-12`

**Status:** Frozen for Mode 2 Decomposition (Owner Decisions A1–A4 + Phase 0 Vision + Worktrunk `v0.83.0` Reverse-Spec Reference incorporated)
**Baseline SHA:** `b63012295` (`main`)
**Reference Spec:** [`WORKTRUNK-REFERENCE.md`](WORKTRUNK-REFERENCE.md) (`max-sixty/worktrunk` `v0.83.0` / `5534d0f2` — mandatory consultation for every `vwt` feature!)
**VibeSDD Journal:** `/home/olegchir/temp/VIBESDD.md`

---

## 1. Unified 4-Pillar Architecture

### Pillar 1 — `crates/vibe-reflink` (Cross-OS CoW Reflink, Hardlink, Junction & Volume Engine)
- Pure-Rust crate (`#![deny(unsafe_code)]`, `conform`-gated, **ZERO new crates.io dependencies** — uses already-locked `rustix 1.1.4`, `libc 0.2.191`, `windows-sys 0.61.2`, `winapi-util 0.1.11`, `walkdir`).
- **Linux:** `rustix::fs::ioctl_ficlone` (**0 `unsafe` blocks on Linux!**) + `MetadataExt::dev()` for `st_dev`. Fallback on `EOPNOTSUPP`/`ENOTSUP`/`EXDEV`/`EINVAL`/`ENOSYS`/`EPERM` (Worktrunk `#4433` Linux `EPERM` lesson!). Preserves mode + `mtime` (`#4248`).
- **macOS (`flash` Intel + `wmac` ARM64):** narrow `#[spec(deviates)]` wrapper over `libc::clonefile(..., CLONE_NOFOLLOW)` (supports both per-file and whole-directory APFS O(1) CoW clone!) + `MetadataExt::dev()`. Fallback on `ENOTSUP`/`EXDEV`/`EINVAL`/`ENOSYS`.
- **Windows (`base`):** narrow `#[spec(deviates)]` wrappers over `FSCTL_DUPLICATE_EXTENTS_TO_FILE` (ReFS / Dev Drive with `FILE_SUPPORTS_BLOCK_REFCOUNTING` fast-check, cluster-aligned chunks), unprivileged NTFS Directory Junctions (`FSCTL_SET_REPARSE_POINT` `IO_REPARSE_TAG_MOUNT_POINT = 0xA000_0003`, consolidated from `vibe-app/src/paths/link.rs`), and `winapi_util` `volume_serial_number()` / `GetVolumePathNameW`.
- **5 Explicit `LinkMode` Strategies:**
  - `auto` (default): `reflink` → `copy` (never silent writable hardlink on ext4/NTFS!).
  - `reflink`: strict CoW reflink (fails with explicit `ReflinkUnsupported` / `CrossVolume` error if FS doesn't support CoW).
  - `hardlink`: same-volume hardlink (explicit opt-in; read-only `0444`/`0555` store protection on Unix; safe fallback or explicit error cross-volume).
  - `copy`: full byte copy (atomic sibling temp + `persist_noclobber` / `mtime` preservation).
  - `symlink`: Unix symlink / Windows unprivileged NTFS directory junction (for directories) or file symlink/copy fallback on Windows without `SeCreateSymbolicLinkPrivilege`.
- **Tree Copy Hardening (informed by `WORKTRUNK-REFERENCE.md` §1.7 & §2.6):**
  - Capability probe cached per `(src_vol, dst_vol)` pair.
  - Uses `symlink_metadata()` (not `exists()`), preserves symlinks verbatim, enforces `ensure_path_within_root` (no symlink-escape write outside target root), tolerates vanished `NotFound` sources during live builds (returning `skipped: usize`), restores Unix directory permissions *after* populating read-only dirs, and returns structured accounting (`files`, `bytes`, `reflinked_files`, `copied_files`, `symlinked_entries`, `skipped`).

### Pillar 2 — `vibedeps` Hygiene, Smart `PROP-072` Diagnostics & Multi-Disk CAS Store
- **`storage.toml` Extraction (`vibe-core::storage`):**
  - Move `StorageConfig`, `Library`, `LibraryMarker`, `DEFAULT_LIBRARY`, `INSTALL_ROOT_LIBRARY`, `LIBRARY_MARKER` into `crates/vibe-core/src/storage.rs` (re-exported by `vibe-app` with zero breaking API change) so `vibe-workspace`, `vibe-install`, `vibe-app`, and `vibe-cli` share multi-disk library definitions with **zero crate cycle**.
- **Per-Disk Immutable `vibedeps` CAS Store:**
  - Path inside any `storage.toml` library: `<library_path>/store/vibedeps/<group>.<name>/<version>/<cas_key>/`.
  - `cas_key` = truncated SHA-256 (16 hex chars) of `(source_hash, spec_format, converter_recipe, overlay_hash)`.
  - Auto-selects the registered `storage.toml` library on the **same filesystem** (`same_volume`) as the target workspace for instant zero-copy `reflink`; falls back cleanly to `default` store when no library exists on that disk.
  - Populated lazily under exclusive `<library>/store/vibedeps/.vibe-store.lock` via atomic staging + rename. Mutable `in-place` git slots are NEVER placed in the shared CAS.
- **3-Tier Linking Config Precedence (`CLI > per-worktree > per-project > per-user-global`):**
  - User-global (`~/.vibe/config.toml` `[linking] mode`, `[install] gitignore_deps`), Project (`vibe.toml` / `.vibe/settings.toml`), Worktree-local (`.vibe/settings.local.toml`), CLI (`--link-mode <mode>`). All fields optional (`skip_serializing_if`, `1.0.15`-compatible).
- **Explicit Opt-In `symlink` Mode for `vibevm/vibedeps/` (Owner A1):**
  - Default stays 100% strict `no-follow` (`PROP-056` / `PROP-072`).
  - When `LinkMode::Symlink` is explicitly configured:
    1. Per-slot directory symlink/junction `vibevm/vibedeps/<group>.<name>/<version> -> <trusted_store>/.../<cas_key>/` so `prune_stale_slots` and `vibe clean` only unlink the local link.
    2. Whole-root symlinked `vibevm/vibedeps`: detected cleanly; `prune_stale_slots` becomes a safe no-op and `vibe clean` removes only the symlink.
    3. `vibe-safefs` & `declared_read.rs` gain opt-in `TrustedVibedepsPolicy` (off by default): allows traversing ONLY the explicitly configured trusted `vibedeps` boundary whose canonical target sits inside a configured trusted store / `storage.toml` library root, while preserving strict `open_dir_nofollow` on EVERY file & subdir inside the slot!
- **`vibedeps` Root Hygiene Dotfiles & Smart `PROP-072` Diagnostics:**
  - `vibe install` deterministically writes three managed dotfiles at `vibevm/vibedeps/` root (NEVER inside version slots!):
    - `vibevm/vibedeps/.gitattributes` (`* -text`)
    - `vibevm/vibedeps/.editorconfig` (`root = false`, `[*]`, `trim_trailing_whitespace = false`, `insert_final_newline = false`)
    - `vibevm/vibedeps/.gitignore` (`**/target/`, `**/node_modules/` — preserving `build_ignore.rs`)
  - `vibe clean` preserves tracked hygiene dotfiles when `vibedeps/` is committed.
  - `declared_read.rs` & `slot_verify.rs` upgrade digest mismatch diagnostics: exact failing relative filename + whitespace/EOL drift heuristics (`\n\n→\n`, `CRLF↔LF`, trailing spaces/tabs) + actionable `vibe reinstall` and `.pre-commit-config.yaml` exclude hint.
  - `vibe init --no-commit-deps` (or `[install] gitignore_deps = true`) adds `/vibevm/vibedeps/` to `.gitignore`.

### Pillar 3 — Stealth / Out-of-Repo Mode (`project-overrides`) + All-6-Agent Delivery (`PROP-076`) + Cache-Stable Prefix Hydration
- **Stealth Binding Without Target `vibe.toml` (`PROP-074` evolution):**
  - `vibe user override init --stealth [--root <dir>] [--name <label>]` creates/binds `~/.vibe/project-overrides/<32-hex-id>/` to ANY Git repo (normal clone OR `.bare/` + worktrees) even when the target repo contains **zero** `vibe.toml`, `vibe.lock`, `vibedeps/`, or `<vibevm>` markers!
  - Keyed on canonical `git rev-parse --git-common-dir` (already `PROP-074`'s binding key → shared automatically across `.bare/` and ALL linked worktrees!).
  - Adds optional `stealth = true` flag in `override-bindings.toml` (schema 2 backwards-compatible).
- **All-6-Agent Delivery (`Claude Code`, `Codex`, `Qwen`, `OpenCode`, `Pi`, `Hermes` + `Gemini`):**
  - **Tier A — Zero-Trace Launch Delivery (`vibe wt exec <agent> -- [args...]` & `vibe wt switch -c <branch> -x <agent>`):**
    - Resolves project context (in-repo `vibe.toml` OR stealth `project-overrides/<id>`).
    - Delivers `SYSTEM.md` / `AGENT-LANE.md` directly from the project/override boot directory via `PROP-076` native per-launch carriers (`claude --append-system-prompt-file`, `codex -c model_instructions_file=...`, `QWEN_SYSTEM_IDENTITY_MD`, `OPENCODE_CONFIG_CONTENT` + `--standalone`, `pi --append-system-prompt`, `hermes` via local/env carrier, `gemini`) — **ZERO files created inside the target repo!**
  - **Tier B — Safe Local-Fallback Redirects (`vibe user override materialize-local` / `--local-redirects`):**
    - Hidden strictly via `<git-common-dir>/info/exclude` (never touches tracked `.gitignore`!).
    - Writes native untracked local files (`CLAUDE.local.md`, `AGENTS.override.md`), and ONLY writes `AGENTS.md` / `QWEN.md` / `GEMINI.md` if `git ls-files --error-unmatch` confirms the file is **NOT** tracked in Git (never dirties a tracked `AGENTS.md`!).
- **Cache-Stable Prefix Hydration (`vibe wt init` / `vibe wt switch`):**
  - `vibe wt init` checks freshness of `vibevm/vibespecs/boot/{SYSTEM.md, SYSTEM.meta.json, AGENT-LANE.md, local/*}` in source worktree (or override dir): if fresh (`source_digest` matches), reflinks/copies **byte-identical** prefix files into the target worktree (sharing LLM prompt-cache hits across parallel worktrees immediately!); if stale/missing, emits/rebuilds cleanly.

### Pillar 4 — Standalone Git Worktree Manager `crates/vibe-wt` (`lib` + `[[bin]] vwt`) + `vibe wt` Adapter
*(Every feature explicitly cross-checked against [`WORKTRUNK-REFERENCE.md`](WORKTRUNK-REFERENCE.md)!)*
- **Zero `vibevm` workspace/install/app/llm dependency in `crates/vibe-wt`:** depends ONLY on `vibe-reflink` + lightweight std/CLI crates (`clap`, `serde`, `serde_json`, `toml`, `thiserror`, `glob`, `walkdir`, `dirs`, `tempfile`, `specmark`). Compiles & ships standalone as `vwt` (zero Windows `wt.exe` conflict, zero `DISTRIBUTIONS.json <= 1.0.15` break).
- **Mandatory Worktrunk-Informed Safety & Ergonomic Invariants:**
  1. **Raw-path CD Directive (`VWT_DIRECTIVE_CD_FILE`)**: zero `eval`, zero exec-file, direct `-x`/`--execute` spawn with TTY + scrubbed `INHERITED_GIT_PATH_VARS`, `withdraw_missing_cd_target()`, `SymlinkMapping` (`$PWD`), `VWT_SHELL_CWD` subdir preservation.
  2. **Hardened `shell-init <bash|zsh|fish|pwsh> [--cmd <name>]`**: `builtin cd -- ...` (bash/zsh/fish); PowerShell **simple function only** (no `[CmdletBinding()]`), `Set-Location -LiteralPath`, `$?` check, `$global:LASTEXITCODE`, never `return $exitCode`.
  3. **Git Plumbing Hardening**: canonical `--git-common-dir` anchor, `core.bare` detection (never `--is-bare-repository`), hidden `.bare/` auto-layout (`../{branch_sanitized}`), `canonicalize_with_parents` stripping Windows `\\?\` `VerbatimDisk`, `--end-of-options` on all user refs, `-c branch.autoSetupMerge=simple`, `-c core.longpaths=true` on Windows, safe `--clobber` (`<path>.bak.<timestamp>`), `--path` overlap refusal, no destructive rollback on failed `git worktree add`.
  4. **6-Tier Branch Integration Ladder**: `SameCommit` → `Ancestor` → `NoAddedChanges` → `TreesMatch` → `MergeAddsNothing` (`git merge-tree --write-tree`) → `PatchIdMatch` (`git patch-id --verbatim`, 500-commit cap) with `GIT_OBJECT_DIRECTORY` / `GIT_ALTERNATE_OBJECT_DIRECTORIES` read-only observation redirection.
  5. **Compile-Time TOCTOU-Safe `ApprovedHookPlan`**: repo hooks in `.vwt.toml` require raw-template approval stored in separate `approvals.toml` (refusing `*` wildcard writes, fail-closed on non-TTY, `--yes` ephemeral), frozen once at command gate before any git mutation.
  6. **6 Unconditional Removal Safety Gates + Trash Drain**: ownership backlink, locked on disk, main worktree guard, nested worktree guard, default-branch guard, dirty `refs/vwt-backup/<branch>` safety commit even under `--force`; stop `fsmonitor--daemon` before rename (Windows lock safety!); stage rename into `<common>/vwt/trash/<reg_id>-<epoch>`, unlink single `<common>/worktrees/<id>` (never repo-wide `git worktree prune`), serialize deletion via `<common>/vwt/trash.lock` (`_drain-trash`), leave empty placeholder + delayed `rmdir` when removing current worktree.
  7. **Safe Local `vwt merge`**: pre-flight op/unmerged/stale-target checks, optional `--rebase` (`--no-update-refs`) / `--squash` (with `refs/vwt-backup/<branch>` safety commit, NO LLM bloat), CAS `update-ref` + `git -c submodule.recurse=false read-tree -m -u <old> <new>` + CAS rollback on sync failure, preserve worktree under all 6 safety conditions.
  8. **Unique `vwt` Differentiators**: 5-mode linking engine (`vibe-reflink`) + `.worktreeinclude` 3-pass overlap + per-rule `.vwt.toml` modes + locked monotonic slot allocator (`<common>/vwt/state.toml` → `VWT_SLOT`, `VWT_PORT_OFFSET`, `COMPOSE_PROJECT_NAME`, `.env.vwt`) + `vwt init` (Orca/external worktree ready!) + `vwt list --all` + `vwt df` + `vwt for-each` + always-on `<common>/vwt/logs/commands.jsonl` (1 MiB auto-rotate).
- **Thin `vibe wt` Adapter (`crates/vibe-cli`):**
  - Exposes `vibe wt <init|switch|list|remove|prune|merge|df|shell-init|for-each|approvals|exec>` connecting Pillars 2 & 3 (`vibedeps` CAS hydration, `.vibe/settings.local.toml`, cache-stable `SYSTEM.md`/`AGENT-LANE.md`/`boot/local/*` hydration, and stealth `project-overrides` + all-6-agent `exec`).

---

## 2. Discipline & Compatibility Invariants
1. **Zero `.unwrap()` / `.expect()`** in non-test `src/` of all `gated` crates (`vibe-reflink`, `vibe-wt`, `vibe-core`, `vibe-safefs`, `vibe-workspace`, `vibe-install`, `vibe-app`, `vibe-cli`).
2. **600-line cap** on every `src/*.rs` file; `gated_pub_doctest` compiled examples on every new `pub` item in `vibe-core`, `vibe-safefs`, `vibe-app`, `vibe-reflink`, `vibe-wt`.
3. **`fs-guard` strict-zero** in `vibe-install` (0 raw `std::fs` calls).
4. **`mcp_inventory_tests` green:** classify `vibe wt` in `DISPOSITION_RULES`.
5. **100% `vibe 1.0.15` compatibility (next coordinated release target: `1.0.16`):** all new `config.toml` / `site-profile.toml` / `vibe.toml` / `override-bindings.toml` fields are optional (`skip_serializing_if`); `DISTRIBUTIONS.json` stays 3-variant closed enum. Because `1.0.15` is already released, the follow-on package EOF/whitespace normalization + publish hygiene gate + coordinated host/vibepacks version bump will target **`1.0.16`** synchronously.

---

## 3. Cross-Platform Live Verification Matrix (Final Gate)
1. **Local Linux (`x86_64`):**
   - `/data` (XFS `reflink=1`): real `FICLONE` CoW clone + extent sharing + mutation isolation.
   - `/data` ↔ `/fast` (distinct XFS `st_dev`): real `EXDEV` fallback + multi-disk `storage.toml` library auto-selection.
   - `/home/olegchir` (`ext4`): real `EOPNOTSUPP` → `copy` fallback (`auto`) & explicit `ReflinkUnsupported` (`reflink` strict).
   - Full `vibedeps` bug-report reproducer + opt-in `symlink` mode + stealth `project-overrides` (zero files in public git repo + all-6-agent launch args + `info/exclude` local fallback) + cache-stable `SYSTEM.md` hydration + `vwt` / `vibe wt` full lifecycle.
2. **`ssh base` (Windows NT 10.0.26300 `x86_64`):** native `vibe-reflink` + `vwt.exe` tests: unprivileged NTFS directory junction (`symlink` mode), NTFS `auto` → `copy` fallback, `hardlink`, ReFS compile/check, `vwt init`/`switch`/`list`/`remove` (lock-safe trash + `core.longpaths=true`), PowerShell `vwt shell-init pwsh`.
3. **`ssh flash` (macOS 15.7.7 Intel `x86_64`, APFS):** native APFS `clonefile(2)` CoW file & dir clone + mutation isolation + standalone `vwt` live E2E (`init`, `switch`, `list`, `merge`, `remove`, `shell-init zsh`).
4. **`ssh wmac` (macOS 27.2.1 ARM64 Apple Silicon, APFS):** native ARM64 APFS `clonefile(2)` CoW + standalone `vwt` live E2E.
