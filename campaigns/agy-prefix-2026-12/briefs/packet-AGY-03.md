##subagent-quiet-clause

# Bounded Executor Packet — `AGY-03`

Input boundary: `bounded-packet` — read ONLY this packet, `/data/git/vibevm/campaigns/agy-prefix-2026-12/entries/AGY-03.md`, `/data/git/vibevm/campaigns/agy-prefix-2026-12/CONTRACT.md`, and the exact files inside your `Write` area below. Do NOT load the full boot lane, do NOT spawn subagents, and do NOT run `git push` or regenerate `specmap.json`.

## Task
Implement entry **`AGY-03`** in full on branch `agy-prefix/AGY-03` (checked out in your worktree `vibevm-builder-8` from `main` after `AGY-01`).

Read `/data/git/vibevm/campaigns/agy-prefix-2026-12/entries/AGY-03.md` completely and execute every numbered requirement verbatim:
1. **Conform 600-line budget:** `crates/vibe-workspace/src/system_prompt/harness.rs` is already 590 lines — keep it strictly `< 600` lines by placing ALL new Agy types, version verdict, chunker, hook protocol, pure dry-run planner, carrier writer, and shared policy functions in **NEW `crates/vibe-workspace/src/system_prompt/agy.rs`** (and notes in `harness/notes.rs`)!
2. `crates/vibe-workspace/src/system_prompt/harness.rs`, `harness/{notes,tests,workers}.rs`, `system_prompt.rs`:
   - Add `HarnessKind::Agy` (`"agy"`, `ALL` len 7, `parse("gemini") == None`, `base_package() == None`, `conflicting_flags() == &[]`).
   - Add `pub agy: Option<&'a AgyCarrierPlan>` to `LaunchInputs` and handle `HarnessKind::Agy` in `launch_flags(...)`.
   - Re-export `agy` public items from `system_prompt.rs`.
3. NEW `crates/vibe-workspace/src/system_prompt/agy.rs`:
   - `AGY_VERIFIED_VERSION = "1.5.27"`, `agy_carrier_verdict(&str) -> CarrierVerdict`.
   - Internal `AGY_HOOK_CHUNK_MAX_BYTES = 24_000`; `AGY_BOOT_AGENT_NAME = "vibe-boot"`; `AGY_BOOT_AGENT_TOOLS` = exact 14 live-verified tools (`read_file`, `edit_file`, `write_file`, `run_command`, `manage_task`, `search_web`, `ask_question`, `update_steps`, `invoke_subagent`, `define_subagent`, `manage_subagents`, `send_message`, `schedule`, `run_workflow`).
   - `conflicting_flags(mode: AgyCarrierMode) -> &'static [&'static str]` (`Hook => &[]`, `Agent => &["--agent"]`).
   - `chunk_lane_for_hook(lane: &str) -> Vec<String>` (line-aligned <= 24,000 UTF-8 bytes, safe char-boundary split for long single lines, `chunks.concat() == lane`).
   - `build_agy_hook_stdout(stdin_json: &str, lane_bytes: &str) -> Result<String>`: parses `conversationId` & `rootConversationId`; emits `"{}"` if either is missing/empty or unequal (`#SYS-WORKER-EXCLUSION`), else `{"injectSteps":[{"systemMessage":{"systemMessage": chunk}}, ...]}`.
   - Pure dry-run `plan_agy_carrier(...) -> Result<AgyCarrierPlan>` (writes ZERO files; validates absolute no-`..` `settings_dir`, UTF-8 paths; SHA-256 16-hex carrier dir `<settings_dir>/runtime/agy/<mode>-<hex>`; pure testable `format_hook_command(vibe_exe, lane_path, windows: bool)`).
   - Safe `materialize_agy_carrier(plan, settings_dir, lane_bytes) -> Result<()>` (strict containment under `<settings_dir>/runtime/agy/`, refuses symlinks, writes `.agents/hooks.json` or `.agents/agents/vibe-boot.md`, cleans only opposite stale file inside THIS carrier dir).
   - Shared pure policy functions: `PrefixDecisionSource`, `PrefixDecision`, `resolve_use_prefix`, `EffectiveDelivery` (`Launch`, `ReadProject`, `ReadUserDisabled(PrefixDecisionSource)`), `resolve_effective_delivery` (project `Read` ALWAYS wins over `use_prefix = true`!), `CarrierModeSource`, `resolve_agy_carrier_mode`.
4. Tests: thorough unit tests in `agy::tests` + updated `tests/agent_vocabulary.rs`, `constraints/tests.rs`, `harness/tests.rs` (preserving negative `"gemini"` tests!).

## Strict Write Area
ONLY touch files in:
- `crates/vibe-workspace/src/system_prompt.rs`
- `crates/vibe-workspace/src/system_prompt/**`
- `crates/vibe-workspace/tests/agent_vocabulary.rs`

## Required Gates Before Commit
1. `cargo fmt -p vibe-workspace -- --check`
2. `bash tools/cargo-test-ran.sh -p vibe-workspace --lib agy::`
3. `bash tools/cargo-test-ran.sh -p vibe-workspace --test agent_vocabulary`
4. `cargo test -p vibe-workspace`
5. `cargo clippy --no-deps -p vibe-workspace --tests -- -D warnings`
6. `cargo xtask fs-guard check`
7. `cargo xtask conform check`

## Commit Rule
Create ONE clean human-authored Conventional Commit (NO `Co-authored-by`, NO AI mention, NO push) on `agy-prefix/AGY-03`:
`feat(workspace): add HarnessKind::Agy dual carriers and shared use_prefix policy`
Report commit SHA, test counts, and gate results via `worker_done`.
Placement: this machine (local), the user named it.
