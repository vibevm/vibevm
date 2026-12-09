##subagent-quiet-clause

# Mode 1 Read-Only Scout 1 — `agy` Carrier Semantics & `PROP-076` Delivery Engine

You are an independent read-only Mode 1 Audit scout for campaign `agy-prefix-2026-12`.
**Baseline SHA:** `dfeac84f70d6e83aaa0257780a16f05a0b984b5d` (already checked out in your worktree).

## Strict Rules
- **DO NOT edit any product code, Cargo files, tests, or `PROP-076`.**
- **DO NOT run git commit, git push, or modify any tracked files.**
- **Write ONLY ONE file:** `/data/git/vibevm/campaigns/agy-prefix-2026-12/audit/raw/scout-1-agy-carrier-and-prompt.md`.
- **DO NOT bypass or probe network/proxy/eligibility restrictions** on `agy` (if an online `agy` turn hits `Eligibility check failed`, record that exact observation as `unknown` / `unverified` and move on).
- Tag EVERY claim as `observed` (with exact `file:line` or command output), `assumed`, or `unknown`.
- Do NOT spawn subagents.

## Your Audit Boundary

1. **`PROP-076` contract & existing harnesses:**
   - Read `/data/git/vibevm/vibevm/vibespecs/common/PROP-076-system-prompt-prefix.xml` (focus on `#SYS-HARNESS-DELIVERY`, `#SYS-SOFT-LAUNCH`, `#SYS-WORKER-EXCLUSION`, `#SYS-SUPPLIED-BASE`, `#SYS-QWEN`, `#SYS-OPENCODE`, `#SYS-CODEX-PROFILE-TOP-LEVEL`, `#SYS-WORKER-PREFIX-DELIVERY`, `#SYS-WORKER-TYPES`, and any mentions of Gemini/other harnesses).
   - Read `/data/git/vibevm/crates/vibe-workspace/src/system_prompt/` (all files, especially `harness.rs`, `mod.rs`, `qwen.rs`, `base.rs`, `carrier.rs`, `agent_types.rs`).
   - Read `/data/git/vibevm/crates/vibe-cli/src/commands/prompt/` (`flags.rs`, `mod.rs`, etc.) and `/data/git/vibevm/crates/vibe-cli/src/commands/agent/` (`launch.rs`, `launchers.rs`, `native/`).
   - Note how `vibe prompt check`, `vibe prompt flags`, `vibe prompt prepare`, and `vibe agent` interact with `HarnessKind` and `CarrierVerdict` (version pinning!).

2. **Installed `agy 1.5.27` binary & builtin Antigravity docs:**
   - Inspect `/home/olegchir/.local/bin/agy` (`agy --version`, `agy --help`, `agy agent --help`, `agy plugin --help`, `agy acp --help`, `agy mcp --help` — offline commands only).
   - Read the installed Antigravity customization docs under `/home/olegchir/.gemini/antigravity-cli/builtin/skills/agy-customizations/` and `/home/olegchir/.gemini/antigravity-cli/builtin/skills/antigravity_guide/` (check all files under `docs/` and `references/` for hooks, `SessionStart`, `injectSteps`, `systemMessage`, custom agents, rules limits, `--settings`, `--add-dir`, subagents, plugins).
   - Run **safe offline local probes** in a temporary directory (`/tmp/agy-scout1-*`, clean up afterward):
     - Does `agy --add-dir <dir> agents` discover `.agents/agents/<name>.md`?
     - Can you pass multiple `--add-dir` flags (`--add-dir <d1> --add-dir <d2>`)?
     - What exact flags/conflicts exist (`--agent`, `--settings`, `--add-dir`, `-p`/`--print`, `-i`/`--prompt-interactive`, `-c`/`--continue`, `-r`/`--resume`/`--conversation`)?
     - Verify whether `agy` has ANY hidden system-prompt flag, env var, or `hooks.json` schema requirements (check exact `hooks.json` schema in builtin docs!).

3. **Compare delivery seams for `agy` against every `PROP-076` invariant:**
   - Compare:
     - **Seam A:** `SessionStart` hook (`<carrier>/.agents/hooks.json` invoking `vibe prompt agy-hook --lane <path>` returning `injectSteps: [{systemMessage: ...}]`) passed via `--add-dir <carrier>`.
     - **Seam B:** Custom main agent (`<carrier>/.agents/agents/vibe-boot.md` with `mainAgent: true, subagent: false`) passed via `--add-dir <carrier> --agent vibe-boot`.
     - **Seam C:** Any plugin/settings/ACP/other mechanism found in `agy 1.5.27` docs.
   - For each seam, evaluate against:
     1. ~310 KB payload (no argv/env limit, no 24 KB rule truncation),
     2. Additive vs replacing Antigravity's built-in system prompt,
     3. `#SYS-WORKER-EXCLUSION` (does it leak to fresh child subagents or unrelated `agy` runs?),
     4. Conflict with user flags (`--agent`, `--resume`/`--continue`, `--add-dir`, `--settings`),
     5. Cross-OS portability (Linux, macOS, Windows),
     6. What MUST be live-verified in an authenticated `agy` session before pinning `AGY_VERIFIED_VERSION` (exact 10-second verification script for the owner!).

## Deliverable Format
Write `/data/git/vibevm/campaigns/agy-prefix-2026-12/audit/raw/scout-1-agy-carrier-and-prompt.md` with:
1. Observed `PROP-076` & codebase touchpoints (exact `file:line` list).
2. Observed `agy 1.5.27` capabilities, hook/agent/rules schemas, and offline probe results.
3. Detailed comparison matrix of Seam A vs Seam B vs any Seam C.
4. Explicit `unknown` / `unverified` list + exact minimal live verification commands the owner can run in an authenticated `agy` terminal.
5. Concrete findings list with severity (`HIGH` / `MED` / `LOW`) and epistemic tags.

When done, report concise summary via `worker_done`.
Placement: this machine (local), the user named it.
