# POLY-PROCESS-STATUS-2

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe process status --change <id> [--json] [--path <project>]` prints the `vibe-process-status/1` document alone on stdout with `--json`, the text form otherwise and only its header line with `--quiet`, exits 0 after a report whatever the states, exits 1 with one error and no report on a refusal, exits 2 without `--change`, and writes no file.

**Write.** `crates/vibe-cli/src/cli/process.rs` (new), `crates/vibe-cli/src/cli.rs`, `crates/vibe-cli/src/cli/command.rs`, `crates/vibe-cli/src/commands/process.rs` (new), `crates/vibe-cli/src/commands/mod.rs`, `crates/vibe-cli/src/main.rs`, `crates/vibe-cli/src/command_progress.rs`, `crates/vibe-cli/tests/cli_process_status.rs` (new), `vibevm/vibespecs/common/PROP-084-process-status.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test cli_process_status`

**Depends on.** POLY-PROCESS-STATUS-1

**Read first.**
- `crates/vibe-requirements/src/process.rs` (POLY-PROCESS-STATUS-1): `process_status`, `render_text`, `ProcessStatus`, `ProcessError`
- `crates/vibe-cli/src/cli.rs`: the `mod ..;` list and the `pub use ..::*;` list (for example `mod transfers;` / `pub use transfers::*;`)
- `crates/vibe-cli/src/cli/transfers.rs`: an args struct with a `#[command(subcommand)]` and a `clap::Subcommand` enum
- `crates/vibe-cli/src/cli/command.rs`: `enum Command`, the variant `Friends(crate::commands::friends::FriendsArgs),`
- `crates/vibe-cli/src/commands/requirements.rs`: `emit` (JSON with `println!` of `serde_json::to_string_pretty`, `ctx.is_quiet()` with `ctx.summary(text.lines().next().unwrap_or_default())`, else `print!`)
- `crates/vibe-cli/src/main.rs`: the dispatch arm `Command::Friends(args) => commands::friends::run(&ctx, args),`
- `crates/vibe-cli/src/command_progress.rs`: `TOP_LEVEL_COMMANDS` (sorted; its test `top_level_policy_inventory_matches_clap` compares it with clap), the arm `Command::Ai(_) | Command::Secrets(_) => FastMetadata,` of `fn policy`
- `crates/vibe-cli/tests/cli_requirements.rs`: the `UserScratch` use and `quiet_output_stays_one_bounded_line`

**Spec.** spec://org.vibevm.core/vibevm/common/PROP-084#STATUS-COMMAND, #STATUS-IS-READ-ONLY, #STATUS-REPORT, #STATUS-TEXT-FORM (all under spec://org.vibevm.core/vibevm/common/PROP-084). Status: these four become impl/done in this entry (step 6).

**Decisions already made.**
- `process` is a new top-level command with one subcommand, `status`. Arguments in `crates/vibe-cli/src/cli/process.rs`, exactly:
  ```rust
  //! Argument structs for `vibe process`, the status of a change's declared
  //! process (PROP-084 ##STATUS-COMMAND). The hub re-exports them, so
  //! `crate::cli::ProcessArgs` is the address.

  specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-084#STATUS-COMMAND");

  use std::path::PathBuf;

  /// `vibe process` — the declared process of a change (PROP-084).
  #[derive(Debug, clap::Args)]
  pub struct ProcessArgs {
      #[command(subcommand)]
      pub command: ProcessSubcommand,
  }

  /// The verbs of `vibe process`.
  #[derive(Debug, clap::Subcommand)]
  pub enum ProcessSubcommand {
      /// Which artifacts of one change exist, which can be written now and
      /// which wait for another. Read-only: no write, no network.
      Status(ProcessStatusArgs),
  }

  /// Arguments of `vibe process status`.
  #[derive(Debug, clap::Args)]
  pub struct ProcessStatusArgs {
      /// The change: its id, `native:<id>` or `<mount>:<name>`.
      #[arg(long, value_name = "ID")]
      pub change: String,

      /// Project root; defaults to the current directory.
      #[arg(long, default_value = ".")]
      pub path: PathBuf,
  }
  ```
  `cli.rs` gains `mod process;` and `pub use process::*;` beside the other pairs.
- `Command` gains, directly after `Friends(crate::commands::friends::FriendsArgs),`:
  ```rust
      /// The declared process of a change (PROP-084): `vibe process status
      /// --change <id>` shows which artifacts of the change exist, which can
      /// be written now and which wait for another. Read-only; `--json`
      /// prints the `vibe-process-status/1` document exactly.
      Process(ProcessArgs),
  ```
- `crates/vibe-cli/src/commands/process.rs`, exactly:
  ```rust
  //! `vibe process status` (PROP-084 ##STATUS-COMMAND): a parser and a
  //! printer over `vibe_requirements::process::process_status`.

  specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-084#STATUS-COMMAND");

  use anyhow::Result;

  use crate::cli::{ProcessArgs, ProcessSubcommand};
  use crate::output::Context;

  /// Print the status of one change's standard process; a refusal is an
  /// error, so the command exits 1 and prints no report.
  #[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-084#STATUS-COMMAND")]
  pub fn run(ctx: &Context, args: ProcessArgs) -> Result<()> {
      match args.command {
          ProcessSubcommand::Status(status) => {
              let report =
                  vibe_requirements::process::process_status(&status.path, &status.change)?;
              if ctx.is_json() {
                  println!("{}", serde_json::to_string_pretty(&report)?);
                  return Ok(());
              }
              let text = vibe_requirements::process::render_text(&report);
              if ctx.is_quiet() {
                  ctx.summary(text.lines().next().unwrap_or_default());
              } else {
                  print!("{text}");
              }
              Ok(())
          }
      }
  }
  ```
- Registration: `commands/mod.rs` gets `pub mod process;` between `pub mod prefs;` and `pub mod progress;`; `main.rs` gets `Command::Process(args) => commands::process::run(&ctx, args),` directly after the `Command::Friends(args) => ..` arm; `command_progress.rs` gets `"process",` in `TOP_LEVEL_COMMANDS` between `"prefs",` and `"progress",` (byte order: `process` < `progress`), and its arm `Command::Ai(_) | Command::Secrets(_) => FastMetadata,` becomes `Command::Ai(_) | Command::Secrets(_) | Command::Process(_) => FastMetadata,` (a bounded read whose own output suffices; no second line in the file). The `matches!` lists of `composition.rs` (`project_preview`, `admit_no_recommends`, `needs_global_registry`) name only installing and registry commands, never a read-only query, and are not edited.
- Exit codes: a report exits 0 whatever the states (STATUS-COMMAND); a `ProcessError` returns through `?` and the composition root prints it and exits 1 (with `--json` the error document goes to stderr and stdout stays empty); clap exits 2 without `--change`.
- Gates: vibe-cli is gated: no `unwrap`/`expect` in production code (`unwrap_or_default` is allowed); new files start with `specmark::scope!`. File budget 600 (`wc -l` each file before the edit): `command_progress.rs` is 581 lines at planning, before the base entry ADV-SDD-CHANGE-READ-3 adds `change` (+2); POLY-MODEL-UNITS-5 (`units`, +2) and POLY-DIALECT-CLI-1 (`dialect`, +2) add their commands too; this entry adds exactly 1 line (`"process",` in `TOP_LEVEL_COMMANDS`; the `Ai | Secrets` arm grows on its own line), so the file stays near 588 and under 600. `main.rs` 475 (+1), `cli/command.rs` 361 (+6), `cli.rs` 376 (+2), `commands/mod.rs` 99 (+1). CLI tests use `vibe_test_support::UserScratch`. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Create `cli/process.rs`; add `mod process;` / `pub use process::*;` to `cli.rs`; add the `Process(ProcessArgs)` variant.
2. Create `commands/process.rs`; register it in `commands/mod.rs`, `main.rs` and `command_progress.rs` as decided.
3. Create `crates/vibe-cli/tests/cli_process_status.rs`:
   ```rust
   //! End-to-end coverage of `vibe process status` (PROP-084 ##STATUS-COMMAND).

   specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-084#STATUS-COMMAND");

   use std::collections::BTreeMap;
   use std::fs;
   use std::path::{Path, PathBuf};

   use vibe_test_support::UserScratch;

   const CHANGE: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../formats/corpora/change-manifest/e1/valid/representative.toml"));
   const ID: &str = "chg-0123456789abcdef0123456789abcdef";

   fn write(root: &Path, rel: &str, text: &str) {
       let path = root.join(rel);
       fs::create_dir_all(path.parent().unwrap()).unwrap();
       fs::write(path, text).unwrap();
   }

   fn change_dir() -> String {
       vibe_core::machine_json_path(&vibe_core::layout::current_specs_root().join("changes").join(ID))
   }

   fn project() -> tempfile::TempDir {
       let root = tempfile::tempdir().unwrap();
       write(root.path(), "vibe.toml", "[project]\ngroup = \"org.fixture\"\nname = \"alpha\"\nversion = \"1.0.0\"\n");
       write(root.path(), &format!("{}/change.toml", change_dir()), CHANGE);
       write(root.path(), &format!("{}/intent.md", change_dir()), "# Intent\n");
       root
   }

   fn snapshot(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
       let mut out = BTreeMap::new();
       let mut pending = vec![root.to_path_buf()];
       while let Some(dir) = pending.pop() {
           for entry in fs::read_dir(dir).unwrap() {
               let path = entry.unwrap().path();
               if path.is_dir() {
                   pending.push(path);
               } else {
                   out.insert(path.strip_prefix(root).unwrap().to_path_buf(), fs::read(&path).unwrap());
               }
           }
       }
       out
   }

   fn status(user: &UserScratch, root: &Path, args: &[&str]) -> std::process::Output {
       user.vibe().args(args).arg("--path").arg(root).output().unwrap()
   }
   ```
4. Tests:
   - `json_prints_exactly_the_status_document`: `status(&user, root, &["--json", "process", "status", "--change", ID])` succeeds; stdout parses as one JSON value equal to `serde_json::json!({"protocol": "vibe-process-status/1", "change": ID, "directory": change_dir(), "dialect": "native", "edition": null, "mount": null, "process": "native", "artifacts": [{"id": "intent", "state": "done", "skipped": false, "files": ["intent.md"], "missing": []}, {"id": "acceptance", "state": "ready", "skipped": false, "files": [], "missing": []}, {"id": "delta", "state": "waiting", "skipped": false, "files": [], "missing": ["acceptance"]}, {"id": "work", "state": "waiting", "skipped": false, "files": [], "missing": ["acceptance"]}]})`; in the stdout text the keys `"protocol"`, `"change"`, `"directory"`, `"dialect"`, `"edition"`, `"mount"`, `"process"`, `"artifacts"` first occur in this order.
   - `text_and_quiet_forms`: without `--json` stdout equals exactly
     ```
     process-status: change=chg-0123456789abcdef0123456789abcdef process=native dialect=native artifacts=4
     intent state=done files=1
     acceptance state=ready files=0
     delta state=waiting files=0 needs=acceptance
     work state=waiting files=0 needs=acceptance
     ```
     (each line ending in `\n`); with `--quiet` stdout is exactly the first of these lines and a `\n`.
   - `refusals_exit_one_and_print_no_report`: `["process", "status", "--change", "nope"]` exits with code 1, its stdout is empty and its stderr contains ``no change `nope` in this project``; `["--json", "process", "status", "--change", "nope"]` exits with code 1 and an empty stdout; `["process", "status"]` exits with code 2.
   - `the_command_writes_nothing`: `snapshot(root)` before equals `snapshot(root)` after running the JSON, the text and the refusing invocation above, and `root.join(".vibe")` does not exist.
5. Run the check, then `cargo test -p vibe-cli --bin vibe command_progress` (the inventory test), `cargo fmt -p vibe-cli` and `cargo clippy -p vibe-cli --all-targets -- -D warnings`.
6. In `vibevm/vibespecs/common/PROP-084-process-status.xml` change `status="spec/done"` to `status="impl/done"` in exactly these opening tags, each occurring once: `<STATUS-COMMAND fact="true" status="spec/done">`, `<STATUS-IS-READ-ONLY fact="true" status="spec/done">`, `<STATUS-REPORT fact="true" status="spec/done">`, `<STATUS-TEXT-FORM fact="true" status="spec/done">`. Change no other byte.

**Not in this entry.** An MCP tool, more `vibe process` verbs, colour or blocks in the text form, a dialect fixture (POLY-PROCESS-TRIAL-1), and any change to `vibe-requirements`.

Entries that write `crates/vibe-cli/src/command_progress.rs`, `crates/vibe-cli/src/main.rs`, `crates/vibe-cli/src/cli.rs`, `crates/vibe-cli/src/cli/command.rs`, `crates/vibe-cli/src/commands/mod.rs` or `vibevm/vibespecs/common/PROP-084-process-status.xml` run one after another.
