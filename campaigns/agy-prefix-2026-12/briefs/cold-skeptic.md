##subagent-quiet-clause

# Mode 1 Read-Only Cold Skeptic — Billing Safety, UX Traps & End-to-End Failure Modes

You are an independent read-only Cold Skeptic for Process Neon Mode 1 Audit of campaign `agy-prefix-2026-12`.
**Baseline SHA:** `dfeac84f70d6e83aaa0257780a16f05a0b984b5d` (already checked out in your worktree).

## Strict Rules
- **DO NOT edit any product code, Cargo files, tests, or specs.**
- **DO NOT run git commit, git push, or modify any tracked files.**
- **Write ONLY ONE file:** `/data/git/vibevm/campaigns/agy-prefix-2026-12/audit/raw/cold-skeptic.md`.
- **DO NOT bypass or probe proxy/eligibility restrictions on `agy`.**
- Tag EVERY claim as `observed` (with exact `file:line` or command output), `assumed`, or `unknown`.
- Do NOT spawn subagents.

## Your Adversarial Mission

Try to break the proposed `agy` cache-stable prefix + 4× paid-prefix consent architecture from the perspective of a real user, a malicious or sloppy repo, a CI pipeline, and a Windows/macOS developer.

Investigate these specific attack surfaces and failure modes:

1. **Billing Smuggling & Silent 4× Spend:**
   - Can a cloned repository (`vibe.toml`, `vibevm/vibespecs/boot/*`, `.agents/hooks.json`, `.agents/agents/*`, `GEMINI.md`) trick `vibe` into spending 4× without explicit user consent?
   - What if `vibe.toml` sets `[system_prompt.harness.agy] delivery = "launch"` AND the user has `paid_prefix` unset? What if the user runs `vibe agent agy` in a background script, piped stdin, Orca worker, `--quiet`, or `vibe wt exec --json agy`?
   - What if a user launches `agy` via Ctrl-E picker (`crates/vibe-cli/src/commands/wt/mod.rs`) where stdin/terminal raw mode was just restored from the TUI picker? Does an interactive consent prompt work cleanly or corrupt the terminal?
   - What if a user has `VIBEVM_USER_CONFIG` or `VIBE_SETTINGS` redirected in a test/wrapper, or corporate site defaults set in `vvm`?
   - What if the user consents once (`y`) vs saves (`a`) vs later changes their mind? Is there an obvious UX path to revoke consent without editing TOML by hand?

2. **Multi-`--add-dir` & Customization Contamination (`agy 1.5.27`):**
   - Read `/data/git/vibevm/crates/vibe-cli/src/commands/wt_exec.rs` and `/home/olegchir/.gemini/antigravity-cli/builtin/skills/agy-customizations/` to trace what happens when `vibe wt exec agy` passes BOTH `--add-dir <carrier_dir>` AND `--add-dir <vibedeps_store_root>` (plus user's own `--add-dir`!).
   - **CRITICAL CHECK:** When `agy` receives `--add-dir <vibedeps_store_root>`, does `agy` scan `<vibedeps_store_root>` for `GEMINI.md` / `AGENTS.md` / `.agents/` rules/hooks/skills? Could adding the CAS store root pollute `agy`'s rules/skills budget or trigger untrusted hooks?
   - Does `agy` load `.agents/hooks.json` from an `--add-dir` directory at all, or ONLY from the primary workspace/global config? Check installed Antigravity docs carefully (`hooks.md`, `customization-discovery.md`, `rules.md`, `subagents.md`, `plugins.md`)!

3. **Carrier Fragility & Silent Failure Modes:**
   - Check `SessionStart` hook (`vibe prompt agy-hook`) failure modes:
     - What if `vibe` binary is not on `PATH` (only invoked via absolute path)? The hook command MUST use `std::env::current_exe()` or handle missing binary cleanly!
     - What if `hooks.json` in `<carrier>` fails or times out — does `agy` silently start without the prefix (violating `#SYS-SOFT-LAUNCH` loud-warning rule) or fail loudly?
     - What if `agy` is invoked with `--sandbox`? Can a `SessionStart` hook even read `<lane>` or run `vibe` inside `--sandbox`?
     - What if `agy` is invoked with `-c` / `--continue` / `-r` / `--resume`? Does `SessionStart` re-fire on resumed conversations (duplicating or invalidating the cached prefix!)?
     - What if `agy` spawns a child subagent (`invoke_subagent`)? Does `SessionStart` fire in subagents or only root? Does `--agent` propagate?
   - Check custom main agent (`--agent`) failure modes:
     - Does `--agent` strip Antigravity's built-in system prompt, tools, or subagents (`research`, `self`, `image-generator`)?
     - Does `--agent` break when the user passes their own `--agent`?
   - Check Windows specifics:
     - `\\?\` verbatim prefixes in `--add-dir`, hook command JSON escaping (backslashes in Windows paths!), `PATHEXT` / `.exe` resolution.
   - Check stealth overrides (`vibe user override init --stealth`):
     - In a stealth-override repo (no `vibe.toml` in repo), `wt_exec.rs` loads `carrier_file(&stealth_root)`. How does consent & carrier placement behave?

4. **Do-Nothing / Counter-Argument Check (per `neon-audit.md`):**
   - Present the strongest concrete counter-argument against building a custom `agy` prefix carrier right now (e.g., if `SessionStart` hook or `--agent` hasn't been live-verified on an authenticated `agy 1.5.27` turn yet, what is the risk of shipping an unverified carrier vs gating implementation on a 10-second live spike first?).

## Deliverable Format
Write `/data/git/vibevm/campaigns/agy-prefix-2026-12/audit/raw/cold-skeptic.md` with:
1. Top risks & failure modes ranked `CRITICAL` / `HIGH` / `MED` / `LOW`, each with concrete scenario, evidence (`observed` / `assumed` / `unknown`), and required mitigation.
2. Specific check of `agy` customization-discovery rules for `--add-dir` (hooks, agents, rules, CAS store root).
3. Concrete counter-argument & go/hold gating conditions before Mode 2 / Mode 3.

When done, report concise summary via `worker_done`.
Placement: this machine (local), the user named it.
