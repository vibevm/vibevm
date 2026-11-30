# POLY-DIALECT-CLI-2

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe dialect check [--path <project>] [--json]` lowers every dialect row of the selected node in memory and prints the `vibe-dialect-check/1` document under `--json` (members `protocol`, `sources`, `diagnostics`) or the text form (`dialect-check: sources=<n> diagnostics=<n> errors=<n>`, one line per row, one line per diagnostic; only the header under `--quiet`); a row whose edition no recipe reads gives `recipe: null`, zeros and an `unsupported-edition` Error diagnostic; the exit code is 0 without Error diagnostics and 1 with one, and a path that is not a project gives exit 1 with one error line on standard error and no report.

**Write.** `crates/vibe-cli/src/commands/dialect.rs`, `crates/vibe-cli/tests/cli_dialect.rs`, `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test cli_dialect dialect_check`

**Depends on.** POLY-DIALECT-CLI-1, POLY-DIALECT-SCAN-1, POLY-DIALECT-ROW-2

**Read first.**
- `crates/vibe-cli/src/commands/dialect.rs` and `crates/vibe-cli/tests/cli_dialect.rs` (POLY-DIALECT-CLI-1).
- `crates/vibe-workspace/src/discovery.rs`: `Workspace::discover_selected(start) -> Result<SelectedWorkspace>` (`selected_root`, `selected: RelPath`, `workspace`); `crates/vibe-workspace/src/lib.rs`: `Workspace::iter_nodes() -> impl Iterator<Item = (&str, &Manifest)>`.
- `crates/vibe-core/src/manifest/source_descriptor/mod.rs`: `dialect_rows(manifest) -> Vec<(&SourceDescriptor, &DialectSource)>`.
- `crates/vibe-facts/src/scan/dialect.rs`: `capture_dialect_tree(node_root, directory, area, node_rows)`.
- `crates/vibe-dialect/src/registry.rs` (`recipe`, `area`), `src/diagnostic.rs` (`Diagnostic`, `Severity`, `UNSUPPORTED_EDITION`, `sort_diagnostics`).
- `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml`: DIALECT-COMMANDS, DIALECT-CHECK-REPORT, DIALECT-CHECK-TEXT, UNSUPPORTED-EDITION-REFUSES, DIALECT-SOURCE-TREE (node paths), DIAGNOSTIC-FIELDS.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-081#DIALECT-COMMANDS`, `spec://org.vibevm.core/vibevm/common/PROP-081#DIALECT-CHECK-REPORT`, `spec://org.vibevm.core/vibevm/common/PROP-081#DIALECT-CHECK-TEXT`. Status: all three become impl/done in this entry (step 4).

**Decisions already made.**
- The check before and after the work: the filter `dialect_check` matches no test in `cli_dialect` today, so the wrapper exits 1. After the work three tests run and pass.
- `DialectCommand` gains `Check(DialectCheckArgs)` with the doc line `/// Lower the dialect sources of the selected project in memory and print their diagnostics.`, and:
  ```rust
  /// Arguments of `vibe dialect check`.
  #[derive(Debug, clap::Args)]
  pub struct DialectCheckArgs {
      /// Project root, the selected node. Defaults to the current directory.
      #[arg(long, default_value = ".")]
      pub path: std::path::PathBuf,
  }
  ```
  `run` gains the arm `DialectCommand::Check(check_args) => Ok(check(ctx, &check_args)),` where `fn check(ctx: &Context, args: &DialectCheckArgs) -> Option<u8>` never returns an error to the composition root: a refusal prints one line `eprintln!("{error:#}")` on standard error and returns `Some(1)`, so no report and no second error rendering are printed.
- The report types, private to `dialect.rs`, field order = JSON member order:
  ```rust
  #[derive(Debug, serde::Serialize)]
  struct CheckReport {
      protocol: &'static str,
      sources: Vec<SourceReport>,
      diagnostics: Vec<vibe_dialect::Diagnostic>,
  }

  #[derive(Debug, serde::Serialize)]
  struct SourceReport {
      directory: String,
      dialect: String,
      edition: String,
      mount: String,
      recipe: Option<String>,
      files: usize,
      documents: usize,
      changes: usize,
  }
  ```
  with `const PROTOCOL: &str = "vibe-dialect-check/1";`.
- `check` does, in order: (1) `vibe_workspace::Workspace::discover_selected(&args.path)` (error → refusal); (2) the node manifest is the manifest of `selected.workspace.iter_nodes()` whose rel equals `selected.selected.as_str()` (none → refusal with the message `the selected path is not a node of its workspace`); (3) `let node_rows: &[SourceDescriptor] = match &manifest.package { Some(package) => package.sources.as_deref(), None => manifest.project.as_ref().and_then(|project| project.sources.as_deref()) }.unwrap_or(&[]);`; (4) for each `(row, source)` of `vibe_core::manifest::dialect_rows(manifest)` in order, with `directory = row.selector().path()`:
  - when `vibe_dialect::recipe(&source.dialect, &source.edition)` and `vibe_dialect::area(…)` are `Some`: `let tree = vibe_facts::capture_dialect_tree(&selected.selected_root, directory, area, node_rows)` (error → refusal); `let lowered = recipe.lower(&tree);`; the source row gets `recipe: Some(recipe.id().to_string())`, `files: tree.files.len()`, `documents: lowered.documents.len()`, `changes: lowered.changes.len()`; its diagnostics are `lowered.diagnostics`, passed through `vibe_dialect::sort_diagnostics`, then each `file` replaced by its node path (`file` itself when `directory == "."`, else `format!("{directory}/{file}")`);
  - otherwise: `recipe: None`, `files`, `documents`, `changes` all 0, and one diagnostic `Diagnostic { severity: Severity::Error, code: vibe_dialect::diagnostic::UNSUPPORTED_EDITION, message: format!("the source row for `{directory}` names the dialect edition `{}/{}`, which this vibe does not read; `vibe dialect list` shows the editions it reads", source.dialect, source.edition), file: None, start_line: None, end_line: None, address: None, fix: None }` (the message of PROP-081 UNSUPPORTED-EDITION-REFUSES; a diagnostic, not a refusal, so no code prefix);
  - the report's `diagnostics` are the rows' diagnostics concatenated in row order.
  (5) Output: with `ctx.is_json()` print `serde_json::to_string_pretty(&report)` (serialisation error → refusal); otherwise print the header `dialect-check: sources={} diagnostics={} errors={}` and, unless `ctx.is_quiet()`, one line per source `{mount} recipe={id or none} files={} documents={} changes={}` and one line per diagnostic `{severity} {code} {location} {message}`, where `severity` is `Severity::as_str`, and `location` is `{file}:{start}-{end}` with lines, `{file}` with a file and no lines, `-` without a file. (6) Return `Some(1)` when any diagnostic has `Severity::Error`, otherwise `None`. All printing uses `println!`.
- The node manifest is read through workspace discovery only; no lock, no dependency and no slot is read, and nothing is written.
- Gates: gated crate (no `unwrap`/`expect`), the file keeps its `specmark::scope!`, `check` gets `#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#DIALECT-CHECK-REPORT")]`. File budget: `dialect.rs` ends near 200 lines. Run `cargo fmt --all`, `cargo clippy -p vibe-cli --all-targets -- -D warnings`. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Add `DialectCheckArgs`, the `Check` variant, the report types and `check` to `commands/dialect.rs`.
2. Append to `crates/vibe-cli/tests/cli_dialect.rs` (add `use std::fs;` below the module doc comment):
   ```rust
   fn project(sources: &str) -> tempfile::TempDir {
       let root = tempfile::tempdir().unwrap();
       fs::write(
           root.path().join("vibe.toml"),
           format!("[project]\ngroup = 'org.acme'\nname = 'auth'\nversion = '1.0.0'\n{sources}"),
       )
       .unwrap();
       root
   }

   const UNREAD: &str = "[[project.sources]]\ndirectory = 'openspec'\nmedia = 'text/markdown'\ninterpretation = 'dialect'\nrole = 'spec'\nloading = 'scan'\ndialect = 'openspec'\nedition = '9.9'\nmount = 'openspec'\n";

   #[test]
   fn dialect_check_of_a_project_without_dialect_rows_is_empty() {
       let user = UserScratch::new();
       let root = project("");
       let output = user
           .vibe()
           .args(["dialect", "check", "--json", "--path"])
           .arg(root.path())
           .output()
           .unwrap();
       assert_eq!(output.status.code(), Some(0));
       let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
       assert_eq!(
           report,
           serde_json::json!({"protocol": "vibe-dialect-check/1", "sources": [], "diagnostics": []})
       );
   }

   #[test]
   fn dialect_check_reports_an_edition_no_recipe_reads() {
       let user = UserScratch::new();
       let root = project(UNREAD);
       let message = "the source row for `openspec` names the dialect edition `openspec/9.9`, which this vibe does not read; `vibe dialect list` shows the editions it reads";
       let json = user
           .vibe()
           .args(["dialect", "check", "--json", "--path"])
           .arg(root.path())
           .output()
           .unwrap();
       assert_eq!(json.status.code(), Some(1));
       let report: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
       assert_eq!(
           report,
           serde_json::json!({
               "protocol": "vibe-dialect-check/1",
               "sources": [{
                   "directory": "openspec", "dialect": "openspec", "edition": "9.9",
                   "mount": "openspec", "recipe": null, "files": 0, "documents": 0, "changes": 0
               }],
               "diagnostics": [{
                   "severity": "error", "code": "unsupported-edition", "message": message,
                   "file": null, "start_line": null, "end_line": null, "address": null, "fix": null
               }]
           })
       );
       let text = user
           .vibe()
           .args(["dialect", "check", "--path"])
           .arg(root.path())
           .output()
           .unwrap();
       assert_eq!(text.status.code(), Some(1));
       assert_eq!(
           String::from_utf8(text.stdout).unwrap(),
           format!(
               "dialect-check: sources=1 diagnostics=1 errors=1\nopenspec recipe=none files=0 documents=0 changes=0\nerror unsupported-edition - {message}\n"
           )
       );
       let quiet = user
           .vibe()
           .args(["dialect", "check", "--quiet", "--path"])
           .arg(root.path())
           .output()
           .unwrap();
       assert_eq!(
           String::from_utf8(quiet.stdout).unwrap(),
           "dialect-check: sources=1 diagnostics=1 errors=1\n"
       );
   }

   #[test]
   fn dialect_check_of_a_path_that_is_no_project_refuses_without_a_report() {
       let user = UserScratch::new();
       let empty = tempfile::tempdir().unwrap();
       let output = user
           .vibe()
           .args(["dialect", "check", "--json", "--path"])
           .arg(empty.path())
           .output()
           .unwrap();
       assert_eq!(output.status.code(), Some(1));
       assert!(output.stdout.is_empty());
       assert_eq!(String::from_utf8(output.stderr).unwrap().trim_end().lines().count(), 1);
   }
   ```
   (The global flags `--json` and `--quiet` may follow the subcommand, as in `tests/cli_check_field.rs`; `tempfile` is a dev-dependency of `vibe-cli`.)
3. Run the check (3 passed), then `bash tools/cargo-test-ran.sh -p vibe-cli --test cli_dialect` (all four), `cargo fmt --all`, `cargo clippy -p vibe-cli --all-targets -- -D warnings`.
4. In `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml` change `status="spec/done"` to `status="impl/done"` in `<DIALECT-COMMANDS fact="true" status="spec/done">`, `<DIALECT-CHECK-REPORT fact="true" status="spec/done">` and `<DIALECT-CHECK-TEXT fact="true" status="spec/done">` (each once). Change no other byte. Commit the Write list together.

**Not in this entry.** Writing the mirror, reading dependencies or the lock, an MCP tool, registering `vibe-dialect-check/1` as a format, and a recipe (a test with a real edition comes with POLY-DIALECT-MIRROR-2).

Entries that write `crates/vibe-cli/src/commands/dialect.rs`, `crates/vibe-cli/tests/cli_dialect.rs` or `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml` run one after another.
