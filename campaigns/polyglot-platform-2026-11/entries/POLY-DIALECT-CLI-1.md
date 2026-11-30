# POLY-DIALECT-CLI-1

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe dialect list` prints the ids of the registry's recipes, one `<dialect>/<edition>#<revision>` per line in the order of `vibe_dialect::recipes()` (nothing for an empty registry), prints them as one JSON array of strings under `--json`, exits 0, and refuses an argument as a usage error (exit 2); `dialect` is a top-level command of the policy inventory.

**Write.** `crates/vibe-cli/Cargo.toml`, `Cargo.lock`, `crates/vibe-cli/src/commands/dialect.rs` (new), `crates/vibe-cli/src/commands/mod.rs`, `crates/vibe-cli/src/cli/command.rs`, `crates/vibe-cli/src/main.rs`, `crates/vibe-cli/src/command_progress.rs`, `crates/vibe-cli/tests/cli_dialect.rs` (new)

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test cli_dialect`

**Depends on.** POLY-DIALECT-CRATE-2

**Read first.**
- `crates/vibe-cli/src/cli/command.rs`: `enum Command`, the variant `Requirements(RequirementsArgs),` and the variants that take their args from a command module (`Facts(crate::commands::facts::FactsArgs)`, `Why(crate::commands::why::WhyArgs)`).
- `crates/vibe-cli/src/main.rs`: the dispatch `Command::Requirements(args) => commands::requirements::run(&ctx, args),` and the `Command::Remap(args) => match … { Ok(Some(code)) => { return ExitCode::from(…); } … }` arm (the pattern for a command that sets its own exit code).
- `crates/vibe-cli/src/command_progress.rs`: `TOP_LEVEL_COMMANDS` (sorted; `"deployments",` then `"dl",`), `fn policy` (the arm `Command::Requirements(_) => FiniteFallback("Command requirements"),`), and the test `top_level_policy_inventory_matches_clap` in `command_progress/tests.rs`.
- `crates/vibe-cli/src/commands/mod.rs`: `pub mod deploy;` then `pub mod dl;`.
- `crates/vibe-cli/src/commands/requirements.rs`: `ctx.is_json()`, printing with `println!`.
- `crates/vibe-cli/src/composition.rs`: the `matches!` lists (`project_preview`, `admit_no_recommends`, `needs_global_registry`) name no read-only query and are not edited.
- `crates/vibe-cli/tests/cli_check_field.rs`: `mod common; use common::UserScratch;` and `user.vibe().args([...]).output()`.
- `crates/vibe-dialect/src/registry.rs`: `recipes()`.

**Spec.** In part `spec://org.vibevm.core/vibevm/common/PROP-081#DIALECT-COMMANDS` (the `list` half; `check` and the status edit are POLY-DIALECT-CLI-2).

**Decisions already made.**
- The check before and after the work: no test target `cli_dialect` exists today, so cargo fails and the wrapper exits non-zero. After the work one test runs and passes.
- `crates/vibe-cli/Cargo.toml`: add `vibe-dialect.workspace = true` directly after the line `vibe-facts.workspace = true` of `[dependencies]`, unless that exact line is already there (POLY-LINK-CHANGES-3 adds the same line and may land first; a second copy is a duplicate key); building updates `Cargo.lock`, commit it.
- `crates/vibe-cli/src/commands/dialect.rs`, exactly (POLY-DIALECT-CLI-2 adds the `Check` variant and its function to this file):
  ```rust
  //! `vibe dialect`: the dialect editions this vibe reads and the dialect sources
  //! of a project (PROP-081 §10).

  specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#DIALECT-COMMANDS");

  use anyhow::Result;
  use specmark::spec;

  use crate::output::Context;

  /// `vibe dialect`: list the editions this vibe reads, or check the dialect
  /// sources of a project.
  #[derive(Debug, clap::Args)]
  pub struct DialectArgs {
      #[command(subcommand)]
      pub command: DialectCommand,
  }

  /// The subcommands of `vibe dialect`.
  #[derive(Debug, clap::Subcommand)]
  pub enum DialectCommand {
      /// Print the recipes of the registry, one `<dialect>/<edition>#<revision>` per line.
      List,
  }

  /// Run one `vibe dialect` subcommand. `Ok(Some(code))` asks the composition
  /// root to exit with that code after the output is written.
  #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#DIALECT-COMMANDS")]
  pub fn run(ctx: &Context, args: DialectArgs) -> Result<Option<u8>> {
      match args.command {
          DialectCommand::List => {
              list(ctx)?;
              Ok(None)
          }
      }
  }

  fn list(ctx: &Context) -> Result<()> {
      let ids: Vec<String> = vibe_dialect::recipes()
          .iter()
          .map(ToString::to_string)
          .collect();
      if ctx.is_json() {
          println!("{}", serde_json::to_string(&ids)?);
      } else {
          for id in ids {
              println!("{id}");
          }
      }
      Ok(())
  }
  ```
  Under `--json` the list is one JSON array of the id strings (`[]` for an empty registry); PROP-081 names only the line form, and this is the one JSON form of the same answer. `--quiet` does not change the output.
- `cli/command.rs`: add, directly after the `Requirements(RequirementsArgs),` variant, the variant below; clap names it `dialect`:
  ```rust
      /// The dialect editions this vibe reads, and the lowering of a project's
      /// dialect sources with its diagnostics (PROP-081). Reads no dependency and
      /// writes nothing.
      Dialect(crate::commands::dialect::DialectArgs),
  ```
- `commands/mod.rs`: insert `pub mod dialect;` between `pub mod deploy;` and `pub mod dl;`.
- `main.rs`: directly after `Command::Requirements(args) => commands::requirements::run(&ctx, args),` add:
  ```rust
              Command::Dialect(args) => match commands::dialect::run(&ctx, args) {
                  Ok(Some(code)) => return ExitCode::from(code),
                  Ok(None) => Ok(()),
                  Err(error) => Err(error),
              },
  ```
- `command_progress.rs`: insert `"dialect",` between `"deployments",` and `"dl",` in `TOP_LEVEL_COMMANDS` (the inventory test compares the sorted clap names); add `Command::Dialect(_) => FastMetadata,` directly after `Command::Requirements(_) => FiniteFallback("Command requirements"),` (bounded reads of one project; no fallback task, so the early return of `main` leaves no open task). No other match on `Command` is exhaustive; `composition.rs` is not edited.
- Gates the focused check does not run: `vibe-cli` is gated (no `unwrap`/`expect` in production code; it is a binary crate, so no doctest is required for its items); the new file starts with `specmark::scope!`. File budget: `command_progress.rs` has 581 lines and grows by 2 (other milestones add commands too; it must stay at or under 600), `main.rs` 475 (+5), `cli/command.rs` 361 (+4), `commands/mod.rs` 99 (+1). Run `cargo test -p vibe-cli --bin vibe command_progress` (the inventory test), `cargo fmt --all`, `cargo clippy -p vibe-cli --all-targets -- -D warnings`. CLI tests use `vibe_test_support::UserScratch` through `tests/common`.

**Tests and steps.**
1. Add the dependency; create `commands/dialect.rs`; register it in `commands/mod.rs`; add the `Command` variant, the dispatch arm, the inventory name and the policy arm.
2. Create `crates/vibe-cli/tests/cli_dialect.rs` exactly (POLY-DIALECT-CLI-2 appends its tests to this file):
   ```rust
   //! `vibe dialect list` and `vibe dialect check` (PROP-081 #DIALECT-COMMANDS).

   mod common;

   use common::UserScratch;

   #[test]
   fn dialect_list_prints_the_registry() {
       let user = UserScratch::new();
       let output = user.vibe().args(["dialect", "list"]).output().unwrap();
       assert_eq!(output.status.code(), Some(0));
       let expected: String = vibe_dialect::recipes()
           .iter()
           .map(|id| format!("{id}\n"))
           .collect();
       assert_eq!(String::from_utf8(output.stdout).unwrap(), expected);
       let json = user.vibe().args(["dialect", "list", "--json"]).output().unwrap();
       assert_eq!(json.status.code(), Some(0));
       let ids: Vec<String> = serde_json::from_slice(&json.stdout).unwrap();
       let names: Vec<String> = vibe_dialect::recipes().iter().map(ToString::to_string).collect();
       assert_eq!(ids, names);
       let extra = user.vibe().args(["dialect", "list", "extra"]).output().unwrap();
       assert_eq!(extra.status.code(), Some(2));
   }
   ```
3. Run the check (1 passed), then `cargo test -p vibe-cli --bin vibe command_progress`, `cargo fmt --all`, `cargo clippy -p vibe-cli --all-targets -- -D warnings`. Commit the Write list together.

**Not in this entry.** `vibe dialect check` (POLY-DIALECT-CLI-2); an MCP tool; a registered format for the list; any change to `composition.rs`.

Entries that write `crates/vibe-cli/src/command_progress.rs`, `crates/vibe-cli/src/main.rs`, `crates/vibe-cli/src/cli/command.rs`, `crates/vibe-cli/src/commands/mod.rs`, `crates/vibe-cli/Cargo.toml` or `Cargo.lock` run one after another, including POLY-MODEL-UNITS-5 and the command entries of POLY-OVERLAY and POLY-PROCESS.
