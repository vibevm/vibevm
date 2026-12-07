# Mode 1 Decision Sheet — `vwt-reflink-vibedeps-2026-12`

Before freezing `CONTRACT.md` and entering **Mode 2 (Decompose)**, please resolve these **4 architectural product forks**.

*(Already settled by observed codebase invariants:
- `crates/vibe-reflink` uses zero new crates.io dependencies (`rustix 1.1.4` safe `ioctl_ficlone` on Linux, `libc::clonefile` on macOS, `windows-sys` ReFS + unprivileged NTFS junction on Windows).
- `storage.toml` schema/reader moves to `vibe-core` (re-exported by `vibe-app`) to avoid the `vibe-app -> vibe-install -> vibe-workspace` cycle.
- Per-disk CAS key hashes `(source_hash, spec_format, converter_recipe, overlay_hash)` so worktrees with different `spec_format` or overlays never collide.
- `PROP-072` error diagnostics in `declared_read.rs` / `slot_verify.rs` report the exact failing filename and detect EOF `\n\n→\n` / CRLF / trailing-whitespace drift with actionable `vibe reinstall` + `pre-commit` hints.
- `vwt` uses locked monotonic slot allocation in `<git-common-dir>/vwt/state.toml` (not branch-name hashing), directive-file `VWT_DIRECTIVE_FILE` shell-init (no stdout pollution, PowerShell `-LiteralPath`), `-c core.longpaths=true` + pre-flight rename on Windows `remove`, and NEVER breaks `DISTRIBUTIONS.json <= 1.0.15`.)*

---

## Fork 1 — Symlink Mode Scope (`vwt` Generic Paths vs `vibevm/vibedeps/`)

Audit found (`T-01`): `vibe-safefs` (`PROP-056`) walks every component with `open_dir_nofollow`, `PROP-072` asserts `project.root.join(rel) == slot.path()`, and `prune_stale_slots` follows symlinks (which would delete slots used by sibling worktrees).

- **Option A `(Recommended)` — Full 5 modes (`auto | reflink | hardlink | copy | symlink`) in `vwt` for any Git paths (`.env`, `node_modules`, `target/`, `.venv`, etc.); for `vibevm/vibedeps/` use `auto [reflink->copy] | reflink | hardlink | copy` (real files/dirs, zero symlink-escape):**
  - Preserves 100% of `vibe-safefs` / `PROP-056` / `PROP-072` integrity & independent per-worktree `prune` for `vibedeps/`, while giving `--yolo` users full `symlink` (and Windows junction) support for heavy project caches (`target/`, `node_modules/`, `.venv/`) and custom `.vwt.toml` entries!
  - On XFS/btrfs/APFS/ReFS, `vibedeps` materializes from the per-disk CAS store in milliseconds via CoW `reflink` (`nlink == 1`, zero extra disk blocks).
- **Option B — Also allow explicit opt-in `symlink` mode for `vibevm/vibedeps/` itself (e.g. `vibedeps -> <shared_store>`):**
  - Requires relaxing `vibe-safefs` + `PROP-072` specifically for a config-authorized `vibedeps` root mount, disabling `prune_stale_slots` when `vibedeps` is symlinked, and accepting cross-worktree `spec_format` / `vibe.lock` sharing limits.

---

## Fork 2 — `vibevm/vibedeps/` Git Policy & Multi-Disk Store Discovery

- **Option A `(Recommended)` — Committed `vibedeps/` stays default (`PROP-009` zero-install bootability preserved), PLUS first-class opt-in `gitignored + hydrated` mode (`vibe init --no-commit-deps` / `[install] gitignore_deps = true` + `vibevm/vibedeps/{.gitattributes,.editorconfig,.gitignore}` managed on every `vibe install`) AND per-disk CAS store anchored to `storage.toml` libraries (`<library>/store/vibedeps/`):**
  - Existing repos & teammates without `vibe` keep working untouched.
  - Bare+worktree / pre-commit-heavy repos opt into gitignored `vibedeps/` + instant CoW reflink hydration via `vibe wt init` / `vibe install --offline`, automatically matching the `storage.toml` library on the same filesystem (`st_dev` / volume serial) and falling back cleanly to `default` (`~/.vibe/opt/store/vibedeps/`).
  - `vibe clean` preserves tracked root dotfiles (`.gitattributes`, `.editorconfig`, `.gitignore`) when `vibedeps/` is committed.
- **Option B — Flip the global default to gitignored `vibedeps/` for all new `vibe init` projects:**
  - Cleaner git repos out of the box, but breaks `PROP-009` zero-install cold-clone boot for teammates/CI without `vibe`.
- **Option C — Keep `storage.toml` strictly app-only and put `vibedeps` disk stores in a separate `[storage]` table in `~/.vibe/config.toml`:**
  - Avoids touching `storage.toml`, but forces users with multiple disks to configure mount points in two separate files.

---

## Fork 3 — `vwt` Packaging & Standalone vs `vibe wt` Split

- **Option A `(Recommended)` — Dedicated standalone crate `crates/vibe-wt` (`lib` + `[[bin]] vwt`, ZERO dependency on `vibe-workspace`/`vibe-app`/`vibe-install`/`vibe-llm`) + `vibe wt` subcommand in `vibe-cli` wrapping `vibe-wt` lib + thin `vibevm` adapter:**
  - Non-`vibevm` users get a tiny, pure-Git standalone `vwt` binary (`cargo build -p vibe-wt` / `TOOLS.json` or standalone release asset — zero `DISTRIBUTIONS.json` breakage, zero `vibevm` leakage!).
  - `vibevm` users get `vibe wt` out of the box with automatic `vibedeps` CAS hydration, `.vibe/settings.local.toml` carry-over, and `vibe wt init` for Orca setup hooks (plus optional `vwt` alias via our `exe-runner` if desired).
- **Option B — Only `vibe wt` inside `vibe` + `exe-runner` shim named `vwt` (no independent `vwt` binary):**
  - Simpler build, but non-`vibevm` users cannot install `vwt` without downloading all of `vibe`.

---

## Fork 4 — `vwt` v1 Scope Ceiling (Build-First MVP Before Post-v1 `worktrunk` Comparative Pass)

- **Option A `(Recommended)` — Sharp, rock-solid v1 core (all standalone Git + Orca + CoW hydration + ports):**
  - Commands: `vwt init` (hydrates any existing/Orca/bare/normal worktree), `vwt switch [-c <branch>] [--base <ref>]`, `vwt list [--all] [--json]`, `vwt remove [--force] [--with-branch]`, `vwt prune`, `vwt merge` (safe squash/merge + cleanup), `vwt df` (disk usage), `vwt shell-init <bash|zsh|fish|pwsh>`.
  - Config: 3-tier linking precedence (`CLI > per-worktree > per-project .vwt.toml > per-user ~/.config/vwt/config.toml`), `.worktreeinclude` compatibility, declarative `pre-start`/`post-init`/`pre-remove` hooks, monotonic slot allocator (`VWT_SLOT`, `VWT_PORT_OFFSET`, `COMPOSE_PROJECT_NAME`, `.env.vwt`), `.bare/` + normal clones + stacked-branch `base` tracking, Windows `core.longpaths=true` + lock-safe trash rename.
  - Deferred to v1.1 (after our `comparative-research` + `vibesdd-adopt` pass on `worktrunk`/`gwq`/`workmux`/`gtr`): `tmux` pane orchestration, interactive TUI, `gh`/`glab` PR fetch, LLM commit generation via `vibe-llm`.
- **Option B — Narrower 5-command MVP (`init`, `switch`, `list`, `remove`, `shell-init` only; defer `merge`, `df`, `--all` multi-repo to v1.1):**
  - Faster Wave 3/4 turnaround, then add `merge`/`df`/`--all` in the post-v1 comparative pass.
