# Entry `VWT-05a` — `crates/vibe-wt` Core Engine, Git Plumbing, Config, Slots, Hydrate & Shell

- **Milestone:** M3 (Worktree Manager Core) · **Wave:** 2 · **Depends on:** `VWT-01` (100% disjoint from `VWT-03`!)
- **Live `specmark` Anchor (Waves 1–5):** `spec://org.vibevm.core/vibevm/common/PROP-074#OVERRIDE-CONTROLS` (upgraded to `PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT` in `VWT-08` after `vibe change apply`)
- **MANDATORY Reference Consultation:** Read `campaigns/vwt-reflink-vibedeps-2026-12/WORKTRUNK-REFERENCE.md` in full BEFORE writing code and cross-check every module against §1 & §2. **NEVER copy Worktrunk code; implement clean, idiomatic Rust semantics inspired by its battle-tested invariants.**
- **Owned Write Area:**
  - `Cargo.toml` (add `"crates/vibe-wt"` to BOTH `members` AND `default-members`, add `vibe-wt = { path = "crates/vibe-wt" }` to `[workspace.dependencies]`)
  - `conform.toml` (add `"vibe-wt"` to `gated` AND `gated_pub_doctest`; add `"crates/vibe-wt/src/env.rs"` to `env_roots`!)
  - `crates/vibe-wt/Cargo.toml`
  - `crates/vibe-wt/src/{lib.rs, error.rs, env.rs, git/mod.rs, git/integration.rs, git/audit.rs, config.rs, slots.rs, hydrate.rs, shell.rs}`

## Exact Scope & API Contract (Zero VibeVM Deps, Every File ≤ 600 LOC)
1. **Strict Zero-VibeVM Dependency Boundary:**
   - `crates/vibe-wt/Cargo.toml` depends ONLY on `vibe-reflink` + already-locked workspace crates (`clap`, `serde`, `serde_json`, `toml`, `thiserror`, `glob`, `walkdir`, `dirs`, `tempfile`, `specmark`). ZERO dep on `vibe-core`, `vibe-workspace`, `vibe-install`, `vibe-app`, `vibe-llm`!
2. **All Ambient Env Reads Isolated in `src/env.rs` (Gate F P0-1):**
   - `env.rs` is the ONLY file in `crates/vibe-wt/src/` calling `std::env::var` / `var_os` (reads `VWT_DIRECTIVE_CD_FILE`, `VWT_SHELL_CWD`, `PWD`, `HOME`/`XDG_CONFIG_HOME`, `VWT_CONFIG_PATH`).
3. **Core Modules (each ≤ 450 LOC, compiled rustdoc examples on all `pub` items for `gated_pub_doctest`, 0 `.unwrap()`/`.expect()` in `src/`):**
   - `error.rs`: typed `WtError`.
   - `git/mod.rs`: canonical `git rev-parse --git-common-dir` anchor, `core.bare` config detection (never `--is-bare-repository`), hidden `.bare/` detection (`is_bare && basename.starts_with('.')`), `canonicalize_with_parents()` stripping Windows `\\?\` `VerbatimDisk` prefixes, `--end-of-options` on all user refs, scrubbing `INHERITED_GIT_PATH_VARS = ["GIT_DIR", "GIT_WORK_TREE", "GIT_COMMON_DIR", "GIT_INDEX_FILE", "GIT_OBJECT_DIRECTORY"]`, `-c branch.autoSetupMerge=simple` & Windows `-c core.longpaths=true`, 4-tier default branch cascade with 10s `ls-remote` timeout (NEVER persisting timeout fallback!), `list_worktrees()` (`git worktree list --porcelain -z`).
   - `git/integration.rs`: 6-tier cost-ordered integration ladder (`SameCommit` → `Ancestor` → `NoAddedChanges` → `TreesMatch` → `MergeAddsNothing` via `git merge-tree --write-tree` → `PatchIdMatch` via `git patch-id --verbatim` capped at 500 commits) + upstream-aware local-vs-upstream resolution + `GIT_OBJECT_DIRECTORY` / `GIT_ALTERNATE_OBJECT_DIRECTORIES` read-only observation redirection!
   - `git/audit.rs`: always-on `<git-common-dir>/vwt/logs/commands.jsonl` audit log (auto-rotates at 1 MiB to `.old`).
   - `config.rs`: 4-tier config (`CLI > per-worktree .vwt.local.toml > per-project .vwt.toml > per-user ~/.config/vwt/config.toml`), bare-repo fallback reading `<default-branch>:.vwt.toml` via `git show`, `[[hydrate]]` per-rule `LinkMode`, path template expansion (`{repo}`, `{repo_path}`, `{branch}`, `{branch_sanitized}` collision-safe `sanitize_hash` + Windows device-name safe, `{slot}`), auto-clean `.bare/` default `../{branch_sanitized}`, and separate machine-local `approvals.toml` (refusing `*` wildcard persistence!).
   - `slots.rs`: locked monotonic slot allocator (`<git-common-dir>/vwt/state.toml` under `<git-common-dir>/vwt/state.lock`), slot `0` = primary, linked worktrees get lowest free integer `1, 2, ...`, exports `VWT_SLOT`, `VWT_PORT_OFFSET = slot * stride` (default 100), `COMPOSE_PROJECT_NAME`, `VWT_BASE_BRANCH`, writes `.env.vwt`, reclaims slots on removal/vanished worktrees, plus multi-repo registry (`~/.config/vwt/repos.toml`).
   - `hydrate.rs`: `.worktreeinclude` 3-pass `git ls-files -z` overlap semantics (prevents bare `.env` leaking out of `node_modules/` while allowing `.cache/types/` inside `.cache/`) + built-in excludes (`.git`, `.hg`, `.jj`, `.svn`, `.worktrees`, nested worktrees) + `.vwt.toml` per-rule `LinkMode` via `vibe-reflink::link_tree`/`link_file`.
   - `shell.rs`: raw-path `VWT_DIRECTIVE_CD_FILE` (zero `eval`, zero exec-file), `withdraw_missing_cd_target()`, `$PWD` `SymlinkMapping`, `VWT_SHELL_CWD` subdir preservation, and `shell_init(ShellKind::{Bash, Zsh, Fish, Pwsh}, cmd_name)` (`builtin cd -- ...` for bash/zsh/fish; PowerShell **simple function ONLY** — NO `[CmdletBinding()]` — `Set-Location -LiteralPath`, `$?` check, `$global:LASTEXITCODE`, never `return $exitCode`!).

## Verification (Fail-Before / Pass-After)
- `rustfmt --edition 2024 --check crates/vibe-wt/src/**/*.rs`
- `bash tools/cargo-test-ran.sh -p vibe-wt` (unit + doctests for git plumbing, 6-tier integration including squash-merge, `.bare/` auto-layout, `.worktreeinclude` 3-pass overlap, monotonic slot allocation/reclaim, `approvals.toml` wildcard refusal, and all 4 shell-init scripts!)
- `cargo xtask specmap && cargo xtask specmap --check && cargo xtask conform check` (0 new findings)
