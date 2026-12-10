##subagent-quiet-clause
You are the Mode 1 Cold Skeptic (read-only adversarial reviewer) for campaign `stealth-dialects-worktrees-2026-12` at pinned HEAD `a11688fd21ed545353bd4f9d51bfd32e62f8665f` in `/data/git/vibevm`.
Do NOT edit product files, do NOT run builds or tests, and do NOT commit.
Write your severity-ranked, line-cited audit ONLY to `/data/git/vibevm/campaigns/stealth-dialects-worktrees-2026-12/audit/raw/cold-skeptic.md`.

Read `/data/git/vibevm/campaigns/stealth-dialects-worktrees-2026-12/VISION.md` first, then adversarially audit:
- `crates/vibe-cli/src/commands/wt/{mod,hydrate,agent}.rs`
- `crates/vibe-wt/src/ops_switch.rs` and `crates/vibe-wt/src/ops_switch/{child,init,target}.rs`
- `crates/vibe-wt/src/ops_remove.rs` and `crates/vibe-wt/src/ops_remove/prune.rs`
- `crates/vibe-cli/src/commands/agent/launch.rs` and `crates/vibe-cli/src/commands/agent/launch/{stealth_boot,preview,worktree_exit}.rs`
- `crates/vibe-workspace/src/user_project/{stealth,location,bindings}.rs`
- `crates/vibe-cli/src/commands/workspace_tui/dir_prober/` (how Worktrees/Files TUI detects Vibe projects on stealth worktrees)

Attack EVERY design assumption and rank findings by severity (Critical / High / Medium), citing exact `file:line`, failure scenario, required contract invariant, and Mode 3 witness:
1. **Worktree concurrency & branch isolation in Overlay Stealth (`anchor = "target"`):** What breaks when `wt-a` (branch A) and `wt-b` (branch B) both run `vibe check` / `vibe change apply` / `vibe agent` concurrently against ONE shared `<vibe_dir>`? Check lowered mirrors, `STEALTH-BOOT.md` (WAIT: if `STEALTH-BOOT.md` embeds `target_dir` for Overlay Stealth, two concurrent worktrees writing the SAME `<vibe_dir>/vibevm/vibespecs/boot/local/STEALTH-BOOT.md` WOULD CLOBBER EACH OTHER!! Check that!), lockfiles, and `vibe-wt` hooks!
2. **`vibe wt switch` / `--child` / `+wt` / `+child` hydration & dirty transfer on stealth repos:**
   - What does `hydrate_protected` do today when `src` or `dst` has NO `vibe.toml`?
   - What happens if parent worktree has `materialize-local` (`CLAUDE.local.md`, `AGENTS.md`, `GEMINI.md`, etc. ignored in `.git/info/exclude`) and the user runs `vibe wt switch --child` (3-state dirty transfer)? Are git-ignored redirects skipped by dirty transfer, and should `materialize-local` propagate cleanly into the child worktree with its own `# worktree <hash>` section in `info/exclude`?
   - What happens in Overlay Stealth when parent worktree has uncommitted dirty edits in `openspec/changes/...` or `specs/...` and runs `vibe wt switch --child`?
3. **`vibe wt remove` / `prune` / `+remove` cleanup on stealth repos:**
   - When a linked worktree is removed, what stale artifacts are left behind in `<common_dir>/info/exclude` (`# worktree <hash>`), `<vibe_dir>/.vibe/mirrors/<wt-hash>/`, and `<vibe_dir>/vibevm/vibespecs/boot/local/STEALTH-BOOT-<wt-hash>.md`?
   - Can `vibe wt remove` accidentally refuse removal because of Vibe-managed `materialize-local` files?
4. **Trust boundaries & security:**
   - Can a malicious `vibe.toml` in a cloned repo set `anchor = "target"` to escape its own directory?
   - Can `Workspace::discover_selected` stealth fallback accidentally attach a stealth override to a subdirectory or a repo that has a malformed `vibe.toml` (turning a parse error into silent stealth adoption)?
   - SpecKit `directory = "."` with `anchor = "target"` scanning a giant source repo (`target/`, `node_modules/`, symlinks) — DoS / symlink traversal hazard!
5. **Agent discoverability failure modes:**
   - In Overlay Stealth, if `<source_dir>` already has a tracked `AGENTS.md` (e.g. OpenSpec's own instructions), `materialize-local` skips `AGENTS.md` (`skipped_tracked`)! How does an agent started directly vs via `vibe agent` still discover `<vibe_dir>`?
   - In Isolated Stealth, if an OpenSpec skill tells the agent "create `openspec/changes/<name>/proposal.md`", how do we make sure the agent creates it under `<vibe_dir>/openspec/changes/` and NOT `<source_dir>/openspec/changes/`?

Placement: this machine (local), the user named it.
