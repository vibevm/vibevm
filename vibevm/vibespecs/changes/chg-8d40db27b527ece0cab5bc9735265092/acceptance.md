# Acceptance — `chg-8d40db27b527ece0cab5bc9735265092`

Every criterion below MUST be witnessed by automated tests (plus live `agy 1.5.27` smoke on the built `vibe` binary) before closing this change:

1. **Identity & Legacy Gemini Retirement:**
   - `AgentId::Agy` exists with `harness = Some("agy")`, `projection = Some("agy")`, `preset = Some("agy")`, `specdoc = Some("agy")`, `reference_binding = false`.
   - `AgentId::Gemini`, `ExecAgent::Gemini`, and `vibe-app` preset `"gemini"` are completely removed; `HarnessKind::parse("gemini") == None`, `Agent::parse_filter("gemini").is_err()`, `vibe wt exec gemini` is rejected.
   - `EntrypointFile::Gemini` and `GEMINI.md` managed redirect generation and `vibe check` pass completely unchanged.
   - `vibe-secrets` `REFERENCE_HARNESSES` matches `AGENTS[*].harness` cleanly.
2. **Universal User-Only `use_prefix`:**
   - `~/.vibe/config.toml` accepts `[system_prompt] use_prefix = true|false` and `[system_prompt.harness.<kind>] use_prefix = true|false` for all 7 harnesses (`claude`, `codex`, `opencode`, `qwen`, `hermes`, `pi`, `agy`) and rejects unknown keys (`deny_unknown_fields`).
   - Project `vibe.toml` and `site_profile.rs` reject `use_prefix` as an unknown field.
   - Precedence: CLI `--use-prefix` / `--no-prefix` (before `--`, mutually exclusive) > user `[system_prompt.harness.<kind>].use_prefix` > user `[system_prompt].use_prefix` > `true`.
   - When effective `use_prefix == false`, `vibe prompt flags`, `vibe agent`, and `vibe wt exec` (including `--dry-run --json` and Ctrl-E picker) emit zero prefix flags/env and create zero carrier files for EVERY harness.
   - `vibe show config` preserves default human output when all `use_prefix` values are default and surfaces explicit overrides in human and JSON output.
3. **`agy` Dual Carriers (`hook` + `agent`) & Switcher:**
   - Default `HarnessTable::default().delivery("agy") == HarnessDelivery::Launch`; default `AgyCarrierMode::Hook`.
   - `vibe prompt agy-hook --lane <path>` chunks a >310 KB UTF-8 lane into line-aligned `<= 24,000`-byte `injectSteps.systemMessage` objects on stdout when `conversationId == rootConversationId`, and outputs `{}` when `conversationId != rootConversationId` or either ID is absent.
   - `carrier = "hook"` builds `<settings>/runtime/agy/<hash>/.agents/hooks.json` using `current_exe()` and passes `--add-dir <carrier_dir>`; does not conflict with user `--agent`.
   - `carrier = "agent"` builds `<settings>/runtime/agy/<hash>/.agents/agents/vibe-boot.md` with verified 14-tool frontmatter + lane body and passes `--add-dir <carrier_dir> --agent vibe-boot`; refuses conflicting user `--agent` when delivering, never refuses on `read` / `--no-prefix`.
   - Switcher precedence verified: CLI `--agy-carrier` > user `[system_prompt.harness.agy].carrier` > project `[system_prompt.harness.agy].carrier` > `hook`.
   - `vibe wt exec agy` passes `--add-dir <store_root>` + `VIBE_VIBEDEPS_STORE_ROOT` separately from `<carrier_dir>`, honoring `--no-store-access` independently of `--no-prefix`.
4. **Full Projection (`vibe-agent-projection` + `vibe-specdoc`):**
   - `Agent::Agy` (`"agy"`) resolves user MCP `~/.gemini/config/mcp_config.json` (`mcpServers` JSON), `supports_project_scope() == false`, user skills `~/.gemini/config/skills/`, project skills `<project>/.agents/skills/`, joins `Agent::ALL` (`"all"`), and passes `vibe mcp` + `vibe-lifecycle` vocabulary/round-trip tests.
   - `CondAgent::Agy` (`when = "agent:agy"`) parses, renders, and round-trips in `vibe-specdoc`.
5. **Gates & Live Verification:**
   - `cargo fmt --all -- --check` (on all touched crates), `cargo test` across all affected crates, `cargo clippy`, Windows (`x86_64-pc-windows-gnu`) cross-check, `vibe check`, `cargo xtask fs-guard check`, `cargo xtask conform check`, `cargo xtask specmap`, `vibe change check chg-8d40db27b527ece0cab5bc9735265092`.
   - Live smoke against `/home/olegchir/.local/bin/agy` (`1.5.27`) with the built `vibe` binary proving both `hook` and `agent` carriers and `--no-prefix` fallback end-to-end!
