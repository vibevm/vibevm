##subagent-quiet-clause

# Bounded Executor Packet — `AGY-01`

Input boundary: `bounded-packet` — read ONLY this packet, `/data/git/vibevm/campaigns/agy-prefix-2026-12/entries/AGY-01.md`, `/data/git/vibevm/campaigns/agy-prefix-2026-12/CONTRACT.md`, and the exact files inside your `Write` area below. Do NOT load the full boot lane, do NOT spawn subagents, and do NOT run `git push` or regenerate `specmap.json`.

## Task
Implement entry **`AGY-01`** in full on branch `agy-prefix/AGY-01` (already checked out in your worktree `vibevm-builder-6` from the latest `main` commit including Wave 0 `#SYS-AGY` & `#SYS-USER-USE-PREFIX` anchors).

Read `/data/git/vibevm/campaigns/agy-prefix-2026-12/entries/AGY-01.md` completely and execute every numbered requirement verbatim:
1. `crates/vibe-core/src/agent_ids.rs` — replace `AgentId::Gemini` with `AgentId::Agy` (`harness: Some("agy")`, `projection: Some("agy")`, `preset: Some("agy")`, `specdoc: Some("agy")`, `reference_binding: false`), preserving existing `AgentRow` struct shape and lookup methods (`from_harness`, `from_projection`, `from_preset`) and negative `"gemini"` assertions. Do NOT touch `EntrypointFile::Gemini` / `GEMINI.md`.
2. NEW `crates/vibe-core/src/user_config/system_prompt.rs` + minimal wiring in `crates/vibe-core/src/user_config.rs` (keep `user_config.rs` strictly `< 600` lines!):
   - `AgyCarrierMode` (`Hook` default `"hook"`, `Agent` `"agent"`, `as_str()`, `FromStr`)
   - `UserHarnessPrefixConfig`, `AgyUserHarnessConfig`, `UserHarnessPrefixTable` (all 7 harnesses), `SystemPromptUserConfig` (`#[serde(deny_unknown_fields)]`, `effective_use_prefix`, `harness_use_prefix`, `agy_carrier`, `is_default`), wired into `UserConfig.system_prompt` (`skip_serializing_if = "SystemPromptUserConfig::is_default"`), NOT in `over_site()` and NOT in `site_profile.rs`.
   - `UserConfig::save_own(&self) -> Result<PathBuf>` resolving `Self::default_path()` (honoring `VIBEVM_USER_CONFIG` and `VIBE_SETTINGS`) and calling `Self::save_to(&path)`.
   - Thorough `agy_` unit tests.
3. `crates/vibe-core/src/manifest/package/system_prompt/harness.rs` + re-exports in `system_prompt.rs`, `package.rs`, `manifest/mod.rs` + `system_prompt/tests.rs`:
   - `AgyHarness` (`delivery: Option<HarnessDelivery>`, `carrier: Option<AgyCarrierMode>`, `deny_unknown_fields`), `HarnessTable.agy`, default `delivery("agy") == HarnessDelivery::Launch`, `agy_carrier()`.
   - Re-export `AgyCarrierMode` and `AgyHarness` through `vibe_core::manifest`.
   - `agy_` tests proving `use_prefix` is rejected in `vibe.toml`, `gemini` stays rejected, `delivery = "launch"` default, `carrier = "agent"` parses.
4. `crates/vibe-secrets/src/references.rs` & tests — add `"agy"` to `REFERENCE_HARNESSES` (`reference_binding: false` stays in `agent_ids.rs`).
5. `crates/vibe-specdoc/src/doc.rs` (keep strictly `< 600` lines!) & `xml_doc_tests.rs` — add `CondAgent::Agy` (`"agy"`, `when = "agent:agy"`), update count (9 -> 10), add `agy` test.
6. `crates/vibe-app/src/agents/**` — replace `"gemini"` preset with `"agy"` (`harness: "Antigravity CLI"`, `command: "agy"`, `interactive: &["-i={prompt}"]`, `unattended: &["-p={prompt}"]`), update doctests & refusal tests (preserving negative `"gemini"` refusal).

## Strict Write Area
ONLY touch files in:
- `crates/vibe-core/src/agent_ids.rs`
- `crates/vibe-core/src/user_config.rs`
- `crates/vibe-core/src/user_config/**`
- `crates/vibe-core/src/manifest/mod.rs`
- `crates/vibe-core/src/manifest/package.rs`
- `crates/vibe-core/src/manifest/package/system_prompt.rs`
- `crates/vibe-core/src/manifest/package/system_prompt/**`
- `crates/vibe-secrets/src/references.rs`
- `crates/vibe-secrets/src/references/**`
- `crates/vibe-specdoc/src/doc.rs`
- `crates/vibe-specdoc/src/xml_doc_tests.rs`
- `crates/vibe-app/src/agents/**`

## Required Gates Before Commit
Run ALL of these in your worktree and verify exit 0:
1. `cargo fmt -p vibe-core -p vibe-secrets -p vibe-specdoc -p vibe-app -- --check`
2. `bash tools/cargo-test-ran.sh -p vibe-core --lib agy_`
3. `bash tools/cargo-test-ran.sh -p vibe-secrets --lib`
4. `bash tools/cargo-test-ran.sh -p vibe-specdoc --lib agy`
5. `cargo test -p vibe-core -p vibe-secrets -p vibe-specdoc -p vibe-app`
6. `cargo clippy -p vibe-core -p vibe-secrets -p vibe-specdoc -p vibe-app --tests -- -D warnings`
7. `cargo xtask fs-guard check`
8. `cargo xtask conform check`

## Commit Rule
Create ONE clean human-authored Conventional Commit (NO `Co-authored-by`, NO mention of AI/tools, NO push) on your branch `agy-prefix/AGY-01`:
`feat(core): add agy identity, universal user use_prefix, and retire legacy gemini`
Report the exact commit SHA, test counts, and gate results via `worker_done`.
Placement: this machine (local), the user named it.
