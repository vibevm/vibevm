# POLY-OVERLAY-PINS-3

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe change pin <id> [--refresh] [--path <project>]` writes the current unit digests (or `absent` for an `add`) into the pins of the change's `delta.toml`, changes no other byte, leaves the file untouched when nothing is to be written, prints `vibe-change-pin/1` under `--json`, and exits 1 when the delta cannot be read.

**Write.** `crates/vibe-cli/src/cli/change.rs`, `crates/vibe-cli/src/cli/change/write.rs`, `crates/vibe-cli/src/commands/change/mod.rs`, `crates/vibe-cli/src/commands/change/pin.rs`, `crates/vibe-cli/tests/overlay_support/mod.rs`, `crates/vibe-cli/tests/cli_change_pin.rs`, `vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test cli_change_pin`

**Depends on.** POLY-OVERLAY-PINS-1, POLY-OVERLAY-PINS-2, ADV-SDD-CHANGE-WRITE-3, ADV-SDD-CHANGE-READ-3

**Read first.**
- `crates/vibe-cli/src/cli/change.rs` and `crates/vibe-cli/src/cli/change/write.rs` (from ADV-SDD-CHANGE-READ-3 and ADV-SDD-CHANGE-WRITE-3: `ChangeArgs`, `ChangeSubcommand`, `ChangeNewArgs`; variants that ADV-SDD-CHANGE-WRITE-4..6 may have added stay as they are)
- `crates/vibe-cli/src/commands/change/mod.rs` (from ADV-SDD-CHANGE-READ-3: the dispatcher `pub(crate) fn run(ctx, args) -> anyhow::Result<Option<u8>>` with `match args.command`, the arm `ChangeSubcommand::New(args) => new::run(ctx, args).map(|()| None),`, and the private `fn check`, which prints its document with `println!("{}", serde_json::to_string_pretty(&doc)?)`)
- `crates/vibe-requirements/src/change/freshness.rs` (from POLY-OVERLAY-PINS-1: `plan_pins`, `PinReport`, `PinRow`)
- `crates/vibe-requirements/src/change/model.rs` (from POLY-OVERLAY-MODEL-1/2: `read_change_model`, `read_documents`, `ChangeModel::{manifest, directory, delta_text}`)
- `crates/vibe-core/src/manifest/change/delta/pin.rs` (from POLY-OVERLAY-PINS-2: `plan_delta_pins`, `DeltaPin`)
- `crates/vibe-cli/tests/change_support/mod.rs` (from ADV-SDD-CHANGE-WRITE-3: the `#![allow(dead_code)]` support-module pattern and the `snapshot` walk)
- `crates/vibe-test-support/src/lib.rs` (`UserScratch::new`, `UserScratch::vibe`)

**Spec.** spec://org.vibevm.core/vibevm/common/PROP-080#PIN-COMMAND, spec://org.vibevm.core/vibevm/common/PROP-080#PIN-REPORT. Status: PIN-COMMAND and PIN-REPORT become impl/done in this entry.

**Decisions already made.**
- The base contract this entry builds on (ADV-SDD-CHANGE-READ-3, ADV-SDD-CHANGE-WRITE-3): `crates/vibe-cli/src/cli/change.rs` declares `pub struct ChangeArgs { pub command: ChangeSubcommand }`, `pub enum ChangeSubcommand` (clap `Subcommand`) and `mod write; pub use write::*;`, and `crates/vibe-cli/src/cli.rs` re-exports them, so the types are `crate::cli::ChangePinArgs` and so on; `crates/vibe-cli/src/commands/change/mod.rs` holds `pub(crate) fn run(ctx: &crate::output::Context, args: crate::cli::ChangeArgs) -> anyhow::Result<Option<u8>>` with one `match args.command` arm per variant, where `Some(code)` is the exit code that `main.rs` returns and `None` exits 0; a verb whose own `run` returns `anyhow::Result<()>` is dispatched with `.map(|()| None)`, and an error exits 1 through the ordinary error path; `command_progress.rs` maps `Command::Change(_)` with a wildcard, so new variants need no arm there, and `main.rs`, `cli.rs`, `cli/command.rs` are not touched. Step 1 verifies it.
- Args in `write.rs`, each field with the one-line doc shown:
```
/// Arguments of `vibe change pin`.
#[derive(Debug, clap::Args)]
pub struct ChangePinArgs {
    /// The change id.
    pub id: String,
    /// Rewrite every pin, not only the missing ones.
    #[arg(long)]
    pub refresh: bool,
    /// Project root; defaults to the current directory.
    #[arg(long, default_value = ".")]
    pub path: PathBuf,
}
```
  Variant in `ChangeSubcommand`: `/// Write the current unit digests into the pins of a change's delta.` `Pin(ChangePinArgs),`. Dispatcher arm: `ChangeSubcommand::Pin(args) => pin::run(ctx, args).map(|()| None),` and `mod pin;`. `vibe change pin` never exits 1 without an error: its only exit 1 is a delta that cannot be read, which is an error.
- `pin.rs`: line 1 `//! \`vibe change pin\`: write the current state into the pins of a delta.`, line 2 `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#PIN-COMMAND");`. `#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#PIN-COMMAND")] pub(super) fn run(ctx: &crate::output::Context, args: crate::cli::ChangePinArgs) -> anyhow::Result<()>`: (1) `vibe_workspace::Workspace::discover_selected(&args.path)` with `anyhow::Context::with_context` text ``format!("resolving the selected node at `{}`", args.path.display())``; (2) `read_change_model(&selected, &args.id)?` and `read_documents(&selected, &model)?` (a refusal returns the error: exit 1); (3) `let report = plan_pins(&model, &docs, args.refresh);` (4) the pins to write are the rows whose `after` is `Some(a)` and differs from `before`, as `DeltaPin { operation: &row.id, base: a }`; (5) when there is at least one, `let text = model.delta_text.as_deref().ok_or_else(|| anyhow::anyhow!("violates REQ spec://org.vibevm.core/vibevm/common/PROP-080#PIN-COMMAND ; fix: the change has no delta.toml"))?;`, `let plan = vibe_core::manifest::change::plan_delta_pins(text, &model.manifest, &pins)?;` and, when `plan.after != plan.before`, `vibe_safefs::Project::open(&selected.selected_root)?.write_atomic(&vibe_core::machine_json_path(&model.directory.join(vibe_core::manifest::change::DELTA_FILE)), plan.after.as_bytes()).map_err(vibe_safefs::PublishError::into_report)?;` (6) output: under `ctx.is_json()` `println!("{}", serde_json::to_string_pretty(&report)?);` — the document alone on stdout, exactly as the base `check` prints its document (do not use `ctx.emit_json`: it stamps `invoked_by` and `unattended` members onto the document when `VIBE_INVOKED_BY` or `VIBE_UNATTENDED` is set, which PROP-080 REPORTS-PRINTED-EXACTLY forbids); otherwise print the text below. Return `Ok(())` (exit 0). A usage error exits 2 through clap.
- Text output, each line ending in `\n`: header `change <id>: <n> pin(s) written` (n = number of pins written, 0 when the file was not touched); per operation `  <id> <before or -> -> <after or ->`; per diagnostic `  warning <code> <address>`.
- `overlay_support/mod.rs` is the shared fixture of every overlay CLI test (later entries reuse it unchanged). First line `#![allow(dead_code)]`. Items: `pub const ID: &str = "chg-0123456789abcdef0123456789abcdef";`, `pub const ADDR: &str = "spec://org.fixture/alpha/common/SESSION";`, `pub const SESSION: &str` with exactly the `SESSION` bytes of `crates/vibe-requirements/src/change/documents_cases.rs` (POLY-OVERLAY-MODEL-2), `pub const REPLACE_15: &str` with exactly the `REPLACE_15` bytes of `crates/vibe-requirements/src/change/freshness_cases.rs` (POLY-OVERLAY-PINS-1), `pub const REMEMBER_ME: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<spec xmlns=\"https://vibevm.org/spec/1\">\n  <REMEMBER-ME title=\"Remember me\" kind=\"req\" key=\"Remember me\">\n    <p>The system SHALL keep a remembered session for 30 days.</p>\n  </REMEMBER-ME>\n</spec>\n";`, and `pub struct Overlay { pub user: vibe_test_support::UserScratch, pub root: tempfile::TempDir }` with: `pub fn new(delta: &str, payloads: &[(&str, &str)]) -> Self` (writes `vibe.toml` = `[project]\ngroup='org.fixture'\nname='alpha'\nversion='1.0.0'\n`, `<specs root>/common/SESSION.xml` = `SESSION`, and `<specs root>/changes/ID/` with `change.toml` = `include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../formats/corpora/change-manifest/e1/valid/representative.toml"))`, `intent.md` = `# Intent\n@fact:INTENT Shared intent.\n`, `acceptance.md` = `# Acceptance\n@fact:ACCEPT Local criterion.\n`, `delta.toml` = `delta`, `payload/<name>` = text; `<specs root>` is `vibe_core::layout::current_specs_root()`); `pub fn change_dir(&self) -> PathBuf`; `pub fn session_path(&self) -> PathBuf`; `pub fn read(&self, path: &Path) -> String`; `pub fn vibe(&self, args: &[&str]) -> std::process::Output` = `self.user.vibe().args(args).arg("--path").arg(self.root.path()).output().unwrap()`; `pub fn digest(&self, id: &str) -> String` (parse the current `SESSION.xml` with `vibe_specdoc::from_xml`, find the section with that id at any depth, `vibe_specdoc::unit_digest`); `pub fn snapshot(&self) -> std::collections::BTreeMap<PathBuf, Vec<u8>>` (every file under `root`, recursively).
- No `unwrap`/`expect` in `pin.rs` (vibe-cli is gated; tests may unwrap). New files stay under 600 lines; `cli/change.rs` grows by 2 lines, `write.rs` by about 12, `commands/change/mod.rs` by 2 (`wc -l` each before finishing). clippy `-D warnings`; no `#[allow]` outside the support module.

**Tests and steps.**
1. Confirm the base contract: `grep -n 'pub enum ChangeSubcommand' crates/vibe-cli/src/cli/change.rs`, `grep -n 'pub(crate) fn run' crates/vibe-cli/src/commands/change/mod.rs` and `ls crates/vibe-cli/src/cli/change/write.rs` must each succeed. If one fails, stop and report the packet as unclear; do not create a second `vibe change` command.
2. Add `ChangePinArgs`, the `Pin` variant, the dispatcher arm and `pin.rs`.
3. Create `overlay_support/mod.rs`. Create `cli_change_pin.rs` with `mod overlay_support;` and `use overlay_support::*;`. Constant `DELTA` with exactly these bytes:
```
# Pins come from vibe change pin.
schema = 1

[[operation]]
id = "op-1"
class = "replace"
target = "spec://org.fixture/alpha/common/SESSION#IDLE-TIMEOUT" # the rule
payload = "payload/op-1.xml"

[[operation]]
id = "op-3"
class = "add"
target = "spec://org.fixture/alpha/common/SESSION#REMEMBER-ME"
parent = "spec://org.fixture/alpha/common/SESSION#REQUIREMENTS"
payload = "payload/op-3.xml"
```
4. Test `pin_writes_missing_pins_and_keeps_every_other_byte` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#PIN-COMMAND")]`: `Overlay::new(DELTA, &[("op-1.xml", REPLACE_15), ("op-3.xml", REMEMBER_ME)])`; keep `snapshot()`; run `vibe(&["change", "pin", ID])` and assert success; `delta.toml` equals `DELTA.replacen("# the rule\n", &format!("# the rule\nbase = \"{}\"\n", o.digest("IDLE-TIMEOUT")), 1).replacen("SESSION#REMEMBER-ME\"\n", "SESSION#REMEMBER-ME\"\nbase = \"absent\"\n", 1)`; every other file of the snapshot is byte-identical. Run the command again: success and `snapshot()` equals the one taken after the first run.
5. Test `pin_json_reports_before_after_and_warnings` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#PIN-REPORT")]`: delta `"schema = 1\n\n[[operation]]\nid = \"op-1\"\nclass = \"remove\"\ntarget = \"spec://org.fixture/alpha/common/SESSION#MISSING-UNIT\"\n\n[[operation]]\nid = \"op-2\"\nclass = \"remove\"\ntarget = \"spec://org.fixture/alpha/common/SESSION#LEGACY-GRACE\"\n"`, no payloads. `vibe(&["--json", "change", "pin", ID])` succeeds; stdout parses as one JSON value with `protocol == "vibe-change-pin/1"`, `change == ID`, `operations == [{"id":"op-1","before":null,"after":null},{"id":"op-2","before":null,"after":<o.digest("LEGACY-GRACE") taken before the run>}]`, `diagnostics[0]["code"] == "target-missing"`, `["severity"] == "warning"`, `["address"] == format!("{ADDR}#MISSING-UNIT")`.
6. Test `pin_refresh_rewrites_a_stale_pin_and_a_bad_delta_exits_one` (PIN-COMMAND edge): delta = `format!("schema = 1\n\n[[operation]]\nid = \"op-2\"\nclass = \"remove\"\ntarget = \"spec://org.fixture/alpha/common/SESSION#LEGACY-GRACE\"\nbase = \"sha256:{}\"\n", "a".repeat(64))`, no payloads. `vibe(&["change", "pin", ID])` leaves `delta.toml` byte-identical; `vibe(&["change", "pin", ID, "--refresh"])` succeeds and the `a` digest is replaced by `o.digest("LEGACY-GRACE")`, nothing else changing; then write `delta.toml` = `schema = 7\n` and assert `vibe(&["change", "pin", ID]).status.code() == Some(1)`. Then in `PROP-080-overlay-operations-and-fold.xml` replace `<PIN-COMMAND fact="true" status="spec/done">` and `<PIN-REPORT fact="true" status="spec/done">` with the same text ending in `status="impl/done">`. Run the check, `cargo fmt -p vibe-cli` and `cargo clippy -p vibe-cli --all-targets -- -D warnings`.

**Not in this entry.** Pins of a dialect change (`vibe-change.toml`, POLY-WRITEBACK-PINS), `vibe change check` (POLY-OVERLAY-PINS-4 and -5), an MCP tool, and any change to `vibe change show`.

Entries that write `crates/vibe-cli/src/cli/change.rs`, `cli/change/write.rs`, `commands/change/mod.rs` or `PROP-080-overlay-operations-and-fold.xml` run one after another (ADV-SDD-CHANGE-WRITE-3..6 also write the first three).
