# VSDD-PROCESS-AUTHORED-1

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** A process can carry request-owned names and dependencies while built-in identifiers remain borrowed.

**Write.** `crates/vibe-dialect/src/process.rs`, `crates/vibe-requirements/src/process.rs`, `crates/vibe-dialect/tests/standard_processes.rs`, `crates/vibe-requirements/src/process/tests.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-dialect --test standard_processes process_ids_distinguish_owned_from_borrowed`

**Depends on.** none

**Read first.**
- crates/vibe-dialect/src/process.rs: Artifact, Process, artifact, edition_process, native_process
- crates/vibe-requirements/src/process.rs: ArtifactStatus, ProcessStatus, artifacts, process_status
- crates/vibe-dialect/tests/standard_processes.rs: Shape, shape, every_process_is_an_acyclic_list

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-SCHEMA`.

**Decisions already made.**
- Keep process.rs; no process/mod.rs. Use std::borrow::Cow<'static,str> for Process.name, Artifact.id, each Artifact.needs element, ProcessStatus.process, ArtifactStatus.id and each missing element. In requirements process/tests.rs (259 baseline lines), borrow `status.process.as_ref()` and `kit.process.as_ref()` in the two tuple comparisons. Run `cargo test -p vibe-requirements --lib` in addition to the named dialect check. No leaked allocations, no lifetime parameter on reports. FilePattern already owns its strings.
- Baseline lines (0 = new): `crates/vibe-dialect/src/process.rs` (163), `crates/vibe-requirements/src/process.rs` (444), `crates/vibe-dialect/tests/standard_processes.rs` (174). Keep every src file below 600 lines; total patch at most 500 changed lines. New Rust files start with `specmark::scope!` for the first fact above; mark public functions with `#[specmark::spec(implements = URI)]` and new tests with `#[specmark::verifies(URI)]` using that full literal URI. Compiled docs on public lib.rs items and public traits; no production unwrap/expect; clippy -D warnings and cargo fmt. The lead regenerates specmap.json.

**Tests and steps.**
1. Construct built-ins with Cow::Borrowed; map the static slice in artifact to borrowed elements. Clone Cow ids in artifacts, clone process.name before borrowing process to compute the status. Keep all existing report member order and serde spelling unchanged.
2. Make Shape lifetime-parametric over borrowed &str drawn from &Process; shape uses .as_ref() for id and needs. In every_process_is_an_acyclic_list borrow ids for membership and clone before insertion so the assertion can still display them.
3. Add `process_ids_distinguish_owned_from_borrowed` with this literal fixture and assertions:
```rust
let name = String::from("draft");
let id = String::from("text");
```
Place the regression in standard_processes.rs. Build Process with owned `name`, one artifact owning `id`, one literal `text.md`, no dependencies. Assert the two variants are Owned; assert native_process(&[]).name, first artifact id and first delta dependency are Borrowed.

**Not in this entry.** Parser, gates or new report members.

Entries that write crates/vibe-dialect/src/process.rs run one after another. Entries that write crates/vibe-requirements/src/process.rs run one after another. Entries that write crates/vibe-dialect/tests/standard_processes.rs run one after another. Entries that write crates/vibe-requirements/src/process/tests.rs run one after another.
