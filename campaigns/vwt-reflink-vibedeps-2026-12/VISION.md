# Phase 0 Vision — Unified Worktree, CoW Linking, `vibedeps` CAS, Stealth Overrides & Cache-Stable Prefix Runtime

**Campaign:** `vwt-reflink-vibedeps-2026-12`
**Date:** 2026-12-07
**Baseline SHA:** `b63012295` (`main`)
**Stage:** Phase 0 Vision (Process Neon — Owner Alignment before updating `CONTRACT.md` & Mode 2 Decompose)

---

## 1. The Unified Problem Statement

Four real-world developer & parallel-agent workflows are actually **one single system problem**:

1. **Cold & redundant worktrees (Orca / `.bare` / `claude --worktree`):** Creating parallel worktrees duplicates gigabytes of `target/`, `node_modules/`, `.venv`, `vibevm/vibedeps/`, loses `.env` & `.vibe/settings.local.toml`, collides on TCP ports/databases, AND starts **without the gitignored cache-stable system-prompt prefix** (`SYSTEM.md`, `SYSTEM.meta.json`, `AGENT-LANE.md`, `boot/local/*` — `PROP-076`), forcing slow 145k-token cold reads and destroying cross-worktree LLM prompt-cache hits.
2. **Pre-commit / IDE / CRLF destruction of committed `vibevm/vibedeps/`:** Standard formatters (`end-of-file-fixer`, `trailing-whitespace`, Windows `autocrlf`) mutate files under `vibevm/vibedeps/`, breaking `.vibe-slot.toml` SHA-256 checks (`PROP-072`) with an unhelpful error message.
3. **Stealth / out-of-repo usage on public GitHub & team repos:** Developers working in external/public repos want **zero `vibevm` footprint committed to git** (no `vibe.toml`, no `vibe.lock`, no `vibedeps/`, no `<vibevm>` block in tracked `AGENTS.md`/`CLAUDE.md`) — working across **all 6 supported agents (`Claude Code`, `Codex`, `Qwen`, `OpenCode`, `Pi`, `Hermes`)** and shared across all worktrees of a `.bare/` repo.
4. **Standalone Git worktree management (`vwt`) without vendor/IP baggage:** Developers need a fast, Windows-friendly (no `wt.exe` conflict!), cross-OS Git worktree manager usable **even without `vibevm`** — built first from first principles (clean IP), with CoW reflinks & configurable linking strategies as first-class primitives, followed by a disciplined post-v1 `comparative-research` + `vibesdd-adopt` semantic cross-pollination pass against `max-sixty/worktrunk` and competitors (`wtp`, `gwq`, `workmux`, `gtr`).

---

## 2. The Zero-Duplication Architecture (Four Orthogonal Pillars)

Every concept has **exactly ONE owner** in the architecture:

```text
┌─────────────────────────────────────────────────────────────────────────┐
│                    User / Orca Setup Hook / Agent CLI                   │
│       standalone `vwt ...`           OR           `vibe wt ...`         │
└──────────────────┬───────────────────────────────────────┬──────────────┘
                   │                                       │
        ┌──────────▼──────────┐                 ┌──────────▼──────────┐
        │   PILLAR 4: vwt     │                 │  vibe wt adapter    │
        │  crates/vibe-wt     │                 │  (crates/vibe-cli)  │
        │  (0 vibevm deps!)   │                 │  glues Pillars 2+3  │
        │  - 8 Git commands   │                 └────┬───────────┬────┘
        │  - .vwt.toml +      │                      │           │
        │    .worktreeinclude │         ┌────────────▼───┐  ┌────▼──────────────┐
        │  - monotonic slots  │         │ PILLAR 2:      │  │ PILLAR 3:         │
        │    & port offsets   │         │ vibedeps CAS & │  │ Stealth Overrides │
        │  - shell-init       │         │ Hygiene        │  │ (PROP-074) +      │
        └──────────┬──────────┘         │ - storage.toml │  │ All-6-Agent       │
                   │                    │   in vibe-core │  │ Prefix Hydration  │
                   │                    │ - per-disk CAS │  │ (PROP-076)        │
                   │                    │ - opt-in link  │  │ - no vibe.toml in │
                   │                    │ - .gitattrib / │  │   target repo     │
                   │                    │   .editorcfg   │  │ - .bare/info/excl │
                   │                    │ - smart P-072  │  │ - SYSTEM.md /     │
                   │                    └───────┬────────┘  │   AGENT-LANE.md   │
                   │                            │           │   reflink/copy!   │
                   └─────────────┬──────────────┘           └───────────────────┘
                                 │
                   ┌─────────────▼─────────────┐
                   │  PILLAR 1: vibe-reflink   │
                   │  (0 new crates.io deps!)  │
                   │  - 5 modes: auto/reflink/ │
                   │    hardlink/copy/symlink  │
                   │  - Linux rustix FICLONE   │
                   │  - macOS APFS clonefile   │
                   │  - Win ReFS + Junctions   │
                   │  - 3-tier config ladder   │
                   └───────────────────────────┘
```

### Pillar 1 — `crates/vibe-reflink` (Cross-OS Linking & CoW Engine)
- **Zero new external crates.io dependencies** (`rustix 1.1.4` safe `ioctl_ficlone` → **0 `unsafe` on Linux**; `libc::clonefile` on macOS APFS; `windows-sys` ReFS `FSCTL_DUPLICATE_EXTENTS_TO_FILE` + unprivileged NTFS directory junctions).
- **5 explicit strategies (`LinkMode`):** `auto` (`reflink` → `copy`), `reflink` (strict), `hardlink` (explicit opt-in), `copy`, `symlink` (Unix symlink / Windows unprivileged junction — ideal for `--yolo` mode!).
- **3-tier configuration precedence:** `CLI (--link-mode) > per-worktree > per-project > per-user-global`.
- **Cross-OS verification:** local Linux XFS (`/data`), distinct XFS disk (`/fast`, `EXDEV`), native `ext4` (`/home/olegchir`, `EOPNOTSUPP`), `tmpfs`, plus Windows (`base`), macOS Intel APFS (`flash`), macOS ARM64 APFS (`wmac`).

### Pillar 2 — `vibedeps` Hygiene, Smart `PROP-072` Diagnostics & Per-Disk CAS Store
- **`storage.toml` in `vibe-core`:** extracts multi-disk `StorageConfig`/`Library`/`LibraryMarker` cleanly out of `vibe-app` (re-exported by `vibe-app`, zero cycle!).
- **Per-disk immutable CAS store:** `<library_path>/store/vibedeps/<group>.<name>/<version>/<cas_key>/`, where `cas_key` hashes `(source_hash, spec_format, converter_recipe, overlay_hash)` under `.vibe-store.lock`. Auto-selects the `storage.toml` library on the same filesystem (`same_volume`) for instant zero-copy `reflink`; mutable `in-place` git slots stay local.
- **Opt-in `symlink` mode for `vibevm/vibedeps/` (Owner A1):**
  - Default stays 100% strict `no-follow` (`PROP-056`/`PROP-072`).
  - When `LinkMode::Symlink` is explicitly selected: `vibe install` emits per-slot links `vibevm/vibedeps/<pkg>/<ver> -> <trusted_store>/.../<cas_key>/` (safe per-worktree `prune` & `clean`!), AND if a user manually symlinks the whole `vibevm/vibedeps` root to a trusted store, `prune_stale_slots` is disabled and `vibe clean` unlinks only the root link. `vibe-safefs` traverses ONLY the explicitly trusted boundary while keeping strict `no-follow` inside every slot!
- **User bug report fixed completely:**
  - `vibe install` deterministically maintains `vibevm/vibedeps/{.gitattributes, .editorconfig, .gitignore}` (`* -text`, `trim_trailing_whitespace = false`, `insert_final_newline = false`, `**/target/`, `**/node_modules/`). `vibe clean` preserves tracked dotfiles when `vibedeps/` is committed.
  - `declared_read.rs` & `slot_verify.rs` report the exact failing relative path + detect EOF `\n\n→\n` / CRLF / trailing-whitespace drift with actionable `vibe reinstall` + `.pre-commit-config.yaml` exclude guidance.
  - Committed `vibedeps/` remains default (`PROP-009`); `vibe init --no-commit-deps` / `[install] gitignore_deps = true` is a clean opt-in.

### Pillar 3 — Stealth / Out-of-Repo Mode (`project-overrides`) + All-6-Agent Delivery + Cache-Stable Prefix Hydration
**Zero product duplication:** we do NOT invent a second "out-of-repo project" concept. We evolve existing `vibe user override` (`PROP-074`) + existing `PROP-076` cache-stable prefix delivery!

1. **Out-of-repo stealth `project-overrides` (no `vibe.toml` required in target repo!):**
   - `vibe user override init --alias <name> [--stealth] [--root <custom_dir>]` binds **any** Git repository (by canonical `git rev-parse --git-common-dir`, automatically shared across `.bare/` and ALL worktrees!) even when the repository has **no `vibe.toml`**!
   - All vibe state (`vibe.toml`, `vibe.lock`, `vibedeps/`, `vibespecs/`, `WAL`, `STATIC`, `INDEX`, `SYSTEM.md`, `AGENT-LANE.md`) lives completely outside the repo (default `~/.vibe/project-overrides/<id>/`, or user-specified external dir such as `../.local/vibe` beside `.bare/`).
2. **All-6-Agent Delivery (`Claude Code`, `Codex`, `Qwen`, `OpenCode`, `Pi`, `Hermes` — plus `Gemini`):**
   - **Tier A — Launch-Tier (ZERO files in target repo, works across ALL 6 agents!):**
     - `vibe wt exec <agent> -- ...` / `vibe wt switch -c <branch> -x <agent>` / `vibe agent launch` resolves either the repo's `vibe.toml` OR its bound stealth `project-override` (via `git common-dir`) and delivers the cache-stable prefix (`SYSTEM.md` / `AGENT-LANE.md`) directly through each harness's **native `PROP-076` file carrier**:
       - **Claude Code:** `--append-system-prompt-file`
       - **Codex:** native instructions-file carrier
       - **Qwen Code:** `QWEN_SYSTEM_IDENTITY_MD`
       - **OpenCode:** `OPENCODE_CONFIG_CONTENT` (`{{file:...}}` + `--standalone`)
       - **Pi:** `--append-system-prompt`
       - **Hermes:** native carrier (with explicit read-tier fallback until Hermes launch parity lands per `PROP-076#SYS-HERMES-PI-NATIVE`)
   - **Tier B — Read-Tier Local Fallback (when launching agents manually without `vibe`, hidden in `<git-common-dir>/info/exclude`):**
     - Writes tiny untracked redirect pointers into native local override files **without ever touching tracked repo files**, and automatically adds every written filename to `<git-common-dir>/info/exclude` (`.bare/info/exclude` hides them across ALL worktrees at once without touching `.gitignore`!):
       - **Claude Code:** `CLAUDE.local.md` (always safe, official local override)
       - **Codex (and `AGENTS.md`-override readers):** `AGENTS.override.md` (always safe, official local override)
       - **Qwen / OpenCode / Pi / Hermes / Gemini (when no dedicated `.local` filename exists):** emit untracked `AGENTS.md` / `QWEN.md` / `GEMINI.md` **ONLY if that filename is NOT tracked in git** (if already tracked by the upstream repo, NEVER modify it — surface an actionable note that Tier A launch-tier `vibe wt exec <agent>` or global user instructions handles it cleanly without dirtying git!).
3. **Cache-Stable Prefix Hydration Across Worktrees (`PROP-076` + `PROP-074`):**
   - Because `vibevm/vibespecs/boot/{SYSTEM.md, SYSTEM.meta.json, AGENT-LANE.md}` and `vibevm/vibespecs/boot/local/*` are gitignored (`PROP-076#SYS-ARTIFACTS-NOT-TRACKED`), a fresh worktree normally starts cold!
   - `vibe wt init` checks the source worktree (or bound stealth `project-override`) for fresh cache-stable prefix artifacts whose recorded `SYSTEM.meta.json` digests match the new worktree's lockfile/boot inputs:
     - **Fresh match → instant reflink/copy** of `SYSTEM.md`, `SYSTEM.meta.json`, `AGENT-LANE.md`, and `boot/local/*` (byte-for-byte identical → **immediate LLM prompt-cache hit across all parallel worktrees!**).
     - **Stale / branch changed specs → rebuilds cleanly** via `vibe-workspace::system_prompt` (or prints concise stale notice in `--no-rebuild` mode) so a worktree NEVER silently receives a stale prefix!

### Pillar 4 — Standalone Git Worktree Manager (`crates/vibe-wt` + `vwt` + `vibe wt`)
- **Zero `vibevm` dependency in `crates/vibe-wt`** (`lib` + `[[bin]] vwt`, shippable independently via `TOOLS.json` / standalone release asset without breaking `DISTRIBUTIONS.json <= 1.0.15`).
- **8 standalone v1 commands:** `init`, `switch` (`--base` stacked branches + `-x` exec), `list` (`--all` multi-repo), `remove` (Windows lock-safe pre-flight trash rename), `prune`, `merge`, `df`, `shell-init <bash|zsh|fish|pwsh>` (`VWT_DIRECTIVE_FILE`, PowerShell `-LiteralPath`, no `wt.exe` collision!).
- **`.vwt.toml` + `.worktreeinclude` + 3-tier linking config + locked monotonic slot allocator** (`<git-common-dir>/vwt/state.toml` → `VWT_SLOT`, `VWT_PORT_OFFSET`, `COMPOSE_PROJECT_NAME`, `.env.vwt`).
- **One-line Orca integration:** Orca worktree setup hook runs `vibe wt init` (or `vwt init` in pure-Git repos) — and in a single call hydrates:
  1. Monotonic port slot & `.env.vwt`
  2. `.worktreeinclude` + `.vwt.toml` caches (`target/`, `node_modules/`, `.venv`, `.env`) via configured `LinkMode`
  3. `vibevm/vibedeps/` from per-disk CAS store (`storage.toml`) + `.vibe/settings.local.toml`
  4. Byte-identical cache-stable prefix (`SYSTEM.md`, `SYSTEM.meta.json`, `AGENT-LANE.md`, `boot/local/*`)
  5. Stealth `project-override` local entrypoints (if bound) hidden in `<git-common-dir>/info/exclude`!

---

## 3. Recommended Phased Execution Roadmap (Zero Mega-Campaign Bloat)

To keep every commit atomic, every entry ≤ 500 lines, and every cross-platform test fast and debuggable, execute this Vision as **4 crisp, sequential milestones** (all verifiable end-to-end as each milestone lands):

| Milestone | Scope | Shipped Standalone Value |
|---|---|---|
| **M1 — `vibe-reflink` + `storage.toml` in `vibe-core`** | Cross-OS 5-mode linking engine (`FICLONE`/`clonefile`/ReFS/junctions) + `storage.toml` extracted to `vibe-core` | Tested live on Linux XFS + `ext4` + `base` + `flash` + `wmac` |
| **M2 — `vibedeps` Hygiene, Smart `PROP-072`, Per-Disk CAS & Opt-In `symlink`** | `.gitattributes`/`.editorconfig`/`.gitignore`, smart whitespace/CRLF `PROP-072` errors, per-disk CAS store, opt-in gitignored & trusted `symlink` modes | Immediately closes the Arch Linux `pre-commit` bug report + enables zero-copy multi-disk `vibedeps` |
| **M3 — Standalone `crates/vibe-wt` (`vwt`) + `vibe wt` Core + Cache-Stable Prefix Hydration** | Pure-Git `vwt` (8 commands, `.vwt.toml`, `.worktreeinclude`, monotonic slots, `shell-init`) + `vibe wt init` hydrating `vibedeps`, `.vibe/settings.local.toml`, AND byte-identical `SYSTEM.md`/`AGENT-LANE.md`/`boot/local/*` | Full Orca `vibe wt init` + standalone `vwt` usable without `vibevm`, live-verified on all 4 OSes |
| **M4 — Stealth `project-overrides` (No `vibe.toml`) & All-6-Agent Delivery** | `vibe user override init --stealth` (zero repo `vibe.toml` required, optional external root beside `.bare`), `<git-common-dir>/info/exclude` automation, Tier A launch delivery (`vibe wt exec` via `PROP-076` carriers for Claude/Codex/Qwen/OpenCode/Pi/Hermes) + Tier B safe untracked local redirects | Zero-footprint stealth mode for public GitHub & team repos across all 6 agents |

**Follow-On Campaigns (Explicitly Separate After M1–M4):**
- **Follow-On A (`vwt v1.1`):** Run `comparative-research` + `vibesdd-adopt` against `max-sixty/worktrunk` (+ `wtp`/`gwq`/`workmux`/`gtr`) to extract the best semantic deltas (no code copied!) and add optional `vibe-llm` commit messages, PR checkout, etc.
- **Follow-On B (`package-hygiene-1.0.15`):** Algorithmic publish/check gate for EOF `\n` / LF / zero trailing whitespace + normalize and bump all `vibepacks` to `1.0.15`.
