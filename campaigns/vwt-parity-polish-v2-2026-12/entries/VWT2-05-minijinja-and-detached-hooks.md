##subagent-quiet-clause

# Entry VWT2-05 — Dual Template Engine (`minijinja` + `vwt eval`) & Detached Hook Runner (`run-pipeline`)

**Wave:** W2 (depends on W1 `VWT2-03`)  
**Branch:** `vwt2/VWT2-05`  
**Owned Write Surface (strict):**
- `crates/vibe-wt/src/template/**`
- `crates/vibe-wt/src/hooks.rs`, `crates/vibe-wt/src/hooks/**`
- `crates/vibe-wt/src/config/approvals.rs`
- Unit/integration tests under `crates/vibe-wt/tests/template_and_hooks.rs`

## Files to Read
1. `/data/git/vibevm/campaigns/vwt-parity-polish-v2-2026-12/CONTRACT.md` (§1, §2 B4/B5)
2. `/data/git/vibevm/campaigns/vwt-parity-polish-v2-2026-12/audit/raw/scout-2-vwt-ux-features.md` (§B4, §B5)
3. `crates/vibe-wt/src/{hooks.rs,hooks/**,config.rs,config/approvals.rs,env.rs,error.rs,display/**}`

## Deliverables
1. **B4 — Dual Template Engine (`crates/vibe-wt/src/template/{mod,legacy,jinja,filters,diagnostic}.rs`):**
   - Dispatch once on `{{`, `{%`, `{#`:
     - Absent → existing fast-token interpolator (`{repo}`, `{repo_path}`, `{branch}`, `{branch_sanitized}`, `{slot}`, `{worktree}`, `{target}`, `{port_offset}`) preserving byte-for-byte legacy behavior.
     - Present → sandboxed `minijinja =3.1.0` (behind `#[cfg(feature = "jinja")]`; when disabled return crisp `FeatureUnavailable` diagnostic with fix hint).
   - Sandbox invariants: `UndefinedBehavior::Strict`, fuel = 50,000, recursion depth = 32, 64 KiB capped output buffer, 16 KiB max template length, zero loaders/includes, zero ambient `env()`, zero subprocesses.
   - Context: Worktrunk variable parity (`branch`, `worktree_path`, `worktree_name`, `commit`, `short_commit`, `upstream`, `repo`, `repo_path`, `owner`, `remote_repo`, `primary_worktree_path`, `default_branch`, `remote`, `remote_url`, `cwd`, `base`, `target`, `pr_number`, `pr_url`, `hook_type`, `hook_name`, `vars.*`) PLUS VibeWT first-class keys (`slot`, `port_offset`, `link_mode`, `agent`, `repo_root`, `git_common_dir`).
   - Filters: `sanitize`, `sanitize_db`, `sanitize_hash`, `hash`, `hash_port`, `dirname`, `basename`, `codename`, strict `tojson`, PLUS `slug`, `relpath`, `shell_quote` (OS-aware).
   - Source-provenance diagnostics (config layer + key + span + available variable names) + `eval_template` implementation backing `vwt eval <template> [--branch ...] [--slot ...] [--context path|hook|text] [--json]`.
2. **B5 — Detached Background Hook Runner (`crates/vibe-wt/src/hooks/{protocol,ledger,runner,logs,control_unix,control_windows}.rs`):**
   - Preserve existing default synchronous hooks; allow opt-in detached execution for eligible `post-*` phases (keeping `pre-*` veto gates strictly blocking); support `--foreground` (attached) and `--wait` (detached + wait for terminal status).
   - Length-framed canonical SHA-256 plan digest binding schema, dialect, repo/worktree identity, phase/order, raw template, validated render inputs, and execution representation. Parent writes immutable envelope to private stdin of hidden `vwt internal run-pipeline` + expected digest via inherited control handle/arg; child verifies digest & repo identity BEFORE running any command (never re-reads `.vwt.toml`). Changing template dialect/command semantics invalidates prior approval.
   - Structured Run Ledger under `<git-common-dir>/vwt/hooks/runs/<opaque-run-id>/status.json` (`queued|starting|running|cancelling|succeeded|failed|cancelled|orphaned`), atomic same-dir temp replace, and compact per-worktree latest/active index at `<git-common-dir>/vwt/hooks/index.json` (shared read schema with `VWT2-06` `list` badges). Test the runner end-to-end in W2 using a controlled in-process / test-helper driver (full `vwt internal run-pipeline` child CLI spawn is tested in `VWT2-10` on the merged base).
   - Bounded rotating logs (4 × 1 MiB segments/run, drained continuously to prevent pipe deadlock; completed run retention cap 7 days / 1,000 runs / 256 MiB).
   - `hooks status [run-id] [--json]`, `hooks logs <run-id> [--follow]` (ANSI/control sanitized), `hooks cancel <run-id>`:
     - Unix: supervisor outside child PGID (`setpgid`), `SIGTERM → grace → SIGKILL`, reap & verify identity.
     - Windows: owned non-inherited Job Object with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`, suspended-create + assign + resume; fail closed if containment unavailable; NEVER signal stale PID from JSON.

## Mandatory Gates & Constraints
- Every `src/**/*.rs` ≤ 600 lines; zero `.unwrap()`/`.expect()` in non-test `src/`; every `pub` item has a portable compiled doctest; zero `std::env::var` outside `env.rs`.
- Run: `rustfmt --edition 2024 --check <touched files>`, `cargo test -p vibe-wt` AND `cargo test -p vibe-wt --no-default-features`, `cargo xtask fs-guard`, `cargo xtask conform`. (Skip `specmap`.)
- Commit cleanly on `vwt2/VWT2-05` (zero `Co-authored-by`, do NOT push) and report via `orca orchestration worker-done`.
