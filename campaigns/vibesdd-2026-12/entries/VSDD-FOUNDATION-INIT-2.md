# VSDD-FOUNDATION-INIT-2

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Fresh project init resolves the group in flag, prompt, settings, directory-fallback order and minute-zero queries can open it.

**Write.** `crates/vibe-cli/src/commands/init/root_role.rs`, `crates/vibe-cli/src/commands/init/root_role/group.rs`, `crates/vibe-cli/src/commands/init/mod.rs`, `crates/vibe-cli/tests/cli_lifecycle_presets.rs`, `crates/vibe-cli/tests/lifecycle_commissioning/world.rs`, `crates/vibe-cli/tests/foundation_init.rs`, `vibevm/vibespecs/common/PROP-086-native-sdd-foundation.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test foundation_init foundation_init_group && bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe foundation_init_dialogue && bash tools/cargo-test-ran.sh -p vibe-cli --test cli_lifecycle_presets && bash tools/cargo-test-ran.sh -p vibe-cli --test cli_lifecycle_commissioning`

**Depends on.** `VSDD-FOUNDATION-INIT-1`

**Read first.**
- `crates/vibe-cli/src/commands/init/root_role.rs`: plan, collect_identity, FakeIdentity, new_manifest, existing.
- `crates/vibe-cli/src/commands/init/mod.rs`: interactive, validate_group. Read init/helpers.rs::resolve_name, vibe-core/src/package_ref.rs::PackageName::parse, and manifest/change/mod.rs::ChangeContext::for_node; do not tighten the persisted manifest reader.
- `crates/vibe-cli/src/commands/init/prompts.rs`: text.
- `crates/vibe-cli/tests/cli_lifecycle_presets.rs`: path_challenge, project.
- `crates/vibe-cli/tests/lifecycle_commissioning/world.rs`: create_epoch_a, HOST_MANIFEST, seed_independent_world.
- `crates/vibe-test-support/src/lib.rs`: UserScratch.
- `crates/vibe-core/src/user_config/init.rs`: default_group.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-086#INIT-GROUP-PRECEDENCE`, `spec://org.vibevm.core/vibevm/common/PROP-086#INIT-GROUP-FALLBACK`, `spec://org.vibevm.core/vibevm/common/PROP-086#INIT-LEGACY-TESTS-UPDATED`, `spec://org.vibevm.core/vibevm/common/PROP-086#INIT-MINUTE-ZERO`. Status: `PROP-086#INIT-GROUP-PRECEDENCE`, `PROP-086#INIT-GROUP-FALLBACK`, `PROP-086#INIT-LEGACY-TESTS-UPDATED`, `PROP-086#INIT-MINUTE-ZERO` becomes impl/done in this entry.

**Decisions already made.**
- Directory means target root basename, not --name. New projects only; do not silently repair existing manifests. Keep unattended and JSON nonprompting. A nested package coordinate stays authoritative; --type package without --group remains required outside the dialogue. For unknown interactive role keep group-first dialogue; a package user explicitly confirms/enters a namespace, not an unattended fallback.
- Baseline file lines (0 = new): crates/vibe-cli/src/commands/init/root_role.rs (563), crates/vibe-cli/src/commands/init/root_role/group.rs (0), crates/vibe-cli/src/commands/init/mod.rs (425), crates/vibe-cli/tests/cli_lifecycle_presets.rs (433), crates/vibe-cli/tests/lifecycle_commissioning/world.rs (339), crates/vibe-cli/tests/foundation_init.rs (0). Keep src files under 600 lines; maximum 500 changed lines. No production unwrap/expect in gated crates; start each new Rust module with specmark::scope! at the first fact above, annotate public functions with #[spec(implements = URI)] and tests with verifies. Compiled doctests for public lib.rs items and public traits; cargo fmt, clippy -D warnings; lead regenerates specmap.json.

**Tests and steps.**
1. Add group::fallback(root: &Path) -> String in child module; use lowercase basename, emit one hyphen per run of non-ASCII-LDH characters, keep existing hyphens, trim edge hyphens, then prefix p- for nonletter start, project for empty. In plan, when a new project needs a group default, call InitConfig::from_settings_file on vibe_core::settings::settings_toml_path() when present. Do not copy this value into mutable UserConfig (its save writes config.toml). An explicit --group bypasses this read; an unreadable/invalid supplied preference refuses before writes. For root `.` resolve the current directory basename rather than falling back to project. Project plan supplies Some(validated_group) to new_manifest. In the fresh-project branch use the basename slug as the omitted name, collapsing consecutive hyphens for the PackageName grammar (including runs produced next to existing hyphens). Preserve the specified group fallback independently where its LDH spelling differs. A supplied --name or explicitly entered name must pass PackageName::parse verbatim before writes; never silently slug an override. Keep existing() ahead of fresh validation and package rules unchanged. In mod.rs gate interactive input on stdin and stdout IsTerminal plus existing machine/unattended restrictions.
2. Give IdentityDialogue::group and TerminalIdentity::group a default: &str argument. Pass default through collect_identity; in foundation_init_dialogue test that FakeIdentity records the default and returns an override, explicit args skip the call. Explicit package role has no project prefill. Replace the previous selected_role_keeps_human_project_names assertion: fresh project dialogue refuses a non-kebab override, accepts its valid default, and the legacy manifest reader still reads the original spelling unchanged. Keep root_role.rs below 600 by placing fallback tests in group.rs.
3. Update preset assertion for its randomized directory: normalize lowercase basename split_whitespace and join with hyphen after replacing percent signs with spaces; expect local. prefix. Epoch A expects local.owner-scenario. Epoch B is seeded independently: include group = "local.owner-scenario" in HOST_MANIFEST and check that value in assert_no_authority_genre. Keep core hand-parsed groupless round-trip tests intact.
4. Add foundation_init_group using UserScratch, isolated dirs and --no-registry --author Tester: omit --name in all three fallback directories below; assert stored names my-team, p-42-fleet and project, and parse their actual group/name coordinate through ChangeContext::for_node. Add a repeated-hyphen basename and assert a valid project name. Explicit --name "42 Fleet" refuses without a manifest or side effects; valid --name demo leaves the group directory-derived. Test configured group via user.settings.join("settings.toml") and explicit group with a different --name; seed a contradictory config.toml group and assert it is not the selected setting; use dirs shown below (including empty slug case). In each unnamed root run units, requirements, change list, check --path there, without editing vibe.toml, require success. Verify explicit package without group refuses. Unit-test prompt default and override via FakeIdentity separately.
```text
My..TEAM -> local.my-team
42 Fleet -> local.p-42-fleet
___ -> local.project
[init]
default_group = "org.settings"
```
5. Change only the start-tag status from spec/done to impl/done on `PROP-086#INIT-GROUP-PRECEDENCE`, `PROP-086#INIT-GROUP-FALLBACK`, `PROP-086#INIT-LEGACY-TESTS-UPDATED`, `PROP-086#INIT-MINUTE-ZERO` in the listed PROP files.

**Not in this entry.** A migration of existing manifests or package coordinate defaults.

Entries that write `crates/vibe-cli/src/commands/init/root_role.rs`, `crates/vibe-cli/src/commands/init/root_role/group.rs`, `crates/vibe-cli/src/commands/init/mod.rs`, `crates/vibe-cli/tests/cli_lifecycle_presets.rs`, `crates/vibe-cli/tests/lifecycle_commissioning/world.rs`, `crates/vibe-cli/tests/foundation_init.rs`, `vibevm/vibespecs/common/PROP-086-native-sdd-foundation.xml` run one after another.
