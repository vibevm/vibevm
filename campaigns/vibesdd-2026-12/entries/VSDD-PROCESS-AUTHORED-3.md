# VSDD-PROCESS-AUTHORED-3

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Schema-one process text produces typed artifacts and gate declarations or its first staged diagnostic.

**Write.** `crates/vibe-dialect/src/process.rs`, `crates/vibe-dialect/src/process/authored.rs`, `crates/vibe-dialect/src/process/authored/wire.rs`, `crates/vibe-dialect/src/process/gates.rs`, `crates/vibe-dialect/src/process/authored/cases.rs`, `crates/vibe-dialect/tests/standard_processes.rs`, `crates/vibe-dialect/Cargo.toml`, `Cargo.lock`, `vibevm/vibespecs/common/PROP-088-authored-processes-gates-and-bootstrap.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-dialect --lib authored_reader_precedence_and_native_roles`

**Depends on.** `VSDD-PROCESS-AUTHORED-2`, `VSDD-PROCESS-BOOTSTRAP-1`

**Read first.**
- `crates/vibe-dialect/src/process.rs`: FilePattern, native_process and edition_process
- `crates/vibe-dialect/src/process/authored.rs`: cycle_members
- `crates/vibe-core/src/manifest/package/process.rs`: process_name_is_valid
- `crates/vibe-core/src/manifest/declarant_path.rs`: declarant_path
- `vibevm/vibespecs/common/PROP-088-authored-processes-gates-and-bootstrap.xml`: AUTHORED-PROCESS-READER: eight ordered stages; GATE-KINDS: closed fields

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-SCHEMA`, `spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-PATTERNS`, `spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-CYCLE`, `spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-READER`. Status: `PROP-088#AUTHORED-PROCESS-SCHEMA`, `PROP-088#AUTHORED-PROCESS-CYCLE` become impl/done in this entry.

**Decisions already made.**
- API process::authored::parse(name:&str,text:&str,native:Option<&[ChangeDocument]>) -> Result<Process,ProcessFileError>. ProcessFileError { pub code: &'static str, pub field: String }; Display `{code}: {field} (violates REQ spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-READER ; fix: correct the process file)`. Indices in field strings are zero based, e.g. `artifact[0].patterns`; cycle field lists cycle ids joined with comma-space. GateDef {pub id:Cow<'static,str>,pub kind:GateKind}; GateKind::{NoOpenQuestions,NonEmptyArtifact{artifact:Cow<'static,str>},PinsFresh,ReviewRecorded{pattern:FilePattern}}. Add Process.gates: Vec<GateDef> (empty in built-ins); update new owned-process test literal from AUTHORED-1 in standard_processes.rs.
- Baseline wc -l (0 = new): standard_processes.rs=174, process.rs=163, authored.rs=0, wire.rs=0, gates.rs=0, cases.rs=0, Cargo.toml=33, Cargo.lock=8596, PROP-088-authored-processes-gates-and-bootstrap.xml=40. Keep every src file <600 lines and this patch ≤500 changed lines. New Rust files: first item `specmark::scope!` for the first URI above; public functions `#[specmark::spec(implements = URI)]`; tests `#[specmark::verifies(URI)]`, using literal URIs. Compiled docs for public lib.rs items/public traits, no production unwrap/expect, cargo fmt, clippy -D warnings. Lead regenerates specmap.json.

**Tests and steps.**
1. Declare pub mod gates from process.rs. Use toml_edit::ImDocument<String> for source spans on keys/items, not a sorted map/serde-first failure. Add `toml_edit.workspace = true` unless that exact line is already there, regenerate lockfile. Gather staged complaints using (stage,source byte offset,schema field position). For missing fields use enclosing table order then schema order. Parse malformed TOML including duplicate keys first.
2. Follow the eight stages in the cited fact verbatim, not per-row validation. Compare only known field types in stage 1; validate id grammar, including non-portable names only for path names. Keep gate-specific extra fields for bad-gate. Collect gate/artifact namespaces independently. Empty or double selectors, unknown native role, or role with native=None give bad-pattern. For literal paths use declarant_path; tree splits on exactly `/**/*.` with portable nonempty directory and nonempty literal extension (no separator or wildcard); also run declarant_path_component on the complete sample leaf `x.{extension}`. Apply the same rule to artifact and review patterns. Expand roles to all matching native document paths in row order. No rows yields zero patterns. Build owned ids and needs.
3. Gate keys id/kind plus only artifact for non-empty-artifact or pattern for review-recorded. Check dangling needs and gate artifact before calling cycle_members. Return no partial process. Use test module in authored/cases.rs.
4. Add `authored_reader_precedence_and_native_roles` using this fixture:
```toml
schema=1
name="desk"
[[artifact]]
id="notes"
role="work"
[[gate]]
id="notes"
kind="non-empty-artifact"
artifact="notes"
```
Assert native Some(&[]) succeeds with empty patterns, same ids across namespaces; with native work paths `custom/one.md`, `custom/two.md` both expand; None gives bad-pattern. Table-test all eight refusal stages with paired defects from neighboring stages, duplicate key, missing kind, wrong array member type, unsafe name, malformed review glob, self-loop and diamond. For each of artifact and review selectors, refuse `docs/**/*.:bad`, a slash or backslash in the extension, a trailing dot or space and an embedded control character. Put explicit implements edges on parse and verifies edges on this test for `spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-SCHEMA`, `spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-PATTERNS`, `spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-READER`, `spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-CYCLE`; the precedence, self-loop and diamond assertions exercise the parser boundary, not just its graph helper. Swap unknown keys `zeta` then `alpha` on one table: zeta wins.
5. On exactly these opening fact tags change `status="spec/done"` to `status="impl/done"`: `PROP-088#AUTHORED-PROCESS-SCHEMA`, `PROP-088#AUTHORED-PROCESS-CYCLE`. Leave prose and other statuses unchanged.

**Not in this entry.** Reading the file or evaluating gates.

Entries that write crates/vibe-dialect/src/process.rs run one after another. Entries that write crates/vibe-dialect/src/process/authored.rs run one after another. Entries that write crates/vibe-dialect/src/process/authored/wire.rs run one after another. Entries that write crates/vibe-dialect/src/process/gates.rs run one after another. Entries that write crates/vibe-dialect/src/process/authored/cases.rs run one after another. Entries that write crates/vibe-dialect/tests/standard_processes.rs run one after another. Entries that write crates/vibe-dialect/Cargo.toml run one after another. Entries that write Cargo.lock run one after another. Entries that write vibevm/vibespecs/common/PROP-088-authored-processes-gates-and-bootstrap.xml run one after another.
