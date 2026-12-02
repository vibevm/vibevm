# VSDD-FOUNDATION-INIT-3

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** The two CLI help surfaces point to the existing MCP install selector --what both.

**Write.** `crates/vibe-cli/src/cli.rs`, `crates/vibe-cli/src/commands/show/config.rs`, `crates/vibe-cli/tests/foundation_help.rs`, `vibevm/vibespecs/common/PROP-086-native-sdd-foundation.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test foundation_help foundation_help_skill_selector`

**Depends on.** none

**Read first.**
- `crates/vibe-cli/src/cli.rs`: installed by text.
- `crates/vibe-cli/src/commands/show/config.rs`: MCP install guidance.
- `crates/vibe-test-support/src/lib.rs`: UserScratch::vibe.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-086#INIT-WITH-SKILL-PROSE`. Status: `PROP-086#INIT-WITH-SKILL-PROSE` becomes impl/done in this entry.

**Decisions already made.**
- Replace both stale substrings only. No new switch or alias. Keep existing line wrapping, catalog behavior and exit codes.
- Baseline file lines (0 = new): crates/vibe-cli/src/cli.rs (436), crates/vibe-cli/src/commands/show/config.rs (382), crates/vibe-cli/tests/foundation_help.rs (0). Keep src files under 600 lines; maximum 500 changed lines. No production unwrap/expect in gated crates; start each new Rust module with specmark::scope! at the first fact above, annotate public functions with #[spec(implements = URI)] and tests with verifies. Compiled doctests for public lib.rs items and public traits; cargo fmt, clippy -D warnings; lead regenerates specmap.json.

**Tests and steps.**
1. Replace --with-skill with --what both in the invoked-by guidance in cli.rs and its corresponding explanation in show/config.rs.
2. Add foundation_help_skill_selector: UserScratch::new().vibe() runs --help and mcp install --help successfully; check long help contains the new command and the install help advertises --what and both. Initialize an isolated project with user.init_project, run --json show config there, parse stdout and assert invoked_by_resolution.description contains the exact invocation. Neither rendered description may contain the old switch. Set LC_ALL=C in these subprocesses.
```text
vibe mcp install --what both
```
3. Change only the start-tag status from spec/done to impl/done on `PROP-086#INIT-WITH-SKILL-PROSE` in the listed PROP files.

**Not in this entry.** Projection changes or changes to option declarations.

Entries that write `crates/vibe-cli/src/cli.rs`, `crates/vibe-cli/src/commands/show/config.rs`, `crates/vibe-cli/tests/foundation_help.rs`, `vibevm/vibespecs/common/PROP-086-native-sdd-foundation.xml` run one after another.
