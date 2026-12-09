# Mode 1 Audit Scope — `agy-prefix-2026-12`

- **Baseline SHA:** `dfeac84f70d6e83aaa0257780a16f05a0b984b5d` (`main`)
- **Installed `agy` binary at baseline:** `/home/olegchir/.local/bin/agy`, version **`1.5.27`** (updated from 1.5.20 observed earlier the same day)
- **Question:** What is the exact baseline behavior, carrier capability, billing-consent boundary, and cross-crate surface needed to deliver full `PROP-076` cache-stable prefix support for Antigravity CLI (`agy`) with explicit user-persisted 4× paid-prefix consent?

## Areas in Scope

1. **System prompt specification & delivery engine (`PROP-076`):**
   - `vibevm/vibespecs/common/PROP-076-system-prompt-prefix.xml`
   - `crates/vibe-workspace/src/system_prompt/**`
   - `crates/vibe-cli/src/commands/prompt/**`
   - `crates/vibe-cli/src/commands/agent/**` (launch, soft launch, native, worker_prefix, agent_types)
   - Live `agy 1.5.27` CLI flags, subcommands, hooks/agents/rules/settings semantics, and installed Antigravity builtin skills/docs (`/home/olegchir/.gemini/antigravity-cli/builtin/skills/**`)
2. **User configuration, consent storage, and closed agent vocabularies:**
   - `crates/vibe-core/src/user_config.rs` and `crates/vibe-core/src/user_config/**`
   - `crates/vibe-cli/src/commands/show/config.rs` and `crates/vibe-cli/src/commands/vvm/site/**` (corporate overlay layering)
   - `crates/vibe-core/src/agent_ids.rs`
   - `crates/vibe-core/src/manifest/package/system_prompt/harness.rs`
   - `crates/vibe-app/src/agents/presets.rs`
   - `crates/vibe-agent-projection/**`
   - `crates/vibe-cli/src/commands/wt_exec.rs`, `crates/vibe-cli/src/cli/wt.rs`, `crates/vibe-cli/src/commands/wt/mod.rs`
3. **End-to-end UX, security, and billing-safety paths (Cold Skeptic):**
   - Repo-to-user billing smuggling vectors (`vibe.toml`, `.agents/`, stealth overrides, symlinks)
   - Non-interactive / CI / `--json` / `--quiet` / Ctrl-E picker TTY safety
   - Multi-`--add-dir` interaction (`--add-dir <carrier>` + `--add-dir <vibedeps_store>`)
   - Windows path handling (`agent_path` / verbatim prefixes), `--resume`, subagent leakage (`#SYS-WORKER-EXCLUSION`)

## Areas Out of Scope

- Product code edits, `PROP-076` edits, or VibeSDD change creation (forbidden during Mode 1 Audit)
- `GEMINI.md` entrypoint removal (`agy` reads it natively)
- Unrelated crates (`vibe-wt` core git/reflink internals, `vibe-registry`, `vibe-llm`)
- Bypassing Antigravity location/proxy eligibility checks

## Parallel Scout Assignments

| Role | Worktree | Brief | Raw Output |
|---|---|---|---|
| Scout 1 — `agy` Carrier & `PROP-076` | `vibevm-builder-6` (`agy-prefix/scout-1`) | `briefs/scout-1-agy-carrier-and-prompt.md` | `audit/raw/scout-1-agy-carrier-and-prompt.md` |
| Scout 2 — Config Consent, Vocabularies & `wt_exec` | `vibevm-builder-7` (`agy-prefix/scout-2`) | `briefs/scout-2-config-consent-and-ids.md` | `audit/raw/scout-2-config-consent-and-ids.md` |
| Cold Skeptic — Billing Safety & E2E Failure Modes | `vibevm-builder-8` (`agy-prefix/scout-3`) | `briefs/cold-skeptic.md` | `audit/raw/cold-skeptic.md` |
