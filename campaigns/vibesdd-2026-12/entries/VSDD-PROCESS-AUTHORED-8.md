# VSDD-PROCESS-AUTHORED-8

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** A held parent classifies a direct child without following links or reading file contents.

**Write.** `crates/vibe-safefs/src/project.rs`, `crates/vibe-safefs/src/project/child_kind.rs`, `crates/vibe-safefs/src/lib.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-safefs --lib pinned_child_kind_never_opens_bodies`

**Depends on.** none

**Read first.**
- `crates/vibe-safefs/src/project.rs`: Pinned and project module declarations
- `crates/vibe-safefs/src/project/pinned.rs`: open_child_checked
- `crates/vibe-safefs/src/file/source_read.rs`: source_file_present_in and no-follow metadata checks
- `crates/vibe-safefs/src/lib.rs`: project re-exports
- `vibevm/vibespecs/common/PROP-088-authored-processes-gates-and-bootstrap.xml`: AUTHORED-PROCESS-PATTERNS

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-PATTERNS`.

**Decisions already made.**
- Add `pub enum ChildKind { Regular, Directory, Link, Special }` and `Pinned::child_kind(&self,name:&str)->anyhow::Result<Option<ChildKind>>`. Link includes Windows reparse points, even a directory reparse point. This is classification, not a seal on subsequent reads.
- Baseline lines: project.rs 426, project/child_kind.rs 0, lib.rs 84. Keep src files under 600 lines and patch ≤500 lines. Mark new module with literal specmark scope and method/test implements/verifies edges to the fact above; compiled public type example, no production unwrap/expect, cargo fmt, clippy -D warnings. Lead regenerates specmap.json.

**Tests and steps.**
1. Implement in project/child_kind.rs, declare and re-export through project.rs and lib.rs. Validate a single component, call `dir.symlink_metadata` relative to the held parent; classify reparse/link first. Map only NotFound to None; preserve every other error. No file opens, reads, hashing or path-based stat.
2. Add `pinned_child_kind_never_opens_bodies` using actual files:
```text
plain.md = payload
folder/child.md = ignored
```
Assert regular, directory and absent; on Unix include a dangling symlink and a symlink to folder. Include a Unix-domain socket for Special. Inject PermissionDenied into the metadata-result classification and assert it propagates even as root. The Windows attribute branch must classify a directory with the reparse attribute as Link. Do not rely on making a file unreadable by chmod.

**Not in this entry.** Walking the process tree or evaluating gates.

Entries that write crates/vibe-safefs/src/project.rs run one after another. Entries that write crates/vibe-safefs/src/project/child_kind.rs run one after another. Entries that write crates/vibe-safefs/src/lib.rs run one after another.
