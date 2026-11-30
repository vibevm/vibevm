# POLY-MODEL-UNITS-5

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe units [--address-prefix P] [--kind K] [--space S] [--key T] [--limit N] [--json] [--path P]` prints the `vibe-units-report/1` document with `--json`, its text form otherwise and only the first line with `--quiet`; an unknown kind or space or a limit outside 1..=256 is a usage error (exit 2), and a prefix that does not start with `spec://` is refused before anything is read.

**Write.** `crates/vibe-cli/src/cli/units.rs` (new), `crates/vibe-cli/src/cli.rs`, `crates/vibe-cli/src/cli/command.rs`, `crates/vibe-cli/src/commands/units.rs` (new), `crates/vibe-cli/src/commands/mod.rs`, `crates/vibe-cli/src/main.rs`, `crates/vibe-cli/src/command_progress.rs`, `crates/vibe-cli/tests/cli_units.rs` (new), `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test cli_units`

**Depends on.** POLY-MODEL-UNITS-4, POLY-MODEL-UNITS-7

**Read first.**
- `crates/vibe-cli/src/cli/requirements.rs`: `RequirementsArgs` (the argument-file pattern)
- `crates/vibe-cli/src/commands/requirements.rs`: `run`, `emit` (discovery, clock, `effective_rederive_format`, JSON / text / quiet output)
- `crates/vibe-cli/src/cli/command.rs`: `enum Command`, the `Requirements(RequirementsArgs),` variant
- `crates/vibe-cli/src/cli.rs`: `mod requirements;` and `pub use requirements::*;`
- `crates/vibe-cli/src/command_progress.rs`: `TOP_LEVEL_COMMANDS`, `fn policy` (the `Command::Requirements(_) => FiniteFallback("Command requirements"),` arm)
- `crates/vibe-cli/src/main.rs`: the dispatch arm `Command::Requirements(args) => commands::requirements::run(&ctx, args),`
- `crates/vibe-cli/tests/cli_requirements.rs`: helpers `project`, `requirements`; tests `quiet_output_stays_one_bounded_line` and the refusal tests
- `crates/vibe-requirements/src/units/mod.rs` and `units/text.rs`: `UnitsQuery`, `UNITS_LIMIT_MIN`, `UNITS_LIMIT_MAX` (both `u32`), `UnitsReport` (POLY-MODEL-UNITS-3), `text::render` (POLY-MODEL-UNITS-4), `UnitsContext`, `units_query` (POLY-MODEL-UNITS-7)

**Spec.** spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-TEXT-FORM, spec://org.vibevm.core/vibevm/common/PROP-078#ONLY-BASELINE-IS-IN-FORCE, and the command half of spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-QUERY-SURFACES. Status: UNITS-TEXT-FORM and ONLY-BASELINE-IS-IN-FORCE become impl/done in this entry; UNITS-QUERY-SURFACES is flipped by POLY-MODEL-UNITS-6 together with the MCP tool.

**Decisions already made.**
- Arguments in `crates/vibe-cli/src/cli/units.rs`, re-exported from `cli.rs` (`mod units;` beside `mod requirements;`, `pub use units::*;` beside `pub use requirements::*;`):
  ```rust
  //! Argument struct for `vibe units`, the read-only units query
  //! (PROP-078 ##UNITS-QUERY-SURFACES). The hub re-exports it, so
  //! `crate::cli::UnitsArgs` is the address. Kind, space and limit are
  //! checked by clap from the library's own lists and bounds; the prefix
  //! law belongs to `UnitsQuery::try_new`.

  specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-QUERY-SURFACES");

  use std::path::PathBuf;

  use clap::builder::PossibleValuesParser;
  use vibe_requirements::units::{UNITS_LIMIT_MAX, UNITS_LIMIT_MIN, UnitsQuery};

  /// `vibe units` — every unit that has a kind, of the selected project and
  /// of every package its lock selects, with its kind, key, label, parent,
  /// space and digest. Read-only: no sync, no write, no network.
  #[derive(Debug, clap::Args)]
  pub struct UnitsArgs {
      /// Keep the units whose address starts with this `spec://` prefix.
      #[arg(long = "address-prefix", value_name = "PREFIX")]
      pub address_prefix: Option<String>,

      /// Keep the units of this kind.
      #[arg(long, value_name = "KIND", value_parser = PossibleValuesParser::new(vibe_specdoc::UnitKind::ALL.iter().map(|kind| kind.as_str())))]
      pub kind: Option<String>,

      /// Keep the units in this space: baseline, change or closed.
      #[arg(long, value_name = "SPACE", value_parser = PossibleValuesParser::new(vibe_facts::UnitSpace::ALL.iter().map(|space| space.as_str())))]
      pub space: Option<String>,

      /// Keep the units whose key equals this text exactly.
      #[arg(long, value_name = "TEXT")]
      pub key: Option<String>,

      /// Maximum number of units, 1 to 256.
      #[arg(long, value_name = "N", default_value_t = UnitsQuery::default().limit(), value_parser = clap::value_parser!(u32).range(i64::from(UNITS_LIMIT_MIN)..=i64::from(UNITS_LIMIT_MAX)))]
      pub limit: u32,

      /// Project root — the selected workspace node the answer is about.
      #[arg(long, default_value = ".")]
      pub path: PathBuf,
  }
  ```
- `Command` gains, directly after `Requirements(RequirementsArgs),`:
  ```rust
      /// Every unit that has a kind (`req`, `scenario`, `principle`, `prop`,
      /// `design`, `guide`) of the selected project and of the packages its
      /// lock selects, with kind, key, label, parent, space, digest and
      /// relations (PROP-078 ##UNITS-QUERY-SURFACES). `--json` prints the
      /// `vibe-units-report/1` document exactly.
      Units(UnitsArgs),
  ```
- `crates/vibe-cli/src/commands/units.rs` mirrors `commands/requirements.rs` without the lifecycle join and the relation provider: `UnitsQuery::try_new(args.address_prefix.as_deref(), args.kind.as_deref(), args.space.as_deref(), args.key.as_deref(), args.limit)?` first (before any path is touched), then `vibe_workspace::Workspace::discover_selected(&args.path)` with the same context text as requirements, `.with_context(|| format!("resolving the selected node at `{}`", args.path.display()))`, then `UnitsContext { selected_root: selected.selected_root.clone(), observed_at: chrono::Utc::now(), materialized_format: Some(super::reinstall::effective_rederive_format(&selected.workspace.root_manifest)?) }`, then `units_query(&query, &context)?`. Output: with `ctx.is_json()` `println!("{}", serde_json::to_string_pretty(&report)?)`; with `ctx.is_quiet()` `ctx.summary(text.lines().next().unwrap_or_default())`; otherwise `print!("{text}")`, where `text = vibe_requirements::units::text::render(&report)`. File header `//! `vibe units` — the read-only units surface (PROP-078 ##UNITS-QUERY-SURFACES, ##UNITS-TEXT-FORM): a parser and a renderer over vibe_requirements::units::units_query.`, `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-QUERY-SURFACES");`, and `#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-QUERY-SURFACES")]` on `pub fn run(ctx: &Context, args: UnitsArgs) -> Result<()>`.
- Registration: `commands/mod.rs` gets `pub mod units;` (between `pub mod uninstall;` and `pub mod update;`); `main.rs` gets `Command::Units(args) => commands::units::run(&ctx, args),` directly after the `Command::Requirements` arm; `command_progress.rs` gets `"units",` in `TOP_LEVEL_COMMANDS` between `"uninstall",` and `"update",` (the regression `top_level_policy_inventory_matches_clap` compares the sorted list with clap) and `Command::Units(_) => FiniteFallback("Command units"),` directly after the `Command::Requirements(_)` arm of `fn policy`. The `matches!` lists of `composition.rs` (`project_preview`, `admit_no_recommends`, `needs_global_registry`) do not name read-only queries and are not edited.
- An unknown `--kind` or `--space` and a `--limit` outside 1..=256 are clap usage errors (exit code 2 through `usage::exit`); a prefix without `spec://` is the library's `UnitsQueryError::InvalidQuery`, printed as an error with a non-zero exit before discovery.
- Gates: vibe-cli is gated (no `unwrap`/`expect` in production code; `unwrap_or_default` is allowed, as in `commands/requirements.rs`). File budget: `command_progress.rs` is 581 lines and grows by 2 (other milestones also add commands; it must stay at or under 600), `main.rs` 475 (+1), `cli/command.rs` 361 (+7), `cli.rs` 376 (+2), `commands/mod.rs` 99 (+1). CLI tests use `vibe_test_support::UserScratch`. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Create `cli/units.rs` as decided; add `mod units;` and `pub use units::*;` to `cli.rs`; add the `Units(UnitsArgs)` variant to `cli/command.rs`.
2. Create `commands/units.rs` as decided; register it in `commands/mod.rs` and dispatch it in `main.rs`.
3. In `command_progress.rs` add `"units",` to `TOP_LEVEL_COMMANDS` and the `Command::Units(_)` policy arm.
4. Create `crates/vibe-cli/tests/cli_units.rs` (header `//! End-to-end coverage of `vibe units` (PROP-078 ##UNITS-QUERY-SURFACES, ##UNITS-TEXT-FORM).`, then `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-QUERY-SURFACES");`) with a `project()` helper that writes `vibe.toml` = `[project]\ngroup = "org.example"\nname = "demo"\nversion = "0.1.0"\n` and `SESSION` at `vibe_core::layout::current_specs_root().join("common/SESSION.xml")`, and a `units(user, root, args)` helper that runs `user.vibe()` with `units --path <root>` plus `args` (as `requirements` does in `cli_requirements.rs`):
   ```rust
   const SESSION: &str = concat!(
       "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
       "  <title id=\"session\">Session</title>\n",
       "  <Idle title=\"Idle\" kind=\"req\" key=\"Idle timeout\">\n",
       "    <p>The system SHALL end an idle session.</p>\n",
       "    <Kept title=\"Kept\" kind=\"scenario\" key=\"Active session is kept\">\n",
       "      <p>WHEN a request arrives THEN the session stays open.</p>\n",
       "    </Kept>\n",
       "  </Idle>\n",
       "  <Least title=\"Least\" kind=\"principle\">\n",
       "    <p>Grant only what a task needs.</p>\n",
       "  </Least>\n",
       "</spec>\n",
   );
   ```
5. Tests (`A = "spec://org.example/demo/common/SESSION#"`):
   - `json_prints_exactly_one_units_report`: `units --json` succeeds; stdout is one JSON object whose keys are exactly `protocol`, `observation`, `query`, `units`, `diagnostics`, `truncated`; `protocol == "vibe-units-report/1"`; `observation` has exactly `observation_id`, `observed_at`, `source_digest`; unit addresses are `[A + "Idle", A + "Kept", A + "Least"]`; `Kept`'s `parent` is `A + "Idle"`; `<root>/.vibe` does not exist afterwards.
   - `text_and_quiet_forms`: plain `units` prints exactly these lines after the second line, and its first line is `units 1: units=3 truncated=false` and its second starts with `observation_id=`:
     ```text
     spec://org.example/demo/common/SESSION#Idle kind=req space=baseline key=Idle timeout
     spec://org.example/demo/common/SESSION#Kept kind=scenario space=baseline key=Active session is kept
     spec://org.example/demo/common/SESSION#Least kind=principle space=baseline
     ```
     `units --quiet` prints exactly one line, `units 1: units=3 truncated=false`.
   - `filters_reach_the_query`: `--json --kind principle` gives only `Least`; `--json --space baseline --key "Idle timeout"` gives only `Idle`; `--json --address-prefix spec://org.example/demo/common/SESSION#K` gives only `Kept`; `--json --limit 1` gives only `Idle` with `"truncated": true`; `--json --space change` gives no unit.
   - `bad_values_are_refused`: `--kind requirement`, `--space draft`, `--limit 0` and `--limit 257` each fail with exit code 2; `--address-prefix org.example/demo` fails with a non-zero exit and stderr containing `the units query refuses`; none of these creates `<root>/.vibe`.
6. In `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml` change `status="spec/done"` to `status="impl/done"` in exactly `<UNITS-TEXT-FORM fact="true" status="spec/done">` and `<ONLY-BASELINE-IS-IN-FORCE fact="true" status="spec/done">`. Run the check, then `cargo test -p vibe-cli --bin vibe command_progress` (the inventory regression), `cargo fmt -p vibe-cli` and `cargo clippy -p vibe-cli --all-targets -- -D warnings`.

**Not in this entry.** The MCP tool (POLY-MODEL-UNITS-6), `vibe units` relation states beyond `resolved`/`missing`, a `--relations` flag, and any change to `vibe requirements`.

Entries that write `crates/vibe-cli/src/command_progress.rs`, `crates/vibe-cli/src/main.rs`, `crates/vibe-cli/src/cli.rs`, `crates/vibe-cli/src/cli/command.rs` or `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml` run one after another.
