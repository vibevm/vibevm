# VSDD-PROCESS-GATES-2

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Contained evidence for artifact-content and review gates distinguishes absent matches from unreadable or unsafe paths.

**Write.** `crates/vibe-requirements/src/process.rs`, `crates/vibe-requirements/src/process/gate_files.rs`, `crates/vibe-requirements/src/process/tests.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-requirements --lib gate_files_distinguish_absence_and_refusal`

**Depends on.** `VSDD-PROCESS-AUTHORED-7`, `VSDD-PROCESS-GATES-1`

**Read first.**
- `crates/vibe-requirements/src/process.rs`: matching_files, artifacts and ProcessError
- `crates/vibe-safefs/src/project/enumerate.rs`: Project::child_names
- `crates/vibe-safefs/src/file/source_read.rs`: read_source_bytes_in
- `crates/vibe-safefs/src/project/child_kind.rs`: Pinned::child_kind
- `crates/vibe-safefs/src/project/pinned.rs`: open_child_checked
- `crates/vibe-dialect/src/process/gates.rs`: observe, GateEvidence
- `vibevm/vibespecs/common/PROP-088-authored-processes-gates-and-bootstrap.xml`: GATE-KINDS

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-088#GATE-KINDS`, `spec://org.vibevm.core/vibevm/common/PROP-088#GATES-ARE-READ-ONLY`.

**Decisions already made.**
- Implement pub(super) fn file_gate(project:&Project,dir:&Pinned,gate:&GateDef,artifacts:&[ArtifactStatus],process:&Process)->Result<Option<GateObservation>,ProcessError>. Return None only for the two non-file gate kinds. Never use a path-based reopen after a metadata check. Existing `regular()` swallows I/O failures; it is not gate evidence.
- Baseline wc -l (0 = new): process.rs=444, gate_files.rs=0, tests.rs=259. Keep every src file <600 lines and this patch ≤500 changed lines. New Rust files: first item `specmark::scope!` for the first URI above; public functions `#[specmark::spec(implements = URI)]`; tests `#[specmark::verifies(URI)]`, using literal URIs. Compiled docs for public lib.rs items/public traits, no production unwrap/expect, cargo fmt, clippy -D warnings. Lead regenerates specmap.json.

Until GATES-4 installs the first production dispatcher, put `#[allow(dead_code, reason = "staged collector until GATES-4")]` on the single `mod gate_files;` declaration in process.rs, not the crate. Run `cargo clippy -p vibe-requirements --lib -- -D warnings` in the non-test build in addition to the filtered test. GATES-4 removes this temporary allowance.

**Tests and steps.**
1. Implement strict literal/tree matching relative to the held change dir. Use AUTHORED-7’s shared typed child_kind classifier (from AUTHORED-8); do not infer link/absence from error strings. Traverse held child directories, skip dot entries, skip unrelated links without traversal; refuse unsafe matching leaf or selected tree base, non-NotFound failures, and entries replaced while admitting. Match files only, deduplicate/sort by UTF-8 bytes. Review supplies first match or None without reading its body.
2. For content gate audit declared patterns on held directory (unsafe/error must not look like missing presence); validate resulting ordered matches against state snapshot. Only a genuinely not-done artifact is not-applicable. Read only the first matched file using read_source_bytes_in; disappearance after observation is an error, not empty evidence. Pass bytes and first path to pure rule. No-follow parent from held project including change-directory components.
3. Add `gate_files_distinguish_absence_and_refusal` with the following fixture and assertions:
```text
accept/b.md = real body
accept/a.md = # Heading
review/r.md = ok
```
Content on accept/**/*.md checks a.md and is unsatisfied. Review on review/**/*.md is satisfied; absent review/base is unsatisfied, missing content not-applicable. On Unix substitute symlink leaf then tree parent to outside TempDir: refuse, leave all bytes unchanged. Separately place an unrelated symlink `accept/ignore.bin`: skip it and retain a.md. Inject PermissionDenied in selected child classification independently of symlinks and permissions: return Err. Refuse read failure after first-match observation.

**Not in this entry.** JSON projection or pin/question observations.

Entries that write crates/vibe-requirements/src/process.rs run one after another. Entries that write crates/vibe-requirements/src/process/gate_files.rs run one after another. Entries that write crates/vibe-requirements/src/process/tests.rs run one after another.
