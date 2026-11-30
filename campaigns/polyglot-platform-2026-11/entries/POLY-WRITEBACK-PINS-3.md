# POLY-WRITEBACK-PINS-3

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe change pin <id> [--refresh]`, where `<id>` names an open OpenSpec change by the rule of `vibe change show` (POLY-LINK-CHANGES-2 `resolve`, for example `openspec:shorten`), writes the change's `openspec/changes/<name>/vibe-change.toml` in canonical form and no other file, leaves it untouched when its bytes would not change, prints `vibe-change-pin/1` under `--json`, and exits 1 without writing when the file is refused or was computed by another recipe and `--refresh` is not given, or when the id names no change.

**Write.** `crates/vibe-cli/src/commands/change/pin.rs`, `crates/vibe-cli/src/commands/change/mod.rs`, `crates/vibe-cli/tests/cli_change_pin_openspec.rs` (new), `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml`, `vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test cli_change_pin_openspec`

**Depends on.** POLY-WRITEBACK-PINS-2, POLY-OVERLAY-PINS, POLY-LINK-CHANGES-2, POLY-LINK-CHANGES-3

**Read first.**
- `crates/vibe-cli/src/commands/change/pin.rs` (exists once POLY-OVERLAY-PINS is done): `pub(super) fn run(ctx: &crate::output::Context, args: crate::cli::ChangePinArgs) -> anyhow::Result<()>`, its node resolution with `with_context`, its JSON printing with `println!("{}", serde_json::to_string_pretty(&report)?)`, its text output and its `write_atomic(..).map_err(vibe_safefs::PublishError::into_report)?` call.
- `crates/vibe-cli/src/commands/change/mod.rs`: the dispatcher `pub(crate) fn run(ctx, args) -> anyhow::Result<Option<u8>>` and its arm `ChangeSubcommand::Pin(args) => pin::run(ctx, args).map(|()| None),`; `Some(code)` is the exit code `main.rs` returns.
- `crates/vibe-cli/src/cli/change/write.rs`: `ChangePinArgs { id, refresh, path }`.
- `crates/vibe-requirements/src/change/pin_dialect.rs` (POLY-WRITEBACK-PINS-2): `plan_dialect_pins(read, change, refresh) -> Option<DialectPins>`, `DialectPins { report, path, text, refused }`.
- `crates/vibe-requirements/src/change/model/dialect.rs` (POLY-LINK-CHANGES-1 and -2, made public by POLY-WRITEBACK-PINS-2): `read_dialect_changes(selected) -> Result<DialectChanges, ModelError>`, `pub enum Named<'a> { Native(&'a str), Dialect(&'a DialectChange) }`, `pub fn resolve<'a>(read: &'a DialectChanges, id: &'a str) -> Result<Named<'a>, ModelError>`, `DialectChanges::documents`, `DocumentSet::live_unit(address)`.
- `crates/vibe-requirements/src/change/report.rs` (POLY-LINK-CHANGES-2): `show_change`, the one other caller of `resolve`, as the pattern to follow.
- `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml`: PIN-COMMAND-FOR-OPENSPEC, PINS-FILE; `PROP-080-overlay-operations-and-fold.xml`: PIN-COMMAND, PIN-REPORT, PIN-DIALECT-STORAGE, REPORTS-PRINTED-EXACTLY.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-082#PIN-COMMAND-FOR-OPENSPEC`, `spec://org.vibevm.core/vibevm/common/PROP-080#PIN-DIALECT-STORAGE`. Status: both become impl/done in this entry (step 5): the command computes, keeps, refreshes, drops and writes the pins of a dialect change in the edition's own file, and freshness reads them (POLY-LINK-CHANGES).

**Decisions already made.**
- The check before and after the work: no test target `cli_change_pin_openspec` exists today, so cargo fails and the wrapper exits non-zero. After the work two tests run and pass.
- Which change an id names: the rule of `vibe change show` and `vibe change check` (POLY-LINK-CHANGES-2), with no rule of its own. After resolving the node, `pin.rs` reads `let read = vibe_requirements::change::read_dialect_changes(&selected)?;` (a refusal, such as an edition no recipe reads, exits 1 through the error path) and matches `vibe_requirements::change::resolve(&read, &args.id)?` (an unknown `<mount>:<name>` or an ambiguous name exits 1 through the error path, with the `ModelError` text): `Named::Native(id)` runs the native path with `id` where it used `&args.id` (so `native:<id>` works too) and nothing else of it changes; `Named::Dialect(change)` runs the dialect path with `let pins = plan_dialect_pins(&read, change, args.refresh).ok_or_else(|| anyhow::anyhow!("violates REQ spec://org.vibevm.core/vibevm/common/PROP-082#PIN-COMMAND-FOR-OPENSPEC: no recipe reads the change `{}` ; fix: report this as a defect", change.id))?;` (`resolve` only gives changes of `read`, whose recipe exists, so this error does not happen). `vibe change apply` and `vibe change close` name changes the same way (POLY-WRITEBACK-APPLY-6, -9).
- The tests name the change in its qualified form, `openspec:shorten`; a bare `shorten` names the same change by the rule of `resolve`, because the project has no native change of that id.
- `pin::run` now returns `anyhow::Result<Option<u8>>` and the dispatcher arm becomes `ChangeSubcommand::Pin(args) => pin::run(ctx, args),`. The native path ends with `Ok(None)` where it ended with `Ok(())`; nothing else of it changes.
- The dialect path: when `pins.text` is `Some(text)`, write it with `vibe_safefs::Project::open(&selected.selected_root)?.write_atomic(&pins.path, text.as_bytes()).map_err(vibe_safefs::PublishError::into_report)?;` (`pins.path` is the node-relative path with `/`; the change directory exists). Then print: under `ctx.is_json()` `println!("{}", serde_json::to_string_pretty(&pins.report)?);` (the document alone, as the native path prints it); otherwise, each line ending in `\n`, the header `change <shown>: <n> pin(s) written` where `<shown>` is `dialect::shown_id(&change.id, Some(&change.mount))` and `<n>` is the number of rows whose `after` is `Some` and differs from `before` when the file was written and 0 when it was not, one line per row `  <id> <before or -> -> <after or ->`, and `dialect::diagnostic_line(diagnostic)` per diagnostic (`crates/vibe-cli/src/commands/change/dialect.rs`, POLY-LINK-CHANGES-3, reached from `pin.rs` as `super::dialect`), so every `vibe change` verb shows a dialect change and a diagnostic in one form. Return `Ok(Some(crate::exit_code::GENERAL))` when `pins.refused`, else `Ok(None)`. A refused plan is not an error: the report is printed and the exit code is 1, with no error message.
- Gates: vibe-cli is gated: no `unwrap` or `expect` in `pin.rs` (tests may unwrap). File budget 600: `pin.rs` grows by about 40 lines (`wc -l`). clippy `-D warnings`. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Change the signature of `pin::run`, its native ending and the dispatcher arm; add the dialect path as decided.
2. Create `crates/vibe-cli/tests/cli_change_pin_openspec.rs` with `//! \`vibe change pin\` on an OpenSpec change (PROP-082 PIN-COMMAND-FOR-OPENSPEC).` as its first line, then `use std::collections::BTreeMap;`, `use std::fs;`, `use std::path::{Path, PathBuf};`, `use vibe_test_support::UserScratch;`, the constants `MANIFEST`, `SESSION` and `DELTA` with exactly the bytes of the constants of the same names in `crates/vibe-requirements/src/change/dialect_pin_cases.rs` (POLY-WRITEBACK-PINS-2; a test binary cannot import them), and:
   ```rust
   const PINS_PATH: &str = "openspec/changes/shorten/vibe-change.toml";
   const RECIPE: &str = "openspec/2.2#1";

   fn write(root: &Path, path: &str, text: &str) {
       let file = root.join(path);
       fs::create_dir_all(file.parent().unwrap()).unwrap();
       fs::write(file, text).unwrap();
   }

   fn project() -> tempfile::TempDir {
       let root = tempfile::tempdir().unwrap();
       write(root.path(), "vibe.toml", MANIFEST);
       write(root.path(), "openspec/specs/session/spec.md", SESSION);
       write(root.path(), "openspec/changes/shorten/specs/session/spec.md", DELTA);
       root
   }

   fn vibe(root: &Path, args: &[&str]) -> std::process::Output {
       UserScratch::new().vibe().args(args).arg("--path").arg(root).output().unwrap()
   }

   fn snapshot(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
       fn walk(dir: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
           for entry in fs::read_dir(dir).unwrap() {
               let path = entry.unwrap().path();
               if path.is_dir() {
                   walk(&path, out);
               } else {
                   out.insert(path.clone(), fs::read(&path).unwrap());
               }
           }
       }
       let mut out = BTreeMap::new();
       walk(root, &mut out);
       out
   }

   fn idle_digest(root: &Path) -> String {
       let read = vibe_requirements::change::read_dialect_changes(
           &vibe_workspace::Workspace::discover_selected(root).unwrap(),
       )
       .unwrap();
       vibe_specdoc::unit_digest(
           read.documents
               .live_unit("spec://org.acme/auth/openspec/session#Idle_timeout")
               .unwrap(),
       )
   }

   fn canonical(recipe: &str, replace_base: &str) -> String {
       format!(
           "schema = 1\nrecipe = \"{recipe}\"\n\n[[pin]]\ncapability = \"session\"\nclass = \"add\"\nkey = \"Remember me\"\nbase = \"absent\"\n\n[[pin]]\ncapability = \"session\"\nclass = \"replace\"\nkey = \"Idle timeout\"\nbase = \"{replace_base}\"\n"
       )
   }
   ```
3. Test `pin_writes_the_pins_file_of_an_openspec_change` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#PIN-COMMAND-FOR-OPENSPEC")]`: `let root = project(); let digest = idle_digest(root.path()); let before = snapshot(root.path());`; `vibe(root.path(), &["change", "pin", "openspec:missing"]).status.code() == Some(1)` and `snapshot(root.path()) == before`; `vibe(root.path(), &["change", "pin", "openspec:shorten"])` succeeds; `fs::read_to_string(root.path().join(PINS_PATH)).unwrap() == canonical(RECIPE, &digest)`; `snapshot(root.path())` without the key `root.path().join(PINS_PATH)` equals `before`. `let written = snapshot(root.path());` then `vibe(root.path(), &["--json", "change", "pin", "openspec:shorten"])` succeeds, its stdout parses as one JSON value with `["protocol"] == "vibe-change-pin/1"`, `["change"] == "shorten"` and `["operations"][1] == serde_json::json!({"id": "op-replace-617b4267f15a", "before": digest, "after": digest})`, and `snapshot(root.path()) == written` (bytes that would not change are not written).
4. Test `a_foreign_pins_file_needs_refresh` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#PIN-DIALECT-STORAGE")]`: `let root = project(); let digest = idle_digest(root.path()); let foreign = canonical("openspec/2.1#1", &digest); write(root.path(), PINS_PATH, &foreign);`. `vibe(root.path(), &["change", "pin", "openspec:shorten"]).status.code() == Some(1)` and the file still equals `foreign`; `vibe(root.path(), &["change", "pin", "openspec:shorten", "--refresh"])` succeeds and the file equals `canonical(RECIPE, &digest)`; `root.path().join("openspec/changes/shorten/delta.toml")` does not exist.
5. In `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml` replace `<PIN-COMMAND-FOR-OPENSPEC fact="true" status="spec/done">` with `<PIN-COMMAND-FOR-OPENSPEC fact="true" status="impl/done">`; in `vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml` replace `<PIN-DIALECT-STORAGE fact="true" status="spec/done">` with `<PIN-DIALECT-STORAGE fact="true" status="impl/done">`. Change no other byte.
6. Run the check (2 passed), then `cargo test -p vibe-cli --test cli_change_pin` (the native command stays green), `cargo fmt -p vibe-cli` and `cargo clippy -p vibe-cli --all-targets -- -D warnings`. Commit the Write list together.

**Not in this entry.** Folding or closing a dialect change (POLY-WRITEBACK-APPLY), `vibe change check` of a dialect change (POLY-LINK-CHANGES), pins of a Spec Kit feature, an MCP tool, and any change to the native pin texts.

Entries that write `crates/vibe-cli/src/commands/change/mod.rs`, `crates/vibe-cli/src/commands/change/pin.rs`, `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml` or `vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml` run one after another.
