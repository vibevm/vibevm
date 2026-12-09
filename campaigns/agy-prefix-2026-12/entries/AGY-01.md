# AGY-01 — Core Identities, User `use_prefix`, Manifest `agy`, `vibe-specdoc`, `vibe-secrets` & `vibe-app` Preset

Outcome: `AgentId::Agy`, `CondAgent::Agy`, `REFERENCE_HARNESSES` `"agy"`, `vibe-app` preset `"agy"`, project manifest `[system_prompt.harness.agy]` (`delivery` default `launch`, `carrier = hook|agent`), and user-only `~/.vibe/config.toml` `[system_prompt]` / `[system_prompt.harness.<kind>]` (`use_prefix`, default `true`, plus `agy.carrier`) are implemented; legacy `AgentId::Gemini` and `vibe-app` preset `"gemini"` are removed while `EntrypointFile::Gemini` (`GEMINI.md`) stays untouched.
Write:   `crates/vibe-core/src/agent_ids.rs`, `crates/vibe-core/src/user_config.rs`, `crates/vibe-core/src/user_config/**`, `crates/vibe-core/src/manifest/mod.rs`, `crates/vibe-core/src/manifest/package.rs`, `crates/vibe-core/src/manifest/package/system_prompt.rs`, `crates/vibe-core/src/manifest/package/system_prompt/**`, `crates/vibe-secrets/src/references.rs`, `crates/vibe-secrets/src/references/**`, `crates/vibe-specdoc/src/doc.rs`, `crates/vibe-specdoc/src/xml_doc_tests.rs`, `crates/vibe-app/src/agents/**`
Check:   `bash tools/cargo-test-ran.sh -p vibe-core --lib agy_ && bash tools/cargo-test-ran.sh -p vibe-secrets --lib && bash tools/cargo-test-ran.sh -p vibe-specdoc --lib agy && cargo test -p vibe-core -p vibe-secrets -p vibe-specdoc -p vibe-app`
State:   accepted df073f35c
Note:    Depends on: AGY-00. Spec: `spec://org.vibevm.core/vibevm/common/PROP-076#SYS-AGY`, `#SYS-USER-USE-PREFIX`.

## Required Implementation Details

1. **`crates/vibe-core/src/agent_ids.rs`:**
   - Replace `AgentId::Gemini` with `AgentId::Agy`:
     - Row fields: `harness: Some("agy")`, `projection: Some("agy")`, `preset: Some("agy")`, `specdoc: Some("agy")`, `reference_binding: false`.
   - Keep existing `AgentRow` struct fields and existing lookup methods (`from_harness`, `from_projection`, `from_preset`); do NOT invent unrequested `canonical` or `FromStr`/`from_specdoc` APIs.
   - Update `AGENTS`, discriminants, and tests: assert `from_harness("agy")`, `from_projection("agy")`, `from_preset("agy")`, `AgentId::Agy.row().specdoc == Some("agy")` succeed, AND preserve negative assertions that `"gemini"` returns `None` for all three lookups.
   - Do **NOT** touch `EntrypointFile::Gemini` (`GEMINI.md`) anywhere!

2. **NEW `crates/vibe-core/src/user_config/system_prompt.rs` + minimal wiring in `crates/vibe-core/src/user_config.rs` (respect conform 600-line budget — `user_config.rs` is 586 lines!):**
   - Put ALL new types, methods, and unit tests in `crates/vibe-core/src/user_config/system_prompt.rs` and re-export from `user_config.rs`:
     - `AgyCarrierMode` (`#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]`, `#[serde(rename_all = "kebab-case")]`): `#[default] Hook` (`"hook"`), `Agent` (`"agent"`), with `as_str(&self) -> &'static str` and `FromStr`.
     - `UserHarnessPrefixConfig` (`#[serde(deny_unknown_fields)]`, `Default`): `pub use_prefix: Option<bool>`.
     - `AgyUserHarnessConfig` (`#[serde(deny_unknown_fields)]`, `Default`): `pub use_prefix: Option<bool>`, `pub carrier: Option<AgyCarrierMode>`.
     - `UserHarnessPrefixTable` (`#[serde(deny_unknown_fields)]`, `Default`): explicit fields for all 7 harnesses (`claude`, `codex`, `opencode`, `qwen`, `hermes`, `pi`: `Option<UserHarnessPrefixConfig>`; `agy`: `Option<AgyUserHarnessConfig>`).
     - `SystemPromptUserConfig` (`#[serde(deny_unknown_fields)]`, `Default`):
       - `pub use_prefix: Option<bool>` (global user default; `None` means built-in `true`)
       - `pub harness: UserHarnessPrefixTable`
       - Pure methods: `effective_use_prefix(&self, harness: &str) -> bool` (per-harness > global > `true`), `harness_use_prefix(&self, harness: &str) -> Option<bool>`, `agy_carrier(&self) -> Option<AgyCarrierMode>`, `is_default(&self) -> bool`.
   - Add `#[serde(default, skip_serializing_if = "SystemPromptUserConfig::is_default")] pub system_prompt: SystemPromptUserConfig` to `UserConfig` in `user_config.rs`.
   - Do **NOT** touch `site_profile.rs` (corporate site profile MUST reject `[system_prompt]`) and do **NOT** merge `system_prompt` in `over_site()`.
   - Add `pub fn save_own(&self) -> Result<PathBuf>` in `user_config/system_prompt.rs` (or `impl UserConfig` inside a submodule so `user_config.rs` stays strictly `< 600` lines!) resolving `Self::default_path()` (honoring `VIBEVM_USER_CONFIG` and `VIBE_SETTINGS`) and writing via `Self::save_to(&path)`.
   - Add unit tests prefixed `agy_` verifying: default serialization unchanged, round-trip for global + per-harness `use_prefix` + `agy.carrier`, `deny_unknown_fields` typo rejection, `effective_use_prefix()` precedence across all 7 harnesses, and `save_own()` targeting `VIBEVM_USER_CONFIG`.

3. **`crates/vibe-core/src/manifest/package/system_prompt/harness.rs` + re-exports in `system_prompt.rs`, `package.rs`, `manifest/mod.rs`:**
   - Import `crate::user_config::AgyCarrierMode` and re-export `AgyCarrierMode` and `AgyHarness` publicly through `vibe_core::manifest`.
   - Define `AgyHarness` (`#[serde(deny_unknown_fields)]`, `Default`): `pub delivery: Option<HarnessDelivery>`, `pub carrier: Option<AgyCarrierMode>`.
   - Add `pub agy: Option<AgyHarness>` to `HarnessTable`.
   - `HarnessTable::delivery("agy")` defaults to `HarnessDelivery::Launch`.
   - Add `HarnessTable::agy_carrier(&self) -> Option<AgyCarrierMode>`.
   - Add `agy_` tests in `system_prompt/tests.rs`: `[system_prompt.harness.agy]` defaults to `Launch` + `None` carrier, parses `delivery = "read"` and `carrier = "agent"`, **rejects `use_prefix = false` inside project `vibe.toml`**, and keeps `[system_prompt.harness.gemini]` rejected.

4. **`crates/vibe-secrets/src/references.rs`:**
   - Add `"agy"` to `REFERENCE_HARNESSES` (matching `AGENTS[*].harness`), keeping `reference_binding: false`. Verify `vocabulary_tests` passes.

5. **`crates/vibe-specdoc/src/doc.rs` & `xml_doc_tests.rs` (respect 600-line budget — `doc.rs` is 586 lines!):**
   - Add `CondAgent::Agy` (`"agy"`) to `CondAgent`, `CondAgent::ALL`, and `as_str()` (keep edits tight so `doc.rs` stays `< 600` lines!).
   - Update `xml_doc_tests.rs` total condition count (9 -> 10) and add `agy` parse/display/round-trip test (`when = "agent:agy"`).

6. **`crates/vibe-app/src/agents/presets.rs` & sibling doctests/tests:**
   - Replace `"gemini"` preset with `"agy"`: `name: "agy"`, `harness: "Antigravity CLI"`, `command: "agy"`, `interactive: &["-i={prompt}"]`, `unattended: &["-p={prompt}"]`.
   - Update doctests in `agents/{mod,config,presets}.rs` and `refusal_tests.rs` (assert `"agy"` resolves cleanly and `"gemini"` is unknown).

## Explicit Constraints
- Zero edits outside `Write` area. Keep every modified file strictly under conform's 600-line budget.
- Do NOT touch `EntrypointFile::Gemini` / `GEMINI.md` or `site_profile.rs`.
- Run `cargo fmt --check`, `cargo xtask fs-guard check`, `cargo xtask conform check`, and `Check` command before committing.
