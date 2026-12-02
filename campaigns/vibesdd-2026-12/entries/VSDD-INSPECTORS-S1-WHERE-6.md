# VSDD-INSPECTORS-S1-WHERE-6

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** vibe where answers a phrase or position with the same ordered report in JSON and readable text.

**Write.** `crates/vibe-cli/src/cli/command.rs`, `crates/vibe-cli/src/commands/where_cmd.rs`, `crates/vibe-cli/src/commands/mod.rs`, `crates/vibe-cli/src/main.rs`, `crates/vibe-cli/src/command_progress.rs`, `crates/vibe-cli/src/command_progress/inventory.rs`, `crates/vibe-cli/src/composition.rs`, `crates/vibe-cli/tests/where_context.rs`, `vibevm/vibespecs/common/PROP-089-system-inspectors-and-facade.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test where_context cli_where_count_and_position`

**Depends on.** `VSDD-INSPECTORS-S1-WHERE-5`, `VSDD-FOUNDATION-PREP`

**Read first.**
- `crates/vibe-cli/src/cli/command.rs`: Select, Tree.
- `crates/vibe-cli/src/main.rs`: Command::Select dispatch.
- `crates/vibe-cli/src/command_progress.rs`: FiniteFallback.
- `crates/vibe-cli/src/command_progress/inventory.rs`: sorted TOP_LEVEL_COMMANDS after PREP.
- `crates/vibe-cli/src/composition.rs`: needs_global_registry.
- `crates/vibe-cli/src/commands/select.rs`: run.
- `crates/vibe-workspace/src/where_ctx.rs`: inspect.
- `crates/vibe-trace/src/providers.rs`: HostCodePositions.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-089#WHERE-COMMAND`, `spec://org.vibevm.core/vibevm/common/PROP-089#WHERE-PHRASE-MODE`, `spec://org.vibevm.core/vibevm/common/PROP-089#WHERE-HIT-REPORT`, `spec://org.vibevm.core/vibevm/common/PROP-089#WHERE-POSITION-MODE`, `spec://org.vibevm.core/vibevm/common/PROP-089#WHERE-EDITABLE-SOURCE`. Status: `WHERE-COMMAND`, `WHERE-PHRASE-MODE`, `WHERE-HIT-REPORT`, `WHERE-EDITABLE-SOURCE` become impl/done in this entry.

**Decisions already made.**
- `WhereArgs {query:String,limit:u16,path:PathBuf}` derives clap::Args; positional query, --limit default 50 inclusive 1..=256, --path default . and existing global --json. Type lives in commands/where_cmd.rs; main dispatch calls `run(ctx:&output::Context,args:WhereArgs)->anyhow::Result<()>`. Command name where, no aliases.
- Baseline wc -l in Write order: 414, new, 127, 542, 600, new, 450, new, 47. Limit diff to 500 changed lines; every authored src file below 600. No production unwrap/expect, new files specmark::scope! at the first cited fact, public functions #[spec(implements = URI)], public lib.rs items and traits compiled doctests. cargo fmt; clippy -D warnings; lead alone regenerates specmap.json.

**Tests and steps.**
1. Add Command::Where(crate::commands::where_cmd::WhereArgs), module registration, dispatch, FiniteFallback("Command where"), sorted inventory where before why. Explicitly exclude Where from global registry startup; no materialization, recipe or network.
2. Inject HostCodePositions and call inspect. Write one raw JSON report with serde_json serializer (no ok/command/invoked_by envelope) or human text: `{state}: {total_matching} match(es)` then one line `{editable-or-?}  {spec-uri-or-?}  {snippet}` per hit. Successful not-found or ambiguous returns 0.
3. In `cli_where_count_and_position` use this fixture:
~~~~text
where needle --limit 1 --json
where vibevm/vibespecs/boot/STATIC.md:2 --json
where missing:1 --json
~~~~
Run with UserScratch::new().vibe() against org.acme/auth temp root with a marker/body line `needle needle`. Verify pre-limit count 2, one hit, exact seven hit keys, state ambiguous; lane position unique; missing not-found. Also seed an actual annotated source item and its target under the scratch project; query the line in that item and require its exact spec URI, proving CLI provider injection rather than lane resolution alone. Bounds 0/257 fail usage; all invocations leave source and maps unchanged. Run the named Check.
4. In PROP-089 replace only `status="spec/done"` with `status="impl/done"` on the opening tags `WHERE-COMMAND`, `WHERE-PHRASE-MODE`, `WHERE-HIT-REPORT`, `WHERE-EDITABLE-SOURCE`.

Leave WHERE-POSITION-MODE spec/done until WHERE-7 also proves MCP injection.

**Not in this entry.** Help grouping or MCP registration.

Entries that write `crates/vibe-cli/src/cli/command.rs`, `crates/vibe-cli/src/commands/mod.rs`, `crates/vibe-cli/src/main.rs`, `crates/vibe-cli/src/command_progress.rs`, `crates/vibe-cli/src/composition.rs`, `vibevm/vibespecs/common/PROP-089-system-inspectors-and-facade.xml`, `crates/vibe-cli/src/command_progress/inventory.rs` run one after another.
