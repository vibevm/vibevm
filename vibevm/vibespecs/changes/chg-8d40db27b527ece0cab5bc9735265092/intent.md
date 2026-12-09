# Intent — Antigravity CLI (`agy`) Cache-Stable Prefix, Universal `use_prefix`, Full Projection & Legacy Gemini Retirement

Change ID: `chg-8d40db27b527ece0cab5bc9735265092`
Campaign: `campaigns/agy-prefix-2026-12`
Contract: `campaigns/agy-prefix-2026-12/CONTRACT.md`

## Why

1. **Antigravity CLI (`agy 1.5.27`)** is an active primary harness on developer machines, while legacy `@google/gemini-cli` (`gemini`) is unused and inconsistently scattered across `AgentId`, `vibe-app` presets, and `vibe wt exec`.
2. `agy` natively reads `GEMINI.md` and `AGENTS.md`, but caps individual rule files at 24,000 bytes and aggregate rules at 20,000 tokens, so it cannot load a full ~310 KB `AGENT-LANE.md` through rules.
3. Users need a **universal, user-owned `use_prefix` toggle across all harnesses** in `~/.vibe/config.toml` (default `true`) so any harness's prefix injection can be disabled per-user without editing repository `vibe.toml` files (e.g., if a vendor reintroduces higher prefix billing or breaks carrier behavior).

## What Changes

1. **First-class `agy` identity, manifest, harness & preset:**
   - Add `AgentId::Agy`, `HarnessKind::Agy` (`"agy"`, default `delivery = "launch"`, verified pin `AGY_VERIFIED_VERSION = "1.5.27"`), `HarnessTable.agy`, `vibe-app` preset `"agy"` (`command = "agy"`, `interactive = ["-i={prompt}"]`, `unattended = ["-p={prompt}"]`), and `"agy"` in `vibe-secrets` `REFERENCE_HARNESSES` (`reference_binding = false`).
2. **Two live-verified zero-repo-mutation `agy` carriers with switcher (`AgyCarrierMode`):**
   - `hook` (default): runtime carrier dir `<settings>/runtime/agy/<hash>/.agents/hooks.json` (`SessionStart` invoking validated `current_exe()` `vibe prompt agy-hook --lane <path>`), chunking the lane into `<= 24,000`-byte UTF-8 line-aligned `injectSteps.systemMessage` entries and enforcing `#SYS-WORKER-EXCLUSION` (`conversationId == rootConversationId`). Launched via `--add-dir <carrier_dir>`.
   - `agent` (alternate): runtime carrier dir `<settings>/runtime/agy/<hash>/.agents/agents/vibe-boot.md` (`mainAgent: true`, `subagent: false`, `inheritMcp: true`, explicit verified 14-tool roster) + lane body, launched via `--add-dir <carrier_dir> --agent vibe-boot` (refusing conflicting user `--agent`).
   - Switcher precedence: CLI `--agy-carrier <hook|agent>` > user `~/.vibe/config.toml` `[system_prompt.harness.agy].carrier` > project `vibe.toml` `[system_prompt.harness.agy].carrier` > `"hook"`.
3. **Universal user-only `use_prefix` setting across ALL harnesses:**
   - Stored exclusively in user's own `~/.vibe/config.toml` (`UserConfig::load_own()`, never in project `vibe.toml` or `site_profile.rs`): `[system_prompt] use_prefix = true` (default) and `[system_prompt.harness.<kind>] use_prefix = true|false`.
   - One-shot CLI flags `--use-prefix` / `--no-prefix` (mutually exclusive, before `--`) across `vibe prompt flags`, `vibe agent`, and `vibe wt exec`.
   - Shared pure resolution gate: when `use_prefix == false`, all three surfaces cleanly suppress prefix delivery and fall back to classic `read` mode without creating carriers. Surfaced in `vibe show config` when explicitly configured.
4. **Full `agy` projection (`vibe-agent-projection` + `vibe-specdoc`):**
   - Add `Agent::Agy` (`"agy"`, JSON `mcpServers`, user MCP `~/.gemini/config/mcp_config.json`, `supports_project_scope() == false`, `supports_skill() == true`, user skills `~/.gemini/config/skills/`, project skills `<project>/.agents/skills/`, detection, `all` group).
   - Add `CondAgent::Agy` (`when = "agent:agy"`) to `vibe-specdoc`.
5. **Full retirement of legacy `gemini` (`@google/gemini-cli`):**
   - Remove `ExecAgent::Gemini`, `AgentId::Gemini`, and `"gemini"` preset from `vibe-app`, replacing `gemini` with `agy` in `vibe wt exec`, Ctrl-E picker, CLI help, and tests.
   - **Preserve `EntrypointFile::Gemini` and `GEMINI.md` 100% untouched** (`agy` reads `GEMINI.md` natively).
