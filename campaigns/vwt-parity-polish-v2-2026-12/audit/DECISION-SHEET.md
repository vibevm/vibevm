# Mode 1 Product Freeze Decision Sheet — `vwt-parity-polish-v2-2026-12`

**Status:** FROZEN BY OWNER (2026-12-08) — READY FOR MODE 2 DECOMPOSE
**Frozen Selections:**
- **Decision 1:** Option A — Workstation Cargo defaults ON (`default = ["tui", "jinja", "forge-http"]`), `--no-default-features` gated as lean engine; embedded `vibe wt` injects `vibe-net` transport policy.
- **Decision 2:** Option A — Unified `--plain` (`VWT_PLAIN=1`) + hidden alias `--simple`; `--json` remains separate; no collision with host lifecycle `--agent-mode`.
- **Decision 3:** Option A — `vwt step push` is local fast-forward by default (Worktrunk parity) + explicit `--remote <name>` / `step publish` for guarded remote push (`--force-with-lease=<full-ref>:<observed-oid>`, backup refs, zero bare `--force`).
- **Decision 4:** Option C — Safety-first foundation PLUS cross-device verified copy+verify+repair+old-volume-quarantine `relocate` AND explicit opt-in `--kill-holders` (strictly identity-verified `(pid, start_time)`, never implicit under `--reap` or `--force`, never edits Orca DB).
- **Part 2 Defaults:** All 8 non-controversial engineering defaults accepted.  
**Evidence basis:** [VISION.md](../VISION.md), [BASELINE.md](BASELINE.md), [TRIAGE.md](TRIAGE.md), and the 4 raw Orca audit reports under `audit/raw/`.

---

## Part 1 — Four Irreversible Product Freeze Decisions (Owner Choice Required)

### Decision 1 — Default Cargo Feature Profile for Standalone `vwt`
Adding rich terminal UI (`console`, `indicatif`, `dialoguer`, `ratatui-*`), `minijinja =3.1.0`, and native GitVerse/forge HTTP (`reqwest` + `rustls-tls-native-roots`) turns `vibe-wt` from a 12-crate minimal library into a full workstation binary. All crates except `minijinja` are already locked in `Cargo.lock`.

- **Option A (Recommended): Workstation defaults ON (`default = ["tui", "jinja", "forge-http"]`), lean engine tested via `--no-default-features`.**
  - *Pros:* `cargo build -p vibe-wt` / `vwt` works out of the box with rich UI, fuzzy-picker, MiniJinja, AND native GitVerse (`api.gitverse.ru`), matching `vibe wt` 1:1. Embedded `vibe wt` still injects `vibe-net` network/proxy policy so corporate `[proxy] ca_file` works seamlessly; standalone `vwt` uses OS native roots + standard proxy env.
  - *Cost:* Larger default `vwt` binary and slightly slower cold standalone build (measured on Linux/Windows/macOS before release); both default and `--no-default-features` profiles gated in CI.
- **Option B: Lean Cargo defaults (`default = []`), rich features opt-in (`--features full` / enabled in `vibe` & release artifacts).**
  - *Pros:* Fastest default standalone `cargo build -p vibe-wt`.
  - *Cost:* A plain `cargo build -p vibe-wt` lacks fuzzy-picker, MiniJinja, and GitVerse HTTP unless `--features full` is passed.

### Decision 2 — Canonical Agent / Plain Mode Switch (`vwt` & `vibe wt`)
Audit discovered that `vibe-cli` **already owns** global `--plain` (mutually exclusive with `--json`) AND `--agent-mode` (which already controls lifecycle execution, NOT terminal rendering!).

- **Option A (Recommended): Standardize on `--plain` (`VWT_PLAIN=1`) with hidden alias `--simple`.**
  - *Pros:* Zero clap collision with `vibe-cli`; one consistent flag across every `vibe` and `vwt` verb; `--json` stays a separate machine output format; BOTH suppress ANSI, spinners, alt-screen TUI, and interactive prompts (failing fast instead of hanging or granting implicit consent).
- **Option B: Strict `--plain` only (no aliases).**
  - *Pros:* Minimal grammar.
- **Option C: Visible `--agentic` flag on `vwt` / `vibe wt` alongside `--plain`.**
  - *Cost:* Two visible flags with overlapping meaning on `vibe wt`, plus visual confusion next to host's `--agent-mode`.

### Decision 3 — `vwt step push` Semantics (Worktrunk Local Advance vs Remote Push)
Audit discovered that Worktrunk's `wt step push` is **local** fast-forward integration onto a local branch (zero network), whereas Phase 0 drafted remote `git push --force-with-lease`.

- **Option A (Recommended): Local fast-forward by default (Worktrunk parity) + explicit `--remote <name>` (or `step publish`) for guarded remote push.**
  - *Pros:* 100% Worktrunk parity on `step push [target]` (safe local fast-forward with backup ref), AND clean, explicit, accident-proof remote publication (`--force-with-lease=<full-ref>:<observed-oid>`, zero bare `--force`, refuses dirty unless `--allow-dirty`).
- **Option B: Remote push by default (`step push` pushes to remote; separate `step advance` for local fast-forward).**
  - *Cost:* Deliberate behavioral break vs Worktrunk `wt step push`; risk of accidental remote push when migrating from Worktrunk.

### Decision 4 — IDE / Orca / Cross-Device Safety Boundary (`promote`, `relocate`, `remove --reap`)
Audit discovered that Worktrunk's Unix `--reap` **kills live processes** holding CWD (and is rejected on Windows), while our `vwt` already drains trash in background. Also, moving a worktree registered in Orca or across filesystems (`EXDEV`) cannot be made atomic without external-owner handoff.

- **Option A (Recommended): Safety-first production v1.**
  - `--reap` = deferred low-I/O verified trash & orphan disposal (`vwt trash status|empty`) — **NEVER kills live IDE/agent processes**!
  - `lock_guard` = read-only preflight inspector (Linux `/proc/*/cwd`, macOS bounded `lsof`, Windows targeted `RmGetList`, Git/cargo locks) reporting exact blockers + `--wait <dur>`.
  - `step promote` = journaled in-place branch exchange; leaves `.idea/` and `target/` rooted in place (never moves ignored trees across projects); refuses ignored/tracked collisions.
  - `step relocate` = same-volume clean unmanaged linked worktrees in v1; refuses Orca-managed / active-holder / cross-device (`EXDEV`) targets with actionable manual handoff steps (never edits Orca's private DB!).
- **Option B: Allow `--force` to override weak/external-owner warnings on `relocate`** (still never kills PIDs, never edits Orca DB, still refuses `EXDEV`).
- **Option C: Include full cross-device copy+verify+quarantine `relocate` AND explicit `--kill-holders` opt-in in this wave.**
  - *Cost:* High blast radius, significantly longer wave & cross-OS fault-injection matrix.

---

## Part 2 — Non-Controversial Engineering Defaults (Auto-Locked Unless Owner Overrides)

These contracts emerged unanimously from all 4 audit scouts and preserve `1.0.15` backwards compatibility. Mention in chat if you want any changed:

1. **Per-disk CAS & `--link-mode` (A1):** Keep `storage.toml` schema `1.0.15`-compatible (do NOT add unknown top-level fields); wire optional `--link-mode` on `vibe install` and `vibe reinstall` into the existing 3-tier `linking.rs` resolver (`CLI > .vibe/settings.local.toml > manifest > user > auto`), and place CAS inside `vibe-workspace` below slot integrity/reconciliation so `vibe-install` keeps its strict `fs-guard` invariant.
2. **Cache-only `vwt statusline` & bounded 16,384-file cache (B9):** `statusline` NEVER spawns `git`, HTTP, `du`, or background refreshers on cache miss (sub-20 ms warm target, honest `unknown`/age on miss). Disk caches use a fixed-slot atomic set-associative layout (`256 × 8 × 8` = 16,384 max files, zero per-put directory sweeps).
3. **`vibe workflow diagnose` JSON compatibility (A6.1):** Compact default **human** output (≤5 KiB; `--include-import-preview` restores full); preserve full `--json`/MCP payload by default for `1.0.15` consumers and add explicit `--compact --json`.
4. **Template security & `minijinja` (B4):** `minijinja =3.1.0` (`UndefinedBehavior::Strict`, fuel=50k, depth=32, 64 KiB output cap, pure allowlisted context + VibeWT `slot`/`port_offset`/`link_mode`/`agent` + `vwt eval`); fast path unchanged when no `{{`/`{%`/`{#`; fresh hook approval required when template dialect/command changes.
5. **Detached hook runner (B5):** Keep existing default synchronous hooks; allow explicit opt-in detachment on eligible `post-*` phases via `<git-common-dir>/vwt/hooks/runs/<id>/status.json` + bounded 4×1 MiB rotating logs + `vwt hooks status|logs|cancel` + owned Unix PGID / Windows Job Object cancellation.
6. **Shell RC installer (B3):** Bash, Zsh, Fish (`functions/vwt.fish` + `completions/vwt.fish`), and PowerShell (`$PROFILE.CurrentUserCurrentHost`); explicit preview diff + interactive `[y/N]` or `--apply`/`--yes` (never silent, never coupled to hook `-y`); Nushell skipped (#10).
7. **Deleted-CWD recovery (B11):** Safe read/recover-and-cd via `VWT_DIRECTIVE_CD_FILE`; mutating commands (`remove`, `merge`, `step …`, `exec`) recover-and-stop rather than accidentally mutating the primary worktree!
8. **Optional `vwt doctor`:** Deferred out of this wave unless owner explicitly requests adding it.
