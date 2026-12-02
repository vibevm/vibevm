# VSDD-PROCESS-AUTHORED-4

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Process selection preserves whether a name came from change metadata, the project, or the built-in default.

**Write.** `crates/vibe-core/src/manifest/project.rs`, `crates/vibe-core/src/manifest/document/constructors.rs`, `crates/vibe-cli/src/commands/init/root_role.rs`, `crates/vibe-workspace/src/extension_world/tests.rs`, `crates/vibe-install/tests/recording_behaviour.rs`, `crates/vibe-requirements/src/process.rs`, `crates/vibe-requirements/src/process/selection.rs`, `vibevm/vibespecs/common/PROP-088-authored-processes-gates-and-bootstrap.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-requirements --lib process_selection_records_origin_without_identity_input`

**Depends on.** `VSDD-PROCESS-BOOTSTRAP-1`, `VSDD-FOUNDATION-INIT`

**Read first.**
- `crates/vibe-core/src/manifest/project.rs`: ProjectSection
- `crates/vibe-core/src/manifest/document/constructors.rs`: new_project
- `crates/vibe-core/src/manifest/change/mod.rs`: ChangeManifest::metadata
- `crates/vibe-requirements/src/process.rs`: ProcessError, Source
- `crates/vibe-requirements/src/process/tests.rs`: native fixture

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-088#PROCESS-SELECTION`. Status: `PROP-088#PROCESS-SELECTION` become impl/done in this entry.

**Decisions already made.**
- Add ProjectSection.process: Option<String> with serde default/omit None. In all four explicit ProjectSection literals set process: None. Selection enum ProcessSelection { Change(String), Project(String), BuiltIn(String) }; no process file lookups in this function. Non-string metadata.process refuses syntax; empty means length zero, never trim invalid names into valid ones.
- Baseline wc -l (0 = new): project.rs=574, constructors.rs=0, root_role.rs=563, tests.rs=556, recording_behaviour.rs=145, process.rs=444, selection.rs=0, PROP-088-authored-processes-gates-and-bootstrap.xml=40. Keep every src file <600 lines and this patch ≤500 changed lines. New Rust files: first item `specmark::scope!` for the first URI above; public functions `#[specmark::spec(implements = URI)]`; tests `#[specmark::verifies(URI)]`, using literal URIs. Compiled docs for public lib.rs items/public traits, no production unwrap/expect, cargo fmt, clippy -D warnings. Lead regenerates specmap.json.

**Tests and steps.**
1. In process/selection.rs add pub(super) fn select(change: Option<&ChangeManifest>, project: Option<&str>, builtin: &str) -> Result<ProcessSelection,ProcessError>. Read metadata().get("process"); return Change for first nonempty string, else Project for nonempty project process, else BuiltIn. Bad type: project_error("syntax: metadata.process"). Do not change any digest inputs.
2. Use select in process_status after the native manifest/edition is known; accept an explicit name only if it matches the actual form’s built-in process; otherwise return `ProcessError::Unknown { change:String, name:String, matches:Vec<String> }` with empty matches. Implement its message here: `process-unknown: change {change}, process {name}, matching flows {matches:?} (violates REQ spec://org.vibevm.core/vibevm/common/PROP-088#PROCESS-RESOLUTION ; fix: select a unique process for this change)`. Reuse this variant in AUTHORED-6. Keep OpenSpec schema validation unchanged.
3. Add `process_selection_records_origin_without_identity_input` using this fixture:
```toml
[project]
group="org.fixture"
name="alpha"
version="1.0.0"
process="desk"
```
Assert change metadata `process="night"` wins over desk, empty selects Project(desk), absent+empty selects BuiltIn(native); metadata process=2 refuses; serialized project without process omits key. Use identical normative document bytes and the same grouped project when comparing representative change identity with and without metadata.process; assert equal digests. Through process_status verify explicit native succeeds on native, explicit core fails there with Unknown and exact diagnostic (change id, name, empty matches).
4. On exactly these opening fact tags change `status="spec/done"` to `status="impl/done"`: `PROP-088#PROCESS-SELECTION`. Leave prose and other statuses unchanged.

**Not in this entry.** Package discovery or selecting a process during ordinary install.

Entries that write crates/vibe-core/src/manifest/project.rs run one after another. Entries that write crates/vibe-core/src/manifest/document/constructors.rs run one after another. Entries that write crates/vibe-cli/src/commands/init/root_role.rs run one after another. Entries that write crates/vibe-workspace/src/extension_world/tests.rs run one after another. Entries that write crates/vibe-install/tests/recording_behaviour.rs run one after another. Entries that write crates/vibe-requirements/src/process.rs run one after another. Entries that write crates/vibe-requirements/src/process/selection.rs run one after another. Entries that write vibevm/vibespecs/common/PROP-088-authored-processes-gates-and-bootstrap.xml run one after another.
