# VSDD-PROCESS-BOOTSTRAP-5

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Create-only bootstrap succeeds uncontended and reports late failures without deleting replacements or pre-existing files.

**Write.** `crates/vibe-workspace/src/bootstrap.rs`, `crates/vibe-workspace/src/bootstrap/apply.rs`, `crates/vibe-workspace/src/bootstrap/apply_cases.rs`, `crates/vibe-safefs/src/file/bootstrap_create.rs`, `crates/vibe-safefs/src/project/pinned.rs`, `crates/vibe-safefs/src/transaction/platform/operations.rs`, `crates/vibe-safefs/src/transaction/operations.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-workspace --lib bootstrap_apply_rolls_back_only_owned_creations`

**Depends on.** `VSDD-PROCESS-BOOTSTRAP-4`

**Read first.**
- `crates/vibe-workspace/src/bootstrap/preflight.rs`: Prepared
- `crates/vibe-safefs/src/file/bootstrap_create.rs`: held BootstrapCreatedFile
- `crates/vibe-safefs/src/project/pinned.rs`: ensure_child_recording, identity
- `crates/vibe-safefs/src/transaction/operations.rs`: create_child_exclusive_journaled and remove_child_expected (included by transaction.rs)
- `crates/vibe-safefs/src/transaction/linux_retirement.rs`: documented pre/post identity checks are cooperative, not atomic binding
- `crates/vibe-safefs/src/transaction/platform/operations.rs`: remove_expected fallback returns Unsupported
- `vibevm/vibespecs/common/PROP-088-authored-processes-gates-and-bootstrap.xml`: FLOW-BOOTSTRAP-COMMAND

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-088#FLOW-BOOTSTRAP-COMMAND`, `spec://org.vibevm.core/vibevm/common/PROP-088#BOOTSTRAP-MANIFEST`. No fact is promoted here.

**Decisions already made.**
- Public `apply(selected:&SelectedWorkspace,package:&str)->anyhow::Result<BootstrapReport>`. All preflight collisions -> Ok(refused with code target-exists), no writes. Late collisions with residuals and other errors -> Err. Keep handles, identities, names and parent handles in a reverse journal; never undo earlier installed packages, initial scaffold, or preexisting directories. A pathname equality check followed by a plain unlink is not identity-bound rollback. Unsupported identity-verified deletion changes late failure handling, not admission to apply. Do not advertise a successful cross-platform implementation without native integration tests.
- Baseline wc -l (0 = new): bootstrap.rs=0, apply.rs=0, apply_cases.rs=0, bootstrap_create.rs=0, pinned.rs=206, transaction/platform/operations.rs=474, transaction/operations.rs=327. Keep every src file <600 lines and this patch ≤500 changed lines. New Rust files: first item `specmark::scope!` for the first URI above; public functions `#[specmark::spec(implements = URI)]`; tests `#[specmark::verifies(URI)]`, using literal URIs. Compiled docs for public lib.rs items/public traits, no production unwrap/expect, cargo fmt, clippy -D warnings. Lead regenerates specmap.json.

**Tests and steps.**
1. Complete prepare for every source, target and parent before any mkdir/write. Exact pre-existing leaves produce a full ordered refused report with `target-exists` and no mutation. Retain source bytes. Revalidate exact names, no-follow parent handles and identities through publication. For a missing Windows directory use `create_child_exclusive_journaled`; retain its actual returned Pinned. A peer winning AlreadyExists is re-admitted, never journaled as ours. Record CreatedButUnsealed as a possible residual even if no usable handle was returned.
2. On POSIX add a sibling API to ensure_child_recording in pinned.rs: `Pinned::bootstrap_ensure_child(&self,name:&str,on_created:impl FnOnce())->anyhow::Result<Pinned>`. Validate, perform exclusive mkdir relative to the parent; on successful mkdir invoke the journal callback **before** the fallible no-follow reopen. On AlreadyExists re-admit without the callback. A reopened directory is a traversal capability only, not ownership proof. Revalidate parent bindings and reject redirections/reparse points. Record paths relative to the project; never delete from this unsealed directory journal. Apply must work on Linux/macOS, including missing parent directories.
3. Create files exclusively with BOOTSTRAP-4; journal their original handles before the first write. Record CreatedButUnsealed as a creation before propagating its error. For Windows files (including partial writes and unsealed identity) dispose the original DELETE-capable, write/delete-share-denying creation handle via a consuming method on BootstrapCreatedFile and on the unsealed handle. Implement the native disposition in transaction/platform/operations.rs, called through a crate-private transaction/operations.rs wrapper; expose only bootstrap-specific cleanup to workspace. Reuse the native handle-disposition pattern, never remove by reopening an incompatible second handle. For owned Windows directories derive expected `EntryState` of kind Directory from the returned Pinned’s identity (no content fields) using a safefs `Pinned::bootstrap_directory_state()` implemented in transaction/operations.rs with `tree::entry_identity(self.identity()?)`; close handles incompatible with delete, call `remove_child_expected(name,&expected)` on the held parent. Remove only empty, still-matching directories. Reverse the journal on failure; preserve replacements and unrelated children. If cleanup cannot be proved, report it rather than claiming success.
4. On POSIX late write/copy/create/admission errors, never unlink, even after comparing names or identity. Return one diagnostic `bootstrap failed at {target}: {cause}; residual paths: {paths}` listing created or possibly remaining journal paths in creation order, excluding known pre-existing/peer entries; uncertainty is not proof of ownership. A race creating a target still means `target-exists`: preserve ordered collision rows (identify peer/pre-existing collisions, not this run’s own writes). If residuals also exist carry both in a typed workspace error `BootstrapCollisionResidual { report:BootstrapReport, residual_paths:Vec<String> }` for CLI rendering; clean collisions remain Ok(refused). No manifest edits. On complete success emit applied with all rows create.
5. Add `bootstrap_apply_rolls_back_only_owned_creations` using:
```text
source one => new/a
source two => new/b
source three => shared/c
```
Seed shared as pre-existing. On all native hosts prove uncontended nested apply creates expected bytes; repeat refuses all collisions without changes. Preseed the last target on a fresh fixture: not even new/ is created. Inject mid-write failure after a prefix of new/a, a late peer at new/b and a failure after successful mkdir before reopen. On POSIX assert the exact residual list (new, new/a for a partial first write; new only for failed reopen), unchanged unrelated bytes and no blind cleanup. Replace new with a link at the reopen seam: refuse, never descend or remove the replacement. On Windows check partial file and still-owned empty dirs disappear, unrelated children survive; namespace replacement of an open protected file must be denied, and a replacement introduced in a released directory cleanup window must survive. Inject failure obtaining file identity and exercise BOOTSTRAP-4’s retained-handle branch. Verify reported peer collisions and residuals separately. Native platform gates are required before terminal COMMAND promotion; do not infer Windows evidence from Linux or vice versa.

**Not in this entry.** Relaxing rollback safety for a host without identity-bound deletion or promising isolation from readers during the copy.

Entries that write crates/vibe-workspace/src/bootstrap.rs run one after another. Entries that write crates/vibe-workspace/src/bootstrap/apply.rs run one after another. Entries that write crates/vibe-workspace/src/bootstrap/apply_cases.rs run one after another. Entries that write crates/vibe-safefs/src/file/bootstrap_create.rs run one after another. Entries that write crates/vibe-safefs/src/project/pinned.rs run one after another. Entries that write crates/vibe-safefs/src/transaction/platform/operations.rs run one after another. Entries that write crates/vibe-safefs/src/transaction/operations.rs run one after another.
