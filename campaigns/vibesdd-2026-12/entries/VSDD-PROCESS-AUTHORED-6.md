# VSDD-PROCESS-AUTHORED-6

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Explicit process lookup stops at the first valid tier and implicit status never probes authored definitions.

**Write.** `crates/vibe-requirements/src/process.rs`, `crates/vibe-requirements/src/process/selection.rs`, `crates/vibe-requirements/src/process/tests.rs`, `vibevm/vibespecs/common/PROP-088-authored-processes-gates-and-bootstrap.xml`, `vibevm/vibespecs/common/PROP-084-process-status.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-requirements --lib process_resolution_observes_tiers_and_never_falls_through`

**Depends on.** `VSDD-PROCESS-AUTHORED-3`, `VSDD-PROCESS-AUTHORED-4`, `VSDD-PROCESS-AUTHORED-5`, `VSDD-FOUNDATION-PREP`

**Read first.**
- `crates/vibe-requirements/src/process.rs`: process_status, Source, openspec_skip
- `crates/vibe-requirements/src/process/selection.rs`: select
- `crates/vibe-requirements/src/process/tests.rs`: project, write, native, CHANGE
- `crates/vibe-workspace/src/installed_flows.rs`: installed_flows
- `crates/vibe-dialect/src/process/authored.rs`: parse
- `crates/vibe-safefs/src/file/source_read.rs`: read_source_bytes, read_source_bytes_in
- `crates/vibe-safefs/src/project/enumerate.rs`: child_names; use vibe_safefs::identity_key to compare spellings
- `vibevm/vibespecs/common/PROP-088-authored-processes-gates-and-bootstrap.xml`: PROCESS-RESOLUTION

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-088#PROCESS-RESOLUTION`, `spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-FILE`, `spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-READER`, `spec://org.vibevm.core/vibevm/common/PROP-084#PROCESS-IS-EDITION-DATA`, `spec://org.vibevm.core/vibevm/common/PROP-084#PROCESS-AUTHORED-FILES`. Status: `PROP-088#PROCESS-RESOLUTION`, `PROP-088#AUTHORED-PROCESS-FILE`, `PROP-088#AUTHORED-PROCESS-READER`, `PROP-084#PROCESS-IS-EDITION-DATA`, `PROP-084#PROCESS-AUTHORED-FILES` become impl/done in this entry.

**Decisions already made.**
- Resolve returns `(Process,bool)` where bool identifies the built-in source, not its name. For explicit selection validate process_name_is_valid before interpolating. Use `#[error(transparent)] Definition(#[from] ProcessFileError)` so the typed code, field and REQ diagnostic propagate exactly once. Reuse AUTHORED-4’s Unknown variant, including sorted provider coordinates.
- Baseline wc -l (0 = new): process.rs=444, selection.rs=0, tests.rs=259, PROP-088-authored-processes-gates-and-bootstrap.xml=40, PROP-084-process-status.xml=91. Keep every src file <600 lines and this patch ≤500 changed lines. New Rust files: first item `specmark::scope!` for the first URI above; public functions `#[specmark::spec(implements = URI)]`; tests `#[specmark::verifies(URI)]`, using literal URIs. Compiled docs for public lib.rs items/public traits, no production unwrap/expect, cargo fmt, clippy -D warnings. Lead regenerates specmap.json.

**Tests and steps.**
1. On implicit return built-in before opening process directory or lock. For explicit hold selected project root; probe exactly `vibevm/vibespecs/processes/{name}.toml`. For every requested ancestor and leaf enumerate names on the held parent: any different spelling with equal identity_key is an error (also when the exact name exists). Only absence with no alias permits a project miss; otherwise descend no-follow through exact names, read the final exact regular file relative to its held parent, refuse disappearance after enumeration. Use this same walk for the package declaration path; no package miss/fallback. If absent, open workspace root and use installed_flows, filter declarations by name; multiple owners sorted by coordinate refuse, one reads exactly declared path with read_source_bytes_in against its held slot. Missing selected package file is an error. Read UTF-8, call parser with Some(documents) native, None dialect. With zero declarations resolve only actual-form matching built-in. Keep change qualifier selection unchanged.
2. Compute openspec_skip schema refusal for ALL OpenSpec candidates, but only pass skip=true to artifacts when resolver returned builtin. Consume the vocabulary from Foundation PREP; do not write either diagnostic table. In the oracle match Unknown and the typed cycle Definition, check their emitted codes against PROCESS_UNKNOWN and PROCESS_CYCLE and check the field/REQ appears exactly once.
3. Add `process_resolution_observes_tiers_and_never_falls_through` using this fixture:
```toml
schema=1
name="native"
[[artifact]]
id="log"
patterns=["log.md"]
```
Use CHANGE/NATIVE_ID + project helper. With no selector leave malformed like-named file and corrupt lock: native still returns four artifacts. Explicit native with valid file above and corrupt lock: only log returns. Invalid file, symlink or nonregular path must refuse without fallback. Table-test the spelling check on supplied actual names (`Desk.toml` vs `desk.toml`, NFC vs NFD parent, exact plus folded sibling); wire it into both tiers and plant an alias-only ancestor and leaf for each tier. No reliance on OS case-folding; lower valid definitions never mask a refusal. With file absent, test unique flow, duplicate flow coordinates in diagnostic, explicit matching native fallback and refusal of core for native. No selection lookup opens the declared artifact body.
4. On exactly these opening fact tags change `status="spec/done"` to `status="impl/done"`: `PROP-088#PROCESS-RESOLUTION`, `PROP-088#AUTHORED-PROCESS-FILE`, `PROP-088#AUTHORED-PROCESS-READER`, `PROP-084#PROCESS-IS-EDITION-DATA`, `PROP-084#PROCESS-AUTHORED-FILES`. Leave prose and other statuses unchanged.

**Not in this entry.** Gate observation and status protocol v2.

Entries that write crates/vibe-requirements/src/process.rs run one after another. Entries that write crates/vibe-requirements/src/process/selection.rs run one after another. Entries that write crates/vibe-requirements/src/process/tests.rs run one after another. Entries that write vibevm/vibespecs/common/PROP-088-authored-processes-gates-and-bootstrap.xml run one after another. Entries that write vibevm/vibespecs/common/PROP-084-process-status.xml run one after another.
