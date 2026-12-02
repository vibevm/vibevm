# VSDD-PROCESS-BOOTSTRAP-4

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Exclusive file creation retains the created handle even if obtaining its identity or writing bytes fails.

**Write.** `crates/vibe-safefs/src/file.rs`, `crates/vibe-safefs/src/file/bootstrap_create.rs`, `crates/vibe-safefs/src/lib.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-safefs --lib bootstrap_exclusive_file_owns_only_its_created_handle`

**Depends on.** `VSDD-PROCESS-BOOTSTRAP-3`

**Read first.**
- `crates/vibe-safefs/src/file/create_new.rs`: publish_new_in returns Result<(),PublishError> and can fail PossiblyPublished
- `crates/vibe-safefs/src/file/identity.rs`: file_identity from held native file
- `crates/vibe-safefs/src/project.rs`: Pinned and Project
- `crates/vibe-safefs/src/project/pinned.rs`: identity and creation
- `crates/vibe-safefs/src/transaction/operations.rs`: remove_child_expected and platform support
- `vibevm/vibespecs/common/PROP-088-authored-processes-gates-and-bootstrap.xml`: FLOW-BOOTSTRAP-COMMAND

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-088#FLOW-BOOTSTRAP-COMMAND`.

**Decisions already made.**
- Do not adapt Result<()> by statting the pathname after publication. Add file/bootstrap_create.rs with `BootstrapCreatedFile` retaining an open native file and its FileIdentity, and `BootstrapCreateError::{Occupied,Io(std::io::Error),CreatedButUnsealed { handle:std::fs::File, source:std::io::Error }}` (map identity errors with io::Error::other). Io means no namespace mutation. The third variant is post-create: preserve the original open handle even without a FileIdentity; never construct BootstrapCreatedFile using a name lookup. Expose `Pinned::bootstrap_create_file(&self,name:&str)->Result<BootstrapCreatedFile,BootstrapCreateError>` and `BootstrapCreatedFile::write_bytes(&mut self,bytes:&[u8])->std::io::Result<()>`. Creation ownership precedes writes. No shared staging name, no blind rename. This primitive is exclusive, not an atomic multi-file visibility promise.
- Baseline wc -l (0 = new): file.rs=267, bootstrap_create.rs=0, lib.rs=84. Keep every src file <600 lines and this patch ≤500 changed lines. New Rust files: first item `specmark::scope!` for the first URI above; public functions `#[specmark::spec(implements = URI)]`; tests `#[specmark::verifies(URI)]`, using literal URIs. Compiled docs for public lib.rs items/public traits, no production unwrap/expect, cargo fmt, clippy -D warnings. Lead regenerates specmap.json.

**Tests and steps.**
1. Validate single portable component. Use held parent open_with(create_new(true),read(true),write(true)) and no-follow regular-file settings. On Windows request DELETE access in addition to read/write at exclusive open, open reparse points without traversal and deny delete and write sharing while held. BOOTSTRAP-5 can then delete the exact created object by disposition on that same handle even after a short write, without reopening the name. Classify existing leaf, including dangling link, as Occupied. Keep creation handle itself, not just a post-open pathname. Acquire host identity from that handle for later comparisons; failure after namespace mutation must retain the handle to clean up that object rather than returning an unowned error.
2. Write, flush and sync through the retained handle; make it possible for caller to journal the file before invoking write_bytes. Put compiled examples on BootstrapCreatedFile and BootstrapCreateError; annotate a thiserror enum with the COMMAND REQ edge and include the full literal COMMAND URI and repair action in each nontransparent display template. Run `cargo test -p vibe-safefs --doc` and `cargo xtask conform check`. Existing create_new API keeps its contract; use separate type/error. Return no overwrite success on late occupied leaf.
3. Add `bootstrap_exclusive_file_owns_only_its_created_handle` with the following fixture and assertions:
```text
parent: out
leaf: copy.md
input: first
```
Create child once; second call returns Occupied, first handle writes first. Inject failure in file_identity immediately after exclusive open; require CreatedButUnsealed with that handle, observable zero-byte creation and original cause, not Io/Occupied. Independently fail during write and verify the caller still owns the original open handle. Test a swap after release, not while Windows denies delete sharing. Swap path before a late verification; never claim replacement identity.

**Not in this entry.** Removing arbitrary files or changing the old publish_new_in contract.

Entries that write crates/vibe-safefs/src/file.rs run one after another. Entries that write crates/vibe-safefs/src/file/bootstrap_create.rs run one after another. Entries that write crates/vibe-safefs/src/lib.rs run one after another.
