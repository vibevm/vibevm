# VSDD-INSPECTORS-TOMBSTONE-CODE-5

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** vibe check lists each observed code-edge-to-tombstone as a unit_links warning with an optional heir fix.

**Write.** `crates/vibe-workspace/src/lib.rs`, `crates/vibe-workspace/src/edge_warnings.rs`, `crates/vibe-trace/src/lib.rs`, `crates/vibe-trace/src/providers.rs`, `crates/vibe-check/src/lib.rs`, `crates/vibe-check/src/checks/mod.rs`, `crates/vibe-check/src/checks/unit_links.rs`, `crates/vibe-cli/src/commands/check.rs`, `crates/vibe-cli/tests/inspector_check.rs`, `vibevm/vibespecs/common/PROP-089-system-inspectors-and-facade.xml`, `vibevm/vibespecs/common/PROP-079-dialect-names-and-addresses.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test inspector_check check_reports_both_void_edges`

**Depends on.** `VSDD-INSPECTORS-TOMBSTONE-CODE-4`, `VSDD-FOUNDATION-PREP`

**Read first.**
- `crates/vibe-check/src/checks/unit_links.rs`: UnitLinksCheck::run.
- `crates/vibe-check/src/lib.rs`: Finding, CheckId::UnitLinks, check_project.
- `crates/vibe-cli/src/commands/check.rs`: run before report counts.
- `crates/vibe-trace/src/docscan.rs`: host_map.
- `crates/vibe-trace/src/relations_host_tests.rs`: host_tree.
- `vibevm/vibespecs/common/PROP-079-dialect-names-and-addresses.xml`: TOMBSTONE-IS-REPORTED-NOT-FOLLOWED.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-089#VIBE-CHECK-SURFACES-CODE-EDGES`, `spec://org.vibevm.core/vibevm/common/PROP-079#TOMBSTONE-IS-REPORTED-NOT-FOLLOWED`. Status: `PROP-089#VIBE-CHECK-SURFACES-CODE-EDGES`, `PROP-079#TOMBSTONE-IS-REPORTED-NOT-FOLLOWED` become impl/done in this entry.

**Decisions already made.**
- Workspace owns `EdgeWarningProvider { fn warnings(&self, root:&Path)->anyhow::Result<Vec<EdgeWarning>>; }` and `EdgeWarning {file:String,line:u32,symbol:String,uri:String,heir:Option<String>}`; trace implements it on `HostEdgeWarnings`. No check/workspace-to-trace Cargo dependency. Existing CheckOptions literals remain unchanged.
- Planning wc -l, in Write order: 405, new, 294, new, 555, 104, 101, 345, new, 47, 104. Limit diff to 500 changed lines; every authored src file below 600. No production unwrap/expect, new files specmark::scope! at the first cited fact, public functions #[spec(implements = URI)], public lib.rs items and traits compiled doctests. cargo fmt; clippy -D warnings; lead alone regenerates specmap.json.

**Tests and steps.**
1. Expose edge_warnings from workspace, providers from trace (unless that exact line is already there). With Config::load(root)? returning None yield empty; otherwise docscan::host_map once and project code-edge-to-tombstone + Some(edgeContext) rows. Propagate a config error, never synthesize an observation.
2. Define append_edge_warnings(root:&Path, provider:&dyn EdgeWarningProvider, report:&mut CheckReport)->anyhow::Result<()> in unit_links.rs; publicly re-export via checks/mod.rs and lib.rs. CLI calls this with HostEdgeWarnings after check_project and before counts. Use CheckId::UnitLinks, Severity::Warning, source path and usize line, message `code-edge-to-tombstone: {symbol} targets {uri}`, optional fix `update the code edge to {heir}`; all other optional fields None. Leave relation warnings unaltered.
3. UserScratch::new().vibe(): run check --json --path in temp org.acme/auth, using host_tree layout and equivalent D.xml and D.md in separate runs. Use XML Old with spec/void ref=#New, Gone with impl/void, New live; Markdown uses @status with same stage/state/ref. Rust fixture below.
4. In the named test `check_reports_both_void_edges` use this literal fixture:
~~~~text
#[spec(implements = "spec://org.acme/auth/D#Old")]
fn legacy() {}
#[spec(implements = "spec://org.acme/auth/D#Gone")]
fn gone() {}
~~~~
Filter findings by message prefix and assert exactly two, with matching lines/files, symbol suffixes, original targets and only the first fix. No map file created. Include a relation to Old in each document and verify link-void also names its heir. Run the Check above.
5. For `PROP-089#VIBE-CHECK-SURFACES-CODE-EDGES`, `PROP-079#TOMBSTONE-IS-REPORTED-NOT-FOLLOWED`, change only each named opening fact tag’s `status="spec/done"` to `status="impl/done"` in its Write PROP.

**Not in this entry.** Modifying check exit semantics, regenerating the committed map, or introducing a reverse dependency.

Entries that write `crates/vibe-workspace/src/lib.rs`, `crates/vibe-trace/src/lib.rs`, `crates/vibe-check/src/lib.rs`, `crates/vibe-check/src/checks/mod.rs`, `crates/vibe-check/src/checks/unit_links.rs`, `crates/vibe-cli/src/commands/check.rs`, `vibevm/vibespecs/common/PROP-089-system-inspectors-and-facade.xml`, `vibevm/vibespecs/common/PROP-079-dialect-names-and-addresses.xml`, `crates/vibe-trace/src/providers.rs` run one after another.
