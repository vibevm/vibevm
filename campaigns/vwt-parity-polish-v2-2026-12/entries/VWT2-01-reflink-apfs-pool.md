##subagent-quiet-clause

# Entry VWT2-01 — `vibe-reflink`: APFS Dir `clonefile`, `is_symlink_or_junction`, & Parallel `COPY_POOL`

**Wave:** W2 (depends on W1 `VWT2-03`, which already pre-wired `libc` and `Win32_System_Threading` into `crates/vibe-reflink/Cargo.toml`)  
**Branch:** `vwt2/VWT2-01`  
**Owned Write Surface (strict):** `crates/vibe-reflink/src/**` and `crates/vibe-reflink/tests/**` ONLY (do NOT edit root `Cargo.toml`, `Cargo.lock`, or `crates/vibe-reflink/Cargo.toml`!).

## Files to Read
1. `/data/git/vibevm/campaigns/vwt-parity-polish-v2-2026-12/CONTRACT.md` (§1, §2 A2/A5/B6)
2. `/data/git/vibevm/campaigns/vwt-parity-polish-v2-2026-12/audit/raw/scout-1-storage-display.md` (§A2, §A5, §B6)
3. `crates/vibe-reflink/Cargo.toml`, `crates/vibe-reflink/src/**`, `crates/vibe-reflink/tests/**`
4. `crates/vibe-wt/src/ops_trash/nofollow.rs` (read-only reference for `is_symlink_or_junction`)

## Deliverables
1. **A5 (`is_symlink_or_junction`):**
   - Export `pub fn is_symlink_or_junction(meta: &std::fs::Metadata) -> bool` at crate root with portable compiled rustdoc example (`gated_pub_doctest`).
   - Windows: `meta.file_type().is_symlink() || (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0)`. Unix: `meta.file_type().is_symlink()`. Document that `true` means *opaque / do not traverse*.
   - Migrate all internal symlink checks inside `crates/vibe-reflink/src/{tree.rs,ops.rs}` to use `is_symlink_or_junction`.
2. **A2 (APFS Directory `clonefile(2)` Fast Path):**
   - Expose crate-private `platform::try_clone_dir(src, dst)` wrapping existing `macos::clonefile_entry` (stub returning `Unsupported` on non-macOS).
   - Call between `tree.rs:73` and `:75` when destination does not exist, source is a real dir, mode is `Auto | Reflink`, and whole subtree is eligible.
   - Cleanly fall back to tree walk on `EEXIST`, `EXDEV`, `ENOTSUP`/`EOPNOTSUPP`, `EINVAL`, `ENOSYS`, `EPERM` without deleting an existing destination or marking the volume pair file-CoW-incapable.
   - Report `TreeSummary { known: CopyStats, cloned_trees: 1, coverage: TreeCoverage::OpaqueSubtrees }` without walking the cloned dir just for telemetry.
3. **B6 (Zero-Crate Bounded `COPY_POOL`, Background I/O Priority & `ProgressSink`):**
   - Keep `LinkOptions` (`Copy`), `CopyStats`, `link_tree`, and `link_file` 100% backwards-compatible.
   - Add `pub struct TreeRun<'a>`, `pub trait ProgressSink: Send + Sync`, `pub struct CopyProgress`, `pub enum TreeCoverage`, `pub struct TreeSummary`, and `pub fn link_tree_with(src, dst, opts, cache, run: &TreeRun<'_>) -> Result<TreeSummary, LinkError>` (every `pub` item with portable compiled doctest!).
   - Bounded worker pool using `std::thread::scope` + `std::sync::mpsc::sync_channel(2 * concurrency)` (default `min(available_parallelism, 8)`, zero new external crates!), parallelizing ONLY byte-copy fallback jobs while keeping parent creation, symlinks, CoW admission, and reverse directory-metadata restoration deterministic.
   - Best-effort per-worker background I/O priority (non-fatal on failure/denial):
     - Linux: `libc::syscall(libc::SYS_ioprio_set, IOPRIO_WHO_PROCESS, 0, IOPRIO_PRIO_VALUE(IOPRIO_CLASS_BE, 7))` (add `libc = { workspace = true }` under `[target.'cfg(target_os = "linux")'.dependencies]`).
     - macOS: 3-argument `setiopolicy_np(IOPOL_TYPE_DISK, IOPOL_SCOPE_THREAD, IOPOL_UTILITY)`.
     - Windows: `SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN)` paired with `THREAD_MODE_BACKGROUND_END` on success (enable `Win32_System_Threading` on existing `windows-sys` dep).
   - Coalesced progress snapshots (~8–10 Hz + guaranteed final snapshot) emitted outside locks; count committed files and physical copied bytes accurately.

## Mandatory Gates & Constraints
- Every `src/**/*.rs` ≤ 600 lines; zero `.unwrap()`/`.expect()` in non-test `src/`; every `thiserror` `#[error(...)]` cites `spec://...` + fix hint.
- Run: `rustfmt --edition 2024 --check <touched files>`, `cargo test -p vibe-reflink` (including doctests!), `cargo clippy -p vibe-reflink --all-targets -- -D warnings`, `cargo xtask fs-guard`, `cargo xtask conform`. (Skip `specmap` in builder worktree; do NOT edit `specmap.json` or `vibedeps/`.)
- Commit cleanly on `vwt2/VWT2-01` (zero `Co-authored-by`, do NOT push) and report via `orca orchestration worker-done`.
