# AGY-02 — Full `Agent::Agy` Projection (`vibe-agent-projection`, `vibe-mcp`, `vibe-lifecycle`)

Outcome: `Agent::Agy` (`"agy"`) is a first-class projection agent targeting `~/.gemini/config/mcp_config.json` (JSON `mcpServers`, stdio + Streamable HTTP `url`, user-scope only), `~/.gemini/config/skills/<name>/SKILL.md`, and `<project>/.agents/skills/<name>/SKILL.md`, included in `Agent::ALL` (`"all"`) with real `presence_markers` detection, injected-home helpers, and MCP/lifecycle parity; `"gemini"` remains rejected.
Write:   `crates/vibe-agent-projection/**`, `crates/vibe-mcp/**`, `crates/vibe-lifecycle/**`
Check:   `bash tools/cargo-test-ran.sh -p vibe-agent-projection --lib agy_ && bash tools/cargo-test-ran.sh -p vibe-mcp --lib agy_ && cargo test -p vibe-agent-projection -p vibe-mcp -p vibe-lifecycle`
State:   accepted e9627a82b
Note:    Depends on: AGY-01. Parallel with: AGY-03. Spec: `spec://org.vibevm.core/vibevm/common/PROP-076#SYS-AGY`, `spec://org.vibevm.core/vibevm/modules/vibe-mcp/PROP-015#AGENT-SET`.

## Required Implementation Details

1. **`crates/vibe-agent-projection/src/agents.rs`:**
   - Add `Agent::Agy` to `Agent` enum and `Agent::ALL` (9 agents total; update doctest `assert_eq!(Agent::parse_filter("all").unwrap().len(), 9)`).
   - `id()`: `Agent::Agy => AgentId::Agy`.
   - `as_str()`: `Agent::Agy => "agy"`.
   - `parse_filter()`: update unknown-agent error hint to include `agy`; accept `"agy"`, keep `"gemini"` rejected (preserve negative `"gemini"` test!).
   - `config_format()`: `ConfigFormat::Json`.
   - `mcp_section_key()`: `"mcpServers"`.
   - `supports_project_scope()`: `false` (Antigravity MCP is user-global `~/.gemini/config/mcp_config.json` or plugin-bundled; no project `.mcp.json`).
   - `supports_skill()`: `true`.
   - `build_mcp_entry_for(windows)`: standard stdio JSON `{"command": ..., "args": [...]}` matching Claude/Cursor/Qwen (`docs/mcp_servers.md:33-57`).
   - Detection (`presence_markers` / `host_marker` / `host_present` / `is_present`): follow the exact real detection path in `agents.rs` checking `~/.gemini/antigravity-cli` and `~/.gemini/config` (never breaking isolated temp-home tests!).

2. **`crates/vibe-agent-projection/src/agents/ambient_paths.rs` & `home_paths.rs`:**
   - `config_path_with_dirs`:
     - Explicit injected native directory policy: if `scope == Scope::User` and `directories.native.get(&Agent::Agy)` is `Some(dir)` (already validated absolute & no `ParentDir`), return `Ok(Some(dir.join("mcp_config.json")))` (matching `Pi`!).
     - `(Agent::Agy, Scope::Project) => Ok(None)`.
     - `(Agent::Agy, Scope::User) => Ok(Some(home.join(".gemini").join("config").join("mcp_config.json")))`.
   - `skills_root` / `skill_path`:
     - `(Agent::Agy, Scope::Project) => Ok(project_root.map(|p| p.join(".agents").join("skills")))` (shared `.agents/skills` target with Codex/Pi, verified in `agy-customizations/SKILL.md:49-51`).
     - `(Agent::Agy, Scope::User) => Ok(Some(home.join(".gemini").join("config").join("skills")))` (verified on `/home/olegchir/.gemini/config/skills/`).
   - `home_paths.rs`:
     - `user_skills_root_from_home`: `Agent::Agy => Some(home.join(".gemini").join("config").join("skills"))`.
     - `skills_root_with_dirs` & `skill_path_with_dirs`: handle both `Scope::Project` and `Scope::User` cleanly.
   - Add `agy_` unit tests in `vibe-agent-projection` covering: MCP user path, `Scope::Project` MCP returning `Ok(None)`, user & project skill paths, injected native dir override & relative-path refusal, `presence_markers` detection, `"gemini"` rejection, and `vocabulary_tests.rs`.

3. **`crates/vibe-mcp/**`:**
   - `crates/vibe-mcp/src/pkg_servers.rs`:
     - Stdio entry arm: standard `{"command": ..., "args": [...], "env": ...}` for `Agent::Agy`.
     - **`remote_entry_payload` arm (per Gate F #3):** Antigravity CLI (`docs/mcp_servers.md:41-43,59-67`) natively supports Streamable HTTP remote MCP with `{"url": "<endpoint>"}` (and optional `"headers": {...}` when headers are present). Implement this exact JSON payload for `Agent::Agy` and add dedicated `agy_remote_entry_payload` + `agy_stdio_install_uninstall_roundtrip` unit tests (testing injected home, preserving existing servers, and verifying project skills in shared `.agents/skills` do not clobber unrelated skills)!
   - Update remaining exhaustive `Agent` arms in `crates/vibe-mcp/src/install.rs` and `crates/vibe-mcp/tests/agents.rs`.

4. **`crates/vibe-lifecycle/**`:**
   - Per Gate F #3: `deploy/plugin/client.rs` and `deploy/skill/client.rs` match their own closed deployment-client enums — do **NOT** invent an unqualified native plugin client; verify `client_vocabulary_tests.rs` passes cleanly and update only if an exhaustive `Agent` match requires `Agent::Agy`.

## Explicit Constraints
- Zero edits outside `Write` area. Keep every modified file strictly under conform's 600-line budget.
- Run `cargo fmt --check`, `cargo xtask fs-guard check`, `cargo xtask conform check`, and `Check` command before committing.
