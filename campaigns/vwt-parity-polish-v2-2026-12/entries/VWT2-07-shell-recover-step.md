##subagent-quiet-clause

# Entry VWT2-07 — Shell RC Installer & Completions (B3), Deleted-CWD Recovery (B11), & Atomic `step` Verbs (B12)

**Wave:** W2 (depends on W1 `VWT2-03`)  
**Branch:** `vwt2/VWT2-07`  
**Owned Write Surface (strict):**
- `crates/vibe-wt/src/shell.rs`, `crates/vibe-wt/src/shell/**`
- `crates/vibe-wt/src/recover/**` (`recover/mod.rs` already stubbed by `VWT2-03`!)
- `crates/vibe-wt/src/step/**`
- Unit/integration tests under `crates/vibe-wt/tests/shell_recover_step.rs`

## Files to Read
1. `/data/git/vibevm/campaigns/vwt-parity-polish-v2-2026-12/CONTRACT.md` (§1, §2 B3/B11/B12)
2. `/data/git/vibevm/campaigns/vwt-parity-polish-v2-2026-12/audit/raw/scout-2-vwt-ux-features.md` (§B3, §B11, §B12)
3. `crates/vibe-wt/src/{shell.rs,env.rs,error.rs,git/mod.rs,ops_merge.rs,display/**}`

## Deliverables
1. **B3 — Consent-Gated Shell RC Auto-Installer & Dynamic Completions (`crates/vibe-wt/src/shell/{install,paths,completion,wrappers}.rs`):**
   - Supported shells: Bash (`$HOME/.bashrc`), Zsh (`${ZDOTDIR:-$HOME}/.zshrc`), Fish (`${XDG_CONFIG_HOME:-$HOME/.config}/fish/{functions,completions}/vwt.fish`), PowerShell (`$PROFILE.CurrentUserCurrentHost`; accept both `powershell` and `pwsh`). **NO Nushell.**
   - Managed fenced block `# >>> vwt shell init >>>` ... `# <<< vwt shell init <<<`.
   - Consent & write safety: build in-memory plan, render exact target(s) + unified diff on stderr, interactive default-No confirmation (`dialoguer::Confirm` behind `tui`, plain refusal otherwise), non-interactive requires explicit **`--apply`** (strictly isolated from global hook `-y/--yes` — hook `-y` MUST NEVER authorize RC writes!); `--dry-run` creates zero dirs/files/locks; refuse duplicate/malformed fences, unexpected symlinks/reparse targets, or concurrent preimage drift; preserve BOM, CRLF, final newline, and file permissions; same-directory temp + atomic replace; delete installer-created file on uninstall only if zero user bytes remain.
   - Dynamic completions (`vwt internal complete --shell <s> --index <word> -- <argv...>`): subcommands, flags, `^`/`@`/`-`, branches, worktrees, slots, `pr:`/`mr:` hints; zero network/hooks/disk scans; safe literal framing per shell; wire registration into the 4 shell wrappers.
2. **B11 — Deleted-CWD Recovery (`crates/vibe-wt/src/recover.rs`):**
   - Shared resolver checking physical CWD + filesystem state before repo commands (honoring explicit valid absolute `-C`, never masking typos/permission errors).
   - On Unix `ENOENT`/`ESTALE` or Windows deleted-directory error: rank `VWT_SHELL_CWD`, `PWD`, `VWT_REPO_ROOT`, per-shell session hint, and slot registry; verify candidate via real Git common-dir + live checkout; prefer nearest surviving linked worktree then primary worktree.
   - Emit single raw path to `VWT_DIRECTIVE_CD_FILE` + crisp stderr notice (or JSON fields). Support `vwt recover`; return `RecoverAndStop` verdict for mutating commands (`remove`, `merge`, `step …`, `exec`) so they NEVER accidentally mutate the primary worktree!
3. **B12 — Standalone Atomic `step diff` / `step rebase` / `step squash` / `step push` (+ `step publish`) (`crates/vibe-wt/src/step/{mod,backup,diff,rebase,squash,push}.rs`):**
   - Exclusive recovery ref `refs/vwt/backup/<encoded-branch>/<UTC-ts>-<unique-id>` created BEFORE any ref mutation (never for read-only `diff` or `--dry-run`); encode `/` safely; zero LLM calls anywhere; every verb supports `--dry-run`, `--json`, `--plain`.
   - `step diff [target]` (`--base`, `--stat`, `--files`, `--working-tree`, `--committed`, bounded stream, no external diff/textconv).
   - `step rebase [target]` (attached branch, clean tree, `--no-update-refs`, clear `--continue`/`--abort` conflict guidance).
   - `step squash [target]` (clean linear range, deterministic oldest-first message join, `--keep-message`, `-m`, `--edit` interactive only; CAS source ref after backup; zero silent `reset --hard`).
   - `step push [target]` (**local fast-forward default** with backup & checked-out target safety — Worktrunk parity!) PLUS explicit `--remote <name> [--to <branch>]` AND `step publish` for guarded remote push (`--force-with-lease=<full-ref>:<observed-old-oid>`, refuses dirty unless `--allow-dirty`, zero bare `--force`, never prints `reset --hard` as remote undo).

## Mandatory Gates & Constraints
- Every `src/**/*.rs` ≤ 600 lines; zero `.unwrap()`/`.expect()` in non-test `src/`; every `pub` item has a portable compiled doctest; zero `std::env::var` outside `env.rs`.
- Run: `rustfmt --edition 2024 --check <touched files>`, `cargo test -p vibe-wt` AND `cargo test -p vibe-wt --no-default-features`, `cargo xtask fs-guard`, `cargo xtask conform`. (Skip `specmap`.)
- Commit cleanly on `vwt2/VWT2-07` (zero `Co-authored-by`, do NOT push) and report via `orca orchestration worker-done`.
