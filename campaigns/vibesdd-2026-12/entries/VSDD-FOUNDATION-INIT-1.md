# VSDD-FOUNDATION-INIT-1

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** The settings reader accepts an optional reverse-DNS default group without relaxing unknown-field rejection.

**Write.** `crates/vibe-core/src/user_config/init.rs`, `vibevm/vibespecs/common/PROP-086-native-sdd-foundation.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-core --lib foundation_init_settings`

**Depends on.** none

**Read first.**
- `crates/vibe-core/src/user_config/init.rs`: InitConfig and is_default.
- `crates/vibe-core/src/user_config.rs`: UserConfig.init.
- `crates/vibe-core/src/package_ref.rs`: Group::parse.
- `crates/vibe-core/src/settings.rs`: settings_toml_path vs user_config_path.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-086#INIT-SETTINGS-DEFAULT-GROUP`. Status: `PROP-086#INIT-SETTINGS-DEFAULT-GROUP` becomes impl/done in this entry.

**Decisions already made.**
- Add pub default_group: Option<String> with serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "read_default_group"). Keep the existing default derive, last_author field and deny_unknown_fields. Reverse DNS requires a dot in addition to Group::parse; store the validated trimmed spelling.
- Baseline file lines (0 = new): crates/vibe-core/src/user_config/init.rs (30). Keep src files under 600 lines; maximum 500 changed lines. No production unwrap/expect in gated crates; start each new Rust module with specmark::scope! at the first fact above, annotate public functions with #[spec(implements = URI)] and tests with verifies. Compiled doctests for public lib.rs items and public traits; cargo fmt, clippy -D warnings; lead regenerates specmap.json.

**Tests and steps.**
1. Implement private read_default_group using Deserialize for Option<String>, validate each present value; on invalid values return serde::de::Error::custom("init.default_group must be a reverse-DNS group"). Add InitConfig::from_settings_file(path: &std::path::Path) -> anyhow::Result<Self>: read TOML, on NotFound return default, parse a typed wrapper with #[serde(default)] init: InitConfig ignoring unrelated preference tables but preserving deny_unknown_fields within [init]. This is the normative settings.toml, not UserConfig::default_path() (config.toml). Read-only: do not persist a computed fallback or rewrite either settings file. Test from_settings_file on an absent file and a file containing [other] plus the valid [init] table.
2. Add foundation_init_settings: parse UserConfig with empty text, empty [init], the supplied TOML and invalid values single, org.-bad, org.bad_name; assert None, None, Some(org.fixture), then failures. Unknown init.default_groups fails; absent remains absent on serialize.
```text
[init]
default_group = "org.fixture"
```
3. Change only the start-tag status from spec/done to impl/done on `PROP-086#INIT-SETTINGS-DEFAULT-GROUP` in the listed PROP files.

**Not in this entry.** Interactive prompts or initialization on disk.

Entries that write `crates/vibe-core/src/user_config/init.rs`, `vibevm/vibespecs/common/PROP-086-native-sdd-foundation.xml` run one after another.
