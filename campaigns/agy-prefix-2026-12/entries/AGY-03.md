# AGY-03 — `HarnessKind::Agy`, Dual Carriers (`hook` + `agent`), Pure Dry-Run Planner & Shared `use_prefix` Policy (`vibe-workspace`)

Outcome: `HarnessKind::Agy` (`"agy"`, `AGY_VERIFIED_VERSION = "1.5.27"`) is integrated into `vibe-workspace::system_prompt` with a pure dry-run carrier planner + materialized dual carriers (`hook` default with 24,000-byte chunking + `rootConversationId` worker exclusion, `agent` alternate with verified 14-tool frontmatter), carrier switcher, and one shared pure `resolve_effective_delivery` / `resolve_use_prefix` policy for all 7 harnesses.
Write:   `crates/vibe-workspace/src/system_prompt.rs`, `crates/vibe-workspace/src/system_prompt/**`, `crates/vibe-workspace/tests/agent_vocabulary.rs`
Check:   `bash tools/cargo-test-ran.sh -p vibe-workspace --lib agy:: && bash tools/cargo-test-ran.sh -p vibe-workspace --test agent_vocabulary && cargo test -p vibe-workspace`
State:   accepted 74704ba9b
Note:    Depends on: AGY-01. Parallel with: AGY-02. Spec: `spec://org.vibevm.core/vibevm/common/PROP-076#SYS-AGY`, `#SYS-USER-USE-PREFIX`, `#SYS-WORKER-EXCLUSION`.

## Required Implementation Details

1. **Conform 600-line budget:** `crates/vibe-workspace/src/system_prompt/harness.rs` is already **590 lines**! Put ALL new Agy types, version verdict, chunker, hook protocol, carrier planner/writer, and shared policy functions in **NEW `crates/vibe-workspace/src/system_prompt/agy.rs`** (and put new notes in `harness/notes.rs`) so `harness.rs` stays strictly `< 600` lines!

2. **`crates/vibe-workspace/src/system_prompt/harness.rs` & `harness/{notes,tests,workers}.rs` & `system_prompt.rs`:**
   - Add `HarnessKind::Agy` to `HarnessKind` and `HarnessKind::ALL` (7 kinds total).
   - `as_str() -> "agy"`, `parse("agy") -> Some(HarnessKind::Agy)`, `parse("gemini") -> None` (preserve negative `"gemini"` tests!).
   - `base_package()` -> `None`.
   - `conflicting_flags()` -> `&[]` for `Agy` (carrier-mode-specific conflicts come from `agy::conflicting_flags(mode)` returning `&["--agent"]` for `Agent` and `&[]` for `Hook`).
   - Add `pub agy: Option<&'a AgyCarrierPlan>` to `LaunchInputs` and handle `HarnessKind::Agy` in `launch_flags(...)`:
     - `Some(plan)` → `flags = plan.launch_flags()`, concise note from `harness/notes.rs` naming `hook` vs `agent` carrier.
     - `None` → empty flags + `no_slot_note`.
   - Re-export `agy` items cleanly from `system_prompt.rs`.

3. **NEW `crates/vibe-workspace/src/system_prompt/agy.rs`:**
   - Constants:
     - `pub const AGY_VERIFIED_VERSION: &str = "1.5.27";`
     - `const AGY_HOOK_CHUNK_MAX_BYTES: usize = 24_000;` (internal — avoids invalid `max_bytes = 0` panic surface on public API!)
     - `pub const AGY_BOOT_AGENT_NAME: &str = "vibe-boot";`
     - `pub const AGY_BOOT_AGENT_TOOLS: &[&str] = &["read_file", "edit_file", "write_file", "run_command", "manage_task", "search_web", "ask_question", "update_steps", "invoke_subagent", "define_subagent", "manage_subagents", "send_message", "schedule", "run_workflow"];`
   - `pub fn agy_carrier_verdict(reported: &str) -> CarrierVerdict`: accepts bare `"1.5.27"` or `"agy 1.5.27"` (trimmed first line), returning `Verified` / `Unverified` / `Unknown`.
   - `pub fn conflicting_flags(mode: AgyCarrierMode) -> &'static [&'static str]`: `Hook => &[]`, `Agent => &["--agent"]`.
   - **Chunker & Hook Protocol:**
     - `pub fn chunk_lane_for_hook(lane: &str) -> Vec<String>`: line-aligned UTF-8 chunker using `AGY_HOOK_CHUNK_MAX_BYTES`; splits lines longer than `24_000` bytes safely on UTF-8 char boundaries (`chunks.concat() == lane` guaranteed!).
     - `pub fn build_agy_hook_stdout(stdin_json: &str, lane_bytes: &str) -> Result<String>`: parses `conversationId` and `rootConversationId` (both non-empty strings); if either is missing/empty OR `conversationId != rootConversationId`, returns `Ok("{}".to_owned())` (`#SYS-WORKER-EXCLUSION`, fail-closed); otherwise serializes `{"injectSteps":[{"systemMessage":{"systemMessage": chunk}}, ...]}` via `serde_json`.
   - **Pure Dry-Run Carrier Planner + Safe Materializer (per Gate F #4):**
     - `#[derive(Debug, Clone, PartialEq, Eq)] pub struct AgyCarrierPlan { pub mode: AgyCarrierMode, pub carrier_dir: PathBuf, pub hook_command: Option<String> }`
       - `pub fn launch_flags(&self) -> Vec<String>`:
         - `Hook` → `vec!["--add-dir", carrier_dir]`
         - `Agent` → `vec!["--add-dir", carrier_dir, "--agent", AGY_BOOT_AGENT_NAME]`
     - `pub fn plan_agy_carrier(settings_dir: &Path, mode: AgyCarrierMode, vibe_exe: &Path, lane_path: &Path, lane_bytes_for_agent_digest: Option<&str>) -> Result<AgyCarrierPlan>`:
       - Validates `settings_dir` is absolute with no `ParentDir`, and `vibe_exe` & `lane_path` are valid UTF-8.
       - Fingerprints deterministically with SHA-256 (`16` hex chars) over `(mode, vibe_exe, lane_path)` for `Hook` or `(mode, lane_bytes_digest)` for `Agent`, yielding `carrier_dir = settings_dir.join("runtime").join("agy").join(format!("{}-{}", mode.as_str(), hex))`.
       - Computes `hook_command` via pure testable `pub fn format_hook_command(vibe_exe: &Path, lane_path: &Path, windows: bool) -> Result<String>` (POSIX single-quote escaping on Unix; `cmd /c` safe quoting on Windows; NEVER interpolates repo text!).
       - Writes **ZERO** files (100% pure — safe for `--dry-run` and `vibe prompt flags`!).
     - `pub fn materialize_agy_carrier(plan: &AgyCarrierPlan, settings_dir: &Path, lane_bytes: &str) -> Result<()>`:
       - Verifies `plan.carrier_dir` is strictly contained under `settings_dir.join("runtime").join("agy")` (never inside a repo checkout or vibedeps store, refuses symlinks on carrier dir!).
       - `Hook`: creates `<carrier_dir>/.agents/`, writes `hooks.json` (`{"vibe-boot":{"enabled":true,"SessionStart":[{"type":"command","command": <hook_command>, "timeout": 15}]}}`), removes `<carrier_dir>/.agents/agents/vibe-boot.md` only inside THIS carrier dir if present.
       - `Agent`: creates `<carrier_dir>/.agents/agents/`, writes `vibe-boot.md` with YAML frontmatter (`name: vibe-boot`, `description: Vibe project boot lane carrier`, `mainAgent: true`, `subagent: false`, `inheritMcp: true`, `tools:` listing all 14 `AGY_BOOT_AGENT_TOOLS`) + `lane_bytes`, removes `<carrier_dir>/.agents/hooks.json` only inside THIS carrier dir if present.
   - **Shared Pure Delivery + `use_prefix` + Carrier Mode Policy (used identically by `prompt flags`, `agent`, `wt exec`):**
     - `#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum PrefixDecisionSource { CliFlag, UserHarness, UserGlobal, Default }`
     - `#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub struct PrefixDecision { pub enabled: bool, pub source: PrefixDecisionSource }`
     - `pub fn resolve_use_prefix(kind: HarnessKind, user_cfg: &SystemPromptUserConfig, cli_override: Option<bool>) -> PrefixDecision`
     - `#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum EffectiveDelivery { Launch, ReadProject, ReadUserDisabled(PrefixDecisionSource) }`
     - `pub fn resolve_effective_delivery(kind: HarnessKind, project_delivery: HarnessDelivery, user_cfg: &SystemPromptUserConfig, cli_use_prefix: Option<bool>) -> EffectiveDelivery`:
       - If `project_delivery == HarnessDelivery::Read` → `EffectiveDelivery::ReadProject` (project `read` ALWAYS stays `read`, even if `use_prefix == true`!).
       - Else check `resolve_use_prefix(...)`: if `!enabled` → `EffectiveDelivery::ReadUserDisabled(source)`, else `EffectiveDelivery::Launch`.
     - `#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum CarrierModeSource { CliFlag, UserConfig, ProjectManifest, Default }`
     - `pub fn resolve_agy_carrier_mode(manifest: Option<&Manifest>, user_cfg: &SystemPromptUserConfig, cli_override: Option<AgyCarrierMode>) -> (AgyCarrierMode, CarrierModeSource)`

4. **Tests:**
   - Unit tests inside `agy.rs` (`mod tests`, matched by `agy::`): 350 KB UTF-8 + Cyrillic + 50 KB single-line chunking, `build_agy_hook_stdout` matching/mismatched/missing IDs, `plan_agy_carrier` purity (creates zero files!) + `materialize_agy_carrier` for `Hook` and `Agent` + containment refusal, POSIX & Windows quoting with spaces/quotes, `resolve_effective_delivery` & `resolve_agy_carrier_mode` across all combinations (including project `read` + user `use_prefix = true` → `ReadProject`!).
   - Update `tests/agent_vocabulary.rs`, `constraints/tests.rs`, `harness/tests.rs` for 7 `HarnessKind`s (preserving negative `"gemini"` tests!).

## Explicit Constraints
- Zero edits outside `Write` area. Keep `harness.rs` and every modified file strictly under conform's 600-line budget.
- Run `cargo fmt --check`, `cargo xtask fs-guard check`, `cargo xtask conform check`, and `Check` command before committing.
