# VSDD-PROCESS-GATES-3

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Native question and pin gates report unanswered questions and individual nonfresh pins without treating absence as freshness.

**Write.** `crates/vibe-requirements/src/process.rs`, `crates/vibe-requirements/src/process/native_gates.rs`, `crates/vibe-requirements/src/process/tests.rs`, `crates/vibe-requirements/src/change/freshness.rs`, `crates/vibe-requirements/src/change/model/documents.rs`, `crates/vibe-requirements/src/change/model.rs`, `crates/vibe-requirements/src/change/mod.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-requirements --lib native_gate_evidence_distinguishes_absent_empty_and_invalid`

**Depends on.** `VSDD-PROCESS-GATES-1`, `VSDD-PROCESS-AUTHORED-7`

**Read first.**
- `crates/vibe-cli/src/commands/change/questions.rs`: QuestionRow, report_question and answer_path
- `crates/vibe-core/src/manifest/change/delta.rs`: ChangeDelta::parse_str and operations
- `crates/vibe-requirements/src/change/freshness.rs`: operation_states, distinction from change_freshness
- `crates/vibe-requirements/src/change/model/documents.rs`: read_documents reads targets and parents
- `crates/vibe-requirements/src/change/model.rs`: ChangeModel and read_change_model; do not use full saved-change reader for gates
- `crates/vibe-requirements/src/process/tests.rs`: CHANGE, project, native
- `vibevm/vibespecs/common/PROP-088-authored-processes-gates-and-bootstrap.xml`: GATE-KINDS and GATES-ARE-READ-ONLY

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-088#GATE-KINDS`, `spec://org.vibevm.core/vibevm/common/PROP-088#GATES-ARE-READ-ONLY`.

**Decisions already made.**
- Add pub(super) fn native_gate(selected:&SelectedWorkspace,root:&Project,manifest:Option<&ChangeManifest>,gate:&GateDef)->Result<Option<GateObservation>,ProcessError>. Non-native branches need no native manifest, delta, or prose. Propagate malformed question list, malformed delta or inaccessible file as one refusal. No lower/apply, sync, content identity, origin capture, or read of an answer body.
- Baseline wc -l (0 = new): crates/vibe-requirements/src/change/mod.rs=100, crates/vibe-requirements/src/change/model.rs=225, crates/vibe-requirements/src/change/model/documents.rs=203, crates/vibe-requirements/src/change/freshness.rs=257, process.rs=444, native_gates.rs=0, tests.rs=259. Keep every src file <600 lines and this patch ≤500 changed lines. New Rust files: first item `specmark::scope!` for the first URI above; public functions `#[specmark::spec(implements = URI)]`; tests `#[specmark::verifies(URI)]`, using literal URIs. Compiled docs for public lib.rs items/public traits, no production unwrap/expect, cargo fmt, clippy -D warnings. Lead regenerates specmap.json.

Until GATES-4 installs the first production dispatcher, put `#[allow(dead_code, reason = "staged collector until GATES-4")]` on the single `mod native_gates;` declaration in process.rs, not the crate. Run `cargo clippy -p vibe-requirements --lib -- -D warnings` in the non-test build in addition to the filtered test. GATES-4 removes this temporary allowance.

**Tests and steps.**
1. Decode metadata.questions exactly as QuestionRow in CLI (required id/text/asked_at, optional about/about_sha256). Check matching declared Refinement doc path refinements/{id}.md for answered. No declared questions differs from dialect case. Preserve row order.
2. For pins use root-relative read_source_bytes on manifest.directory()/delta.toml. No file → Absent; present must parse fully with ChangeDelta::parse_str; zero ops → empty Rows. Build a pin-only projection of validated operations, read only target document digests using existing native document reader machinery and reuse the per-operation BasePin/current-state freshness logic in change/freshness.rs; extract `pub(crate) fn pin_freshness(base:&BasePin,section:Option<&vibe_specdoc::doc::Section>)->Freshness` there and call it from both paths. Preserve the tombstone distinction: Absent is fresh only on None; Digest is fresh only on an existing non-tombstone whose unit_digest matches; Unpinned remains Unknown. In model/documents.rs extract `pub(crate) fn read_operation_documents(project:&vibe_safefs::Project,ops:&[Operation],include_parents:bool)->Result<DocumentSet,ModelError>` from read_documents. Ordinary read_documents delegates with true; gate passes false and ChangeDelta::operations(). Re-export crate-only from model.rs and change/mod.rs, with pin_freshness also re-exported from change/mod.rs. Call pin_freshness on docs.section(&op.target). Preserve existing source form/read refusals; no need to read work/payload bodies to test a pin. Use operation id in declaration order. Never use aggregate change_freshness: it skips already-applied ops.
3. Add `native_gate_evidence_distinguishes_absent_empty_and_invalid` with the following fixture and assertions:
```toml
[[metadata.questions]]
id="q-1"
text="Why?"
asked_at="2026-12-02T00:00:00Z"
```
Use CHANGE; adding matching refinement declaration changes unanswered to answered without reading a file. Non-native is not-applicable. Exercise absent delta, valid empty, malformed TOML, fresh absent-pin add, unknown unpinned op and stale digest: assert absent/empty details differ and stale/unknown ids appear, including already-applied. No evidence read for the unused gate kind.

**Not in this entry.** Projection and changes to base-pin semantics.

Entries that write crates/vibe-requirements/src/process.rs run one after another. Entries that write crates/vibe-requirements/src/process/native_gates.rs run one after another. Entries that write crates/vibe-requirements/src/process/tests.rs run one after another. Entries that write crates/vibe-requirements/src/change/freshness.rs run one after another. Entries that write crates/vibe-requirements/src/change/model/documents.rs run one after another. Entries that write crates/vibe-requirements/src/change/model.rs run one after another. Entries that write crates/vibe-requirements/src/change/mod.rs run one after another.
