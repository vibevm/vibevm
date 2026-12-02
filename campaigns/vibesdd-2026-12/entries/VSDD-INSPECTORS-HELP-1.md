# VSDD-INSPECTORS-HELP-1

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Top-level help presents six questions and each real command once under its category without altering parsing or aliases.

**Write.** `crates/vibe-cli/src/cli/command.rs`, `crates/vibe-cli/src/cli.rs`, `crates/vibe-cli/src/cli/grouped_help.rs`, `crates/vibe-cli/src/cli/help_i18n.rs`, `crates/vibe-cli/tests/inspector_help.rs`, `crates/vibe-cli/tests/snapshots/inspector_help.txt`, `vibevm/vibespecs/common/PROP-089-system-inspectors-and-facade.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test inspector_help six_questions_and_groups`

**Depends on.** `VSDD-FOUNDATION-PREP`, `VSDD-FOUNDATION-SPEC-NEW`, `VSDD-PROCESS-BOOTSTRAP`, `VSDD-INSPECTORS-S1-WHERE-7`, `VSDD-REVIEW-COVERAGE-S4`, `VSDD-REVIEW-CLI-MCP`

**Read first.**
- `crates/vibe-cli/src/cli/command.rs`: Command, explicit names, visible aliases and variants carrying inline arguments.
- `crates/vibe-cli/src/cli.rs`: Cli::parse_invocation builds then localizes the command; error redaction stays intact.
- `crates/vibe-cli/src/cli/help_i18n.rs`: localize, Russian root template versus child help.
- `crates/vibe-cli/src/cli/usage.rs`: exit preserves DisplayHelp routing.
- `crates/vibe-cli/src/command_progress/inventory.rs`: all actual root names after PREP.
- `crates/vibe-cli/src/cli/process.rs`: ProcessSubcommand::Status takes --change at the planning revision.
- `vibevm/vibespecs/common/PROP-089-system-inspectors-and-facade.xml`: HELP-HEADING-GROUPS and HELP-NAMES-NEVER-BREAK.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-089#INSPECTORS-SCOPE`, `spec://org.vibevm.core/vibevm/common/PROP-089#HELP-HEADING-GROUPS`, `spec://org.vibevm.core/vibevm/common/PROP-089#HELP-NAMES-NEVER-BREAK`. Status: HELP-HEADING-GROUPS and HELP-NAMES-NEVER-BREAK become impl/done in this entry.

**Decisions already made.**
- Categories in this exact order. The lists below assign categories by Rust variant (not the displayed spelling); retain definition order *within* each group, regardless of the order of this assignment table. No enum reorder or hidden aliases.
  - Everyday SDD & Inspection: Where Change Coverage Process Units Tree Explain Select Why Check Query Requirements Facts.
  - Project & Spec Authoring: Spec Flow Init Kit Doc Dialect Derive Refactor Create Generate Build Test Run App Validate Verify Contrib.
  - Packages & Registry: List Extensions Install Package Deploy Undeploy Deployments Outdated Search Uninstall Update Reinstall Registry Repo Torrent Publish Cache.
  - Agents & MCP: Ai Agent Mcp Aiui Skill Agentic Prompt Tg.
  - Workspaces & Boot: Workspace Show Prefs User Hook Remap Storage.
  - Advanced / Plumbing: Secrets Lang Shell Clean Scrape Term Frame Drain Friends Vvm Transfers Operations Dl Artifacts Tool Tools Bin Specmap Trace Vars Progress Capabilities Version.
- This is Clap subcommand help, not option help. An Arg::help_heading on the flags, or setting a child’s subcommand_help_heading, does not categorize siblings. Preserve explicit metadata at each variant in command.rs; build the root’s group text from the actual localized Clap Command graph. No duplicate command descriptions or parser.
- wc -l, Write order: 414, 436, new, 312, new, new, 47. Limit to 500 changed lines with the heading marker on the variant line. Keep src files under 600, no production unwrap/expect; specmark::scope! on new files, #[spec(implements = URI)] functions, doctests for public lib.rs items/traits, cargo fmt, clippy -D warnings. Lead alone regenerates specmap.json.

**Tests and steps.**
1. Keep `#[derive(Debug, Subcommand)] pub enum Command` and its variants as ordinary Rust syntax: the host scanner observes syn::Item::Enum, not macro expansions. Attach category metadata to each variant via Clap’s `#[command(display_order = …)]` using six named numeric category constants from grouped_help. The root renderer reads the group key from each child’s get_display_order(), iterates get_subcommands() in declaration order within each group, and prints its real Clap name and aliases. Do not feed an Arg-only attribute to Subcommand or derive names from Rust identifiers. Keep the existing re-export.
2. Define `pub(super) fn grouped_root(cmd:clap::Command)->clap::Command` applied AFTER localize and ONLY to the root. Build root help_template using `{before-help}`, `{about}`, `{usage}`, `{options}` and `{after-help}`, replacing only the ungrouped subcommand listing with named sections produced from the metadata, each actual visible subcommand’s Clap name, visible aliases and localized about text. Preserve generated `help` as an ungrouped line, do not add a variant, and do not duplicate Options or about. Do not rewrite nested help, localized parsing, short aliases, errors or command matching. Snapshot the following exact six-line block before the listings:
```text
Where did this text come from?  vibe where <phrase>
What would this change do?  vibe change review <id>
Which requirements have test evidence?  vibe coverage --change <id>
What is ready to work on?  vibe process status --change <id>
What units are in force?  vibe units --space baseline
What supplies the boot lane?  vibe tree --json --schema-version 2
```
3. In `six_questions_and_groups`, run UserScratch::new().vibe() with English output, no color, fixed width, `--help`; compare the normalized guide, category headers and each displayed command name (no wrapping/description noise) to tests/snapshots/inspector_help.txt. Build the literal snapshot in the category order above, following command.rs order, display names not variants, then ungrouped help. Assert unique inventory membership rather than a fixed total; no top-level review or diff. Assert `change review --help` and `change diff --help` have identical usage and `contribute`, `bt`, `ops`, `self`, `command` remain accepted as before. Run `process status --change fixture-id` against a valid scratch change fixture and assert its status is returned; the positional-only spelling must fail Clap argument validation. Scan the actual CLI source using vibe_trace::docscan::host_map with the CLI crate in the scanner config; assert command nodes for `where`, `self`, and `command` under vibe, not just matching text or enum variants. Do not write a map. Run CLI help localization regression tests and the named check.
4. Change only status="spec/done" → status="impl/done" on HELP-HEADING-GROUPS and HELP-NAMES-NEVER-BREAK in PROP-089.

**Not in this entry.** INSPECTORS-SCOPE describes the document boundary, not a new runtime assertion: leave that tag spec/done. Changing the nested process grammar to accommodate the quick-guide spelling, renaming or moving review/diff to the root, and classifying Clap-generated help as a real command.

Entries that write `crates/vibe-cli/src/cli/command.rs`, `crates/vibe-cli/src/cli.rs`, `crates/vibe-cli/src/cli/help_i18n.rs`, `vibevm/vibespecs/common/PROP-089-system-inspectors-and-facade.xml` run one after another.
