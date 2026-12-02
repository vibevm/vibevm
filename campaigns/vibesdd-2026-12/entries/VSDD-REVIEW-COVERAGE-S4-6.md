# VSDD-REVIEW-COVERAGE-S4-6

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** The coverage CLI accepts exactly one selector and prints the shared report without turning a coverage state into an exit verdict.

**Write.** `crates/vibe-cli/src/cli/coverage.rs`, `crates/vibe-cli/src/cli.rs`, `crates/vibe-cli/src/cli/command.rs`, `crates/vibe-cli/src/commands/coverage.rs`, `crates/vibe-cli/src/commands/mod.rs`, `crates/vibe-cli/src/command_progress.rs`, `crates/vibe-cli/src/command_progress/inventory.rs`, `crates/vibe-cli/src/composition.rs`, `crates/vibe-cli/src/main.rs`, `crates/vibe-cli/tests/cli_coverage.rs`, `vibevm/vibespecs/common/PROP-087-change-review-replay-and-coverage.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test cli_coverage coverage_cli_requires_one_selector_without_a_state_exit`

**Depends on.** `VSDD-REVIEW-COVERAGE-S4-5`, `VSDD-FOUNDATION-PREP`

**Read first.**
- `crates/vibe-requirements/src/coverage/query.rs`: coverage_query, CoverageQuery, render_text
- `crates/vibe-cli/src/cli/command.rs`: Command::Units
- `crates/vibe-cli/src/cli/units.rs`: UnitsArgs.path
- `crates/vibe-cli/src/main.rs`: Command::Units dispatch
- `crates/vibe-cli/src/command_progress.rs`: finite progress policy and extracted inventory
- `crates/vibe-cli/src/composition.rs`: project_preview and needs_global_registry
- `crates/vibe-cli/tests/overlay_support/mod.rs`: Overlay holds UserScratch and temp root
- `crates/vibe-trace/src/providers.rs`: HostTraceCoverage

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-COMMAND`, `spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-DENOMINATOR`, `spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-REPORT`. Status: `COVERAGE-COMMAND` become impl/done in this entry.

**Decisions already made.**
- Add CoverageArgs with clap::ArgGroup::new("selector").required(true).multiple(false).args(["change","prefix"]); all filters are optional strings, path has default dot; --json is global. Expose via cli.rs, add Command::Coverage(CoverageArgs) and module, help near Units, Command::Coverage(_) => FiniteFallback("Command coverage"), inventory literal "coverage", main dispatch. No hard-coded registry counts. In composition::project_preview include Command::Coverage(_) as a no-publication route; needs_global_registry is a positive allowlist and Coverage must stay out of it. Do not seed registry or other project state.
- Baseline file lines: coverage.rs=new, cli.rs=436, command.rs=414, coverage.rs=new, mod.rs=127, command_progress.rs=600, inventory.rs=new, composition.rs=450, main.rs=542, cli_coverage.rs=new, PROP-087-change-review-replay-and-coverage.xml=44. ≤500 changed lines, Rust src <600. specmark::scope! first; annotate implements/verifies with cited URIs; no production unwrap/expect; doctest pub lib.rs items and public traits; cargo fmt, clippy -D warnings; lead regenerates specmap.json.

**Tests and steps.**
1. Implement commands::coverage::run(ctx:&Context,args:CoverageArgs)->anyhow::Result<()>; validate selectors/prefix before project discovery, then discover node from args.path. Resolve format via reinstall::effective_rederive_format(&selected.workspace.root_manifest). If --evidence is supplied read its local path (relative to invocation cwd or absolute), then parse_evidence; acquisition or parse failure refuses, absence passes an empty slice. Inject HostTraceCoverage, pass current UTC date as YYYY-MM-DD. Syntax errors exit 2 before reads, other refusals print one diagnostic exit 1 no report; print JSON directly via serde_json::to_string_pretty(&report) like commands/units.rs, never ctx.emit_json/render_json, or exact render_text, newline once. All four row states exit 0. No --against on coverage.
2. Add `coverage_cli_requires_one_selector_without_a_state_exit` using this literal fixture or assertion:
```
coverage --prefix spec://org.fixture/alpha/common/SESSION --json
coverage --change chg-0123456789abcdef0123456789abcdef --prefix spec://org.fixture/alpha
coverage --prefix spec://org.fixture/alpha --evidence ../runs.json
```
3. Use Overlay::new("schema = 1\n",&[]) and a valid host specmap.toml; check default text header and JSON absent-map rows on prefix, empty delta via --change. Assert both/neither selector exit 2; a valid ../runs.json and its absolute spelling both succeed, unreadable/malformed supplied files exit 1 with no report. On missing project run the three invalid prefix cases from S4-5 and require selector error rather than discovery. With manifest format omitted and user Markdown default select installed Markdown units. Enable invoked_by and unattended global metadata, assert exactly protocol,denominator,change,prefix,head,snapshot,rows (no stamps) and keep fixture for MCP parity; no persisted map/output. Check help lists coverage once, not a root review/diff alias.
4. In `vibevm/vibespecs/common/PROP-087-change-review-replay-and-coverage.xml` replace `status="spec/done"` by `status="impl/done"` only on the opening tags `COVERAGE-COMMAND`.

**Not in this entry.** MCP registration and changing the help taxonomy.

Entries that write `crates/vibe-cli/src/cli/coverage.rs`, `crates/vibe-cli/src/cli.rs`, `crates/vibe-cli/src/cli/command.rs`, `crates/vibe-cli/src/commands/coverage.rs`, `crates/vibe-cli/src/commands/mod.rs`, `crates/vibe-cli/src/command_progress.rs`, `crates/vibe-cli/src/command_progress/inventory.rs`, `crates/vibe-cli/src/composition.rs`, `crates/vibe-cli/src/main.rs`, `crates/vibe-cli/tests/cli_coverage.rs`, `vibevm/vibespecs/common/PROP-087-change-review-replay-and-coverage.xml` run one after another.
