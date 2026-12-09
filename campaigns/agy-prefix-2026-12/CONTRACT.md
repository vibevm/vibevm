# Product Contract — `agy-prefix-2026-12`

Date: 2026-12-09
Baseline SHA: `dfeac84f70d6e83aaa0257780a16f05a0b984b5d` (`main`)
Verified `agy` binary: `/home/olegchir/.local/bin/agy`, version `1.5.27` (`sha256: fc82b2d1a2bd7e70eca6aca6e77094cc05026be44ded2de33019f5cb5749ae10`)
Status: **FROZEN (Owner Selections Recorded, Architectural Gate Cleared 2026-12-09)**

---

## 1. Frozen Owner Selections (Verbatim)

Owner response (2026-12-09):
> «1) согласен + сделать второй механизм, и переключалку между ними 2) согласен 3) сразу тделай нормально на уровне поддержки со всеми остальными 4) удали вообще gemini это легаси 5) полная проекция»
> «agy уже авторизован на этом пользователе, делай что нужно, лежит в /home/olegchir/.local/bin/agy»

Earlier owner directive (2026-12-09):
> «кастомный --agent больше не оплачивается в 4х кратном размере. Но ты все равно сохрани эту фичу, только настройка должна называться как-то типа use_prefix. Вдруг Гугл в будущем снова сделает эту дичь. Можно кстати сделать эту настройку на всех агентах сразу - по-умолчанию она true, но можно отключать по какой-то причине»

| Fork | Owner Selection | Frozen Contract |
|---|---|---|
| **D1** | **Both `hook` (default) and `agent` carriers + switcher** | Support **two** live-verified zero-repo-mutation `agy` carriers selected via `AgyCarrierMode` (`"hook"` default \| `"agent"`), selectable via CLI `--agy-carrier <hook\|agent>` > user `~/.vibe/config.toml` `[system_prompt.harness.agy] carrier` > project `vibe.toml` `[system_prompt.harness.agy] carrier` > built-in `"hook"`. Pin `AGY_VERIFIED_VERSION = "1.5.27"`. |
| **D2** | **Universal `use_prefix` across ALL harnesses (`D2-A`)** | User-only `~/.vibe/config.toml` (`UserConfig::load_own()`, NEVER in project `vibe.toml` or `site_profile.rs`): `[system_prompt] use_prefix = true` (default `true`) and `[system_prompt.harness.<kind>] use_prefix = true\|false` for all 7 `HarnessKind`s (`claude`, `codex`, `opencode`, `qwen`, `hermes`, `pi`, `agy`). Precedence: CLI `--use-prefix` / `--no-prefix` (one-shot before `--`, mutually exclusive) > user `[system_prompt.harness.<kind>].use_prefix` > user `[system_prompt].use_prefix` > built-in `true`. Plus `vibe show config` visibility (preserving default text rendering when all defaults hold) and safe `default_path()` + `save_to()` helper. |
| **D3** | **Full first-class default `delivery = "launch"` (`D3-A`)** | `HarnessTable::default().delivery("agy") == HarnessDelivery::Launch` (on par with Claude, Codex, OpenCode, Qwen). When `use_prefix` resolves to `false`, ALL surfaces (`vibe prompt flags`, `vibe agent`, `vibe wt exec`, Ctrl-E picker) cleanly suppress prefix injection and run classic `read` mode without creating carriers. |
| **D4** | **Full retirement of legacy `gemini` (`D4-B`)** | Remove `ExecAgent::Gemini` (replacing with `HarnessKind::Agy` so `wt exec` and Ctrl-E picker match `HarnessKind::ALL` 1-to-1), remove `AgentId::Gemini`, and remove `"gemini"` preset from `vibe-app`. **KEEP `EntrypointFile::Gemini` and `GEMINI.md` 100% untouched** (`agy` reads `GEMINI.md` natively). |
| **D5** | **Full projection + `CondAgent::Agy` (`D5-B`)** | Add `Agent::Agy` (`"agy"`) to `vibe-agent-projection` (JSON `mcpServers`, user MCP `~/.gemini/config/mcp_config.json`, `supports_project_scope() == false`, `supports_skill() == true`, user skills `~/.gemini/config/skills/<name>/SKILL.md`, project skills `<project>/.agents/skills/<name>/SKILL.md`, detection, `all` group), add `CondAgent::Agy` (`when = "agent:agy"`) to `vibe-specdoc`, add `"agy"` to `vibe-secrets` `REFERENCE_HARNESSES` (`reference_binding = false`). |

---

## 2. Live Qualification Evidence (`agy 1.5.27`, Observed 2026-12-09)

All empirical checks executed against `/home/olegchir/.local/bin/agy` (`1.5.27`) in disposable `/tmp` fixtures with zero repo mutation:

1. **Hook mechanism (`carrier = "hook"`, default):**
   - Single unchunked 348,788-byte `systemMessage` step was truncated by `agy 1.5.27` at 43,813 chars (`"...output was truncated because it was too long"`).
   - **Chunking fix verified live:** Splitting the same 348,788-byte UTF-8 payload into line-aligned chunks `<= 24,000` UTF-8 bytes inside `{"injectSteps": [{"systemMessage": {"systemMessage": chunk}}, ...]}` delivered **all three markers (`CHUNK_111 CHUNK_222 CHUNK_333`) 100% intact** with zero error.
   - **Exact-once resume verified live:** `SessionStart` stdin carries both `conversationId` and `rootConversationId`; resuming via `--conversation <id>` yielded `HOOK_RESUME_COUNT=1` (did NOT re-fire or duplicate).
   - **Child isolation (`#SYS-WORKER-EXCLUSION`):** `vibe prompt agy-hook` reads hook stdin JSON and emits `{}` whenever `conversationId` or `rootConversationId` is missing or `conversationId != rootConversationId`.
   - **Carrier layout:** Runtime dir `<settings>/runtime/agy/<hash>/.agents/hooks.json` invoking validated absolute `std::env::current_exe()` (`<vibe> prompt agy-hook --lane <lane_path>`), passed to `agy` via `--add-dir <carrier_dir>`. Preflight checks lane readability before launch. Does not conflict with user's `--agent`.
2. **Custom main-agent mechanism (`carrier = "agent"`):**
   - `<settings>/runtime/agy/<hash>/.agents/agents/vibe-boot.md` with YAML frontmatter (`name: vibe-boot`, `description`, `mainAgent: true`, `subagent: false`, `inheritMcp: true`, explicit verified 14-tool list: `read_file, edit_file, write_file, run_command, manage_task, search_web, ask_question, update_steps, invoke_subagent, define_subagent, manage_subagents, send_message, schedule, run_workflow`) and the composed `AGENT-LANE.md` body.
   - Launched via `--add-dir <carrier_dir> --agent vibe-boot`.
   - **349,919-byte body with `# H1` headings verified live:** returned `AG_H1_111 AG_H1_222 AG_H1_333` intact; toolset check verified all 14 tools active (note: wildcard `"*"` is rejected by `agy 1.5.27` with `tool "*" not found in registry`, so explicit tool list is mandatory).
   - **Conflict rule:** When `carrier = "agent"` is active and delivering, refuse user's own `--agent` / `--agent=...` flag cleanly (soft-launch / `use_prefix = false` / `read` skips conflict check).
3. **Full projection paths verified live on `/home/olegchir/.gemini/config/` & builtin docs:**
   - User MCP config: `~/.gemini/config/mcp_config.json` (`ConfigFormat::Json`, section `"mcpServers"`).
   - Project MCP config: unsupported (`supports_project_scope() == false`, per `docs/mcp_servers.md` & `agy mcp add --help`).
   - User skills root: `~/.gemini/config/skills/` (`SKILL.md` under `<name>/SKILL.md`).
   - Project skills root: `<project>/.agents/skills/` (`SKILL.md` under `<name>/SKILL.md`).
4. **`vibe-app` preset `"agy"`:**
   - `command: "agy"`, `interactive: &["-i={prompt}"]`, `unattended: &["-p={prompt}"]` (verified live that `agy 1.5.27` requires `=` attachment for `-i`/`-p`).
5. **`vibe worktree exec agy` store access:**
   - Grants external `vibedeps` store roots via separate `--add-dir <store_root>` arguments + `VIBE_VIBEDEPS_STORE_ROOT` (opt-out `--no-store-access`), completely orthogonal to `use_prefix` / `<carrier_dir>`.

---

## 3. Closed Vocabulary (Exact Spellings Across Specs, Code, Tests)

- `AgentId::Agy` (`"agy"`, `harness: Some("agy")`, `projection: Some("agy")`, `preset: Some("agy")`, `specdoc: Some("agy")`, `reference_binding: false`)
- `HarnessKind::Agy` (`"agy"`)
- `Agent::Agy` (`"agy"`)
- `CondAgent::Agy` (`"agy"`, `when = "agent:agy"`)
- `AgyCarrierMode`: `"hook"` (default) \| `"agent"`
- User config (`~/.vibe/config.toml`): `[system_prompt] use_prefix: Option<bool>`, `[system_prompt.harness.<kind>] use_prefix: Option<bool>` (and `carrier: Option<AgyCarrierMode>` on `agy`)
- Project manifest (`vibe.toml`): `[system_prompt.harness.agy] delivery: Option<HarnessDelivery>, carrier: Option<AgyCarrierMode>` (NEVER `use_prefix`!)
- CLI one-shot flags (before `--`): `--use-prefix`, `--no-prefix`, `--agy-carrier <hook|agent>`
- Hook helper subcommand: `vibe prompt agy-hook --lane <path>`
- Verified version pin: `AGY_VERIFIED_VERSION = "1.5.27"`
