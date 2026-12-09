##subagent-quiet-clause

# Bounded Executor Packet — `AGY-02`

Input boundary: `bounded-packet` — read ONLY this packet, `/data/git/vibevm/campaigns/agy-prefix-2026-12/entries/AGY-02.md`, `/data/git/vibevm/campaigns/agy-prefix-2026-12/CONTRACT.md`, and the exact files inside your `Write` area below. Do NOT load the full boot lane, do NOT spawn subagents, and do NOT run `git push` or regenerate `specmap.json`.

## Task
Implement entry **`AGY-02`** in full on branch `agy-prefix/AGY-02` (checked out in your worktree `vibevm-builder-7` from `main` after `AGY-01`).

Read `/data/git/vibevm/campaigns/agy-prefix-2026-12/entries/AGY-02.md` completely and execute every numbered requirement verbatim:
1. `crates/vibe-agent-projection/src/agents.rs`:
   - Add `Agent::Agy` to `Agent` and `Agent::ALL` (9 agents; update doctest count 8 -> 9).
   - `id() => AgentId::Agy`, `as_str() => "agy"`, `config_format() => ConfigFormat::Json`, `mcp_section_key() => "mcpServers"`, `supports_project_scope() => false`, `supports_skill() => true`.
   - `parse_filter()`: accept `"agy"`, update error hint to include `agy`, keep `"gemini"` rejected (preserve negative `"gemini"` test!).
   - `build_mcp_entry_for(windows)`: standard stdio `{"command": ..., "args": [...]}`.
   - Detection (`presence_markers` / `host_marker` / `host_present` / `is_present`): follow the real detection path in `agents.rs` checking `~/.gemini/antigravity-cli` and `~/.gemini/config` without breaking isolated temp-home tests.
2. `crates/vibe-agent-projection/src/agents/ambient_paths.rs` & `home_paths.rs`:
   - `config_path_with_dirs`: explicit injected `directories.native.get(&Agent::Agy)` → `directory.join("mcp_config.json")` (absolute, no `ParentDir`, matching `Pi`); `(Agent::Agy, Scope::Project) => Ok(None)`; `(Agent::Agy, Scope::User) => Ok(Some(home.join(".gemini").join("config").join("mcp_config.json")))`.
   - `skills_root` / `skill_path`: `(Agent::Agy, Scope::Project) => Ok(project_root.map(|p| p.join(".agents").join("skills")))` (shared with Codex/Pi); `(Agent::Agy, Scope::User) => Ok(Some(home.join(".gemini").join("config").join("skills")))`.
   - `home_paths.rs`: `user_skills_root_from_home`: `Agent::Agy => Some(home.join(".gemini").join("config").join("skills"))`; pure `skills_root_with_dirs` & `skill_path_with_dirs` work for both scopes.
   - Add `agy_` unit tests (MCP user path, project scope `Ok(None)`, user/project skill paths, injected native dir + relative-path refusal, `presence_markers`, `"gemini"` rejected, `vocabulary_tests.rs`).
3. `crates/vibe-mcp/**`:
   - `crates/vibe-mcp/src/pkg_servers.rs`: stdio arm + `remote_entry_payload` arm emitting Streamable HTTP `{"url": "<endpoint>"}` (with optional `"headers"` if headers are present, matching `docs/mcp_servers.md:41-43,59-67`).
   - Update exhaustive `Agent` arms in `install.rs` and `tests/agents.rs`.
   - Add `agy_` unit tests covering `agy_remote_entry_payload`, `agy_stdio_install_uninstall_roundtrip` (injected home, preserves existing servers, shared `.agents/skills` leaves unrelated skills untouched).
4. `crates/vibe-lifecycle/**`:
   - Do NOT invent an unqualified native plugin client (`deploy/{plugin,skill}/client.rs` have their own closed enums); verify `client_vocabulary_tests.rs` passes cleanly and update only if an exhaustive `Agent` arm requires `Agent::Agy`.

## Strict Write Area
ONLY touch files in:
- `crates/vibe-agent-projection/**`
- `crates/vibe-mcp/**`
- `crates/vibe-lifecycle/**`

Keep every modified file strictly under conform's 600-line budget.

## Required Gates Before Commit
1. `cargo fmt -p vibe-agent-projection -p vibe-mcp -p vibe-lifecycle -- --check`
2. `bash tools/cargo-test-ran.sh -p vibe-agent-projection --lib agy_`
3. `bash tools/cargo-test-ran.sh -p vibe-mcp --lib agy_`
4. `cargo test -p vibe-agent-projection -p vibe-mcp -p vibe-lifecycle`
5. `cargo clippy --no-deps -p vibe-agent-projection -p vibe-mcp -p vibe-lifecycle --tests -- -D warnings`
6. `cargo xtask fs-guard check`
7. `cargo xtask conform check`

## Commit Rule
Create ONE clean human-authored Conventional Commit (NO `Co-authored-by`, NO AI mention, NO push) on `agy-prefix/AGY-02`:
`feat(projection): add full Agent::Agy MCP and skill projection`
Report commit SHA, test counts, and gate results via `worker_done`.
Placement: this machine (local), the user named it.
