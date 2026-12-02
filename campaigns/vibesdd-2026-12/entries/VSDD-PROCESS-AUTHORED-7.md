# VSDD-PROCESS-AUTHORED-7

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Forward prerequisites in an authored process produce waiting rows in definition order without enabling OpenSpec skip.

**Write.** `crates/vibe-requirements/src/process.rs`, `crates/vibe-requirements/src/process/tests.rs`, `vibevm/vibespecs/common/PROP-088-authored-processes-gates-and-bootstrap.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-requirements --lib authored_forward_needs_use_complete_presence_snapshot`

**Depends on.** `VSDD-PROCESS-AUTHORED-6`, `VSDD-PROCESS-AUTHORED-8`

**Read first.**
- `crates/vibe-safefs/src/project/child_kind.rs`: Pinned::child_kind returns typed metadata only.
- `crates/vibe-safefs/src/project/enumerate.rs`: child_names on pinned parent directories.
- `crates/vibe-requirements/src/process.rs`: artifacts, matching_files, ArtifactStatus
- `crates/vibe-requirements/src/process/tests.rs`: project and OPENSPEC_ROW
- `vibevm/vibespecs/common/PROP-088-authored-processes-gates-and-bootstrap.xml`: AUTHORED-PROCESS-STATES

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-STATES`, `spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-PATTERNS`. Status: `PROP-088#AUTHORED-PROCESS-STATES`, `PROP-088#AUTHORED-PROCESS-PATTERNS` become impl/done in this entry.

**Decisions already made.**
- Two passes, not a topological sort. First compute presence and files for every artifact. Second compute not-done needs by filtering ALL definition rows in definition order. A present dependent stays done even if prerequisites lack files. Missing is empty unless waiting.
- Baseline wc -l (0 = new): process.rs=444, tests.rs=259, PROP-088-authored-processes-gates-and-bootstrap.xml=40. Keep every src file <600 lines and this patch ≤500 changed lines. New Rust files: first item `specmark::scope!` for the first URI above; public functions `#[specmark::spec(implements = URI)]`; tests `#[specmark::verifies(URI)]`, using literal URIs. Compiled docs for public lib.rs items/public traits, no production unwrap/expect, cargo fmt, clippy -D warnings. Lead regenerates specmap.json.

**Tests and steps.**
1. Replace prior-status scan in artifacts with complete snapshot. For authored artifacts, carry the held change directory from project root to the matcher. Walk tree/literal components using held parent handles and no-follow child admission, filtering dot entries without descent. Classify each direct child via child_kind: only Regular contributes presence, Directory admits no-follow descent, Link/Special never contributes; propagate I/O errors other than genuine absence. Never pass an absolute path reconstituted from a Pinned display path into fs::read_dir. Preserve byte-sorted files, relative paths and PROP-084 skipped row treatment for builtin only. Never mark authored specs skipped based on its name.
2. Add `authored_forward_needs_use_complete_presence_snapshot` using this fixture:
```toml
schema=1
name="desk"
[[artifact]]
id="task"
patterns=["tasks.md"]
needs=["design","specs"]
[[artifact]]
id="specs"
patterns=["specs/**/*.md"]
[[artifact]]
id="design"
patterns=["design.md"]
```
Select desk on OpenSpec `quick-fix` with `skip_specs: true`. Initially task waiting missing [specs,design], both prerequisites ready; add design.md then specs/session/body.md, expect waiting [specs] then ready. Add tasks.md and remove both prerequisites: task stays done; skipped false throughout. Add an unrelated symlink and a matching symlink: neither counts, neither is traversed. Inject a non-NotFound classifier error and require refusal, not a ready row. Check native role custom paths against matched files as well.
3. On exactly these opening fact tags change `status="spec/done"` to `status="impl/done"`: `PROP-088#AUTHORED-PROCESS-STATES`, `PROP-088#AUTHORED-PROCESS-PATTERNS`. Leave prose and other statuses unchanged.

**Not in this entry.** Introducing state names or executing steps.

Entries that write crates/vibe-requirements/src/process.rs run one after another. Entries that write crates/vibe-requirements/src/process/tests.rs run one after another. Entries that write vibevm/vibespecs/common/PROP-088-authored-processes-gates-and-bootstrap.xml run one after another.
