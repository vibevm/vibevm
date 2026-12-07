# Entry `VWT-01` — `crates/vibe-reflink` (Cross-OS 5-Mode Linking & Volume Engine)

- **Milestone:** M1 (Foundation) · **Wave:** 1 · **Depends on:** none
- **Live `specmark` Anchor (Waves 1–5):** `spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-INSTALLED-READ-LAW` (upgraded to `PROP-072#VIBEDEPS-HYGIENE-AND-CAS` in `VWT-08` after `vibe change apply`)
- **Worktrunk Reference:** `campaigns/vwt-reflink-vibedeps-2026-12/WORKTRUNK-REFERENCE.md` §1.7 & §2.6 (`EPERM` Linux fallback `#4433`, `mtime` preservation `#4248`, `symlink_metadata`, symlink-escape guard, vanished-source `NotFound` tolerance, deferred Unix dir perms)
- **Owned Write Area:**
  - `Cargo.toml` (add `"crates/vibe-reflink"` to BOTH `members` AND `default-members`; add `rustix = { version = "1.1.4", default-features = false, features = ["fs"] }` and `vibe-reflink = { path = "crates/vibe-reflink" }` to `[workspace.dependencies]`)
  - `conform.toml` (add `"vibe-reflink"` to `[rust] gated` AND `[rust] gated_pub_doctest`)
  - `crates/vibe-reflink/**` (new crate)

## Exact Scope & API Contract
1. **Zero new external crates.io dependencies** — use ONLY already-locked workspace crates: `rustix = { workspace = true }` (Linux), `libc = { workspace = true }` (macOS), `windows-sys` (`version = "0.61.2"` with `Win32_Storage_FileSystem`, `Win32_System_Ioctl`, `Win32_System_IO`, `Win32_Foundation`) + `winapi-util` (Windows), `walkdir`, `thiserror`, `serde`, `specmark`, `tempfile`. Verify `Cargo.lock` adds ZERO new external packages!
2. **`#![deny(unsafe_code)]`** at crate root:
   - **Linux:** `rustix::fs::ioctl_ficlone` → **0 `unsafe` blocks on Linux!** Fallback on `EOPNOTSUPP`, `ENOTSUP`, `EXDEV`, `EINVAL`, `ENOSYS`, `EPERM`. Restore file mode + `mtime` after clone.
   - **macOS (`flash` Intel + `wmac` ARM64):** narrow `#[allow(unsafe_code)]` + `#[spec(deviates = ...)]` wrapper over `libc::clonefile(..., CLONE_NOFOLLOW)` supporting both single-file and O(1) directory clone; fallback on `ENOTSUP`, `EXDEV`, `EINVAL`, `ENOSYS`.
   - **Windows (`base`):** narrow `#[allow(unsafe_code)]` + `#[spec(deviates = ...)]` wrappers over:
     - ReFS / Dev Drive `FSCTL_DUPLICATE_EXTENTS_TO_FILE` with `GetVolumeInformationByHandleW` `FILE_SUPPORTS_BLOCK_REFCOUNTING` fast-check and cluster-aligned chunks;
     - Unprivileged NTFS Directory Junctions (`FSCTL_SET_REPARSE_POINT` `IO_REPARSE_TAG_MOUNT_POINT = 0xA000_0003`);
     - `winapi_util::file::information` volume serial number (`VolumeId`).
3. **Public Types (every `pub` item carries a compiled rustdoc example for `gated_pub_doctest`):**
   - `LinkMode`: `Auto` (default: reflink -> copy), `Reflink` (strict), `Hardlink`, `Copy`, `Symlink` (`Serialize`/`Deserialize`, lowercase kebab, `FromStr`, `Display`).
   - `VolumeId` + `volume_id(path: &Path) -> Result<VolumeId, LinkError>` + `same_volume(a: &Path, b: &Path) -> Result<bool, LinkError>`.
   - `CapabilityCache`: caches `(VolumeId, VolumeId) -> bool` CoW probe results so non-CoW volumes (`ext4`, `tmpfs`, `NTFS`) short-circuit after 1 probe.
   - `LinkOptions { mode, preserve_mtime, readonly_hardlink_source, force_overwrite, tolerate_vanished }` + `CopyStats { files, bytes, reflinked_files, hardlinked_files, copied_files, symlinked_entries, skipped }`.
   - `link_file(src, dst, opts, cache) -> Result<CopyStats, LinkError>`
   - `link_tree(src, dst, opts, cache) -> Result<CopyStats, LinkError>`:
     - Uses `symlink_metadata()` (never `exists()`), preserves internal symlinks verbatim, enforces `ensure_path_within_root(dst_root, target)` escape guard, tolerates vanished `NotFound` sources when `tolerate_vanished = true` (incrementing `skipped`), restores Unix directory permissions *after* populating read-only dirs, and on `LinkMode::Symlink` creates a Unix symlink or Windows unprivileged NTFS junction for directories!
   - `create_dir_junction(link: &Path, target: &Path) -> Result<(), LinkError>` (cross-OS helper: Windows NTFS junction / Unix dir symlink, reusable by `vibe-app` and `vibe-workspace`).
4. **Module Size & Cleanliness:** Every `src/*.rs` ≤ 600 lines; zero `.unwrap()`/`.expect()` in non-test `src/`; zero ambient `std::env` calls in `src/`.

## Verification (Fail-Before / Pass-After)
- `rustfmt --edition 2024 --check crates/vibe-reflink/src/**/*.rs`
- `bash tools/cargo-test-ran.sh -p vibe-reflink` (unit + doc tests + live Linux `/data` XFS `reflink=1` CoW extent test, `/data` -> `/fast` cross-volume `EXDEV` test, `/home/olegchir` `ext4` `EOPNOTSUPP` fallback & strict error test, `hardlink`, `symlink`, read-only dir perms, symlink-escape refusal!)
- `cargo xtask specmap && cargo xtask specmap --check && cargo xtask conform check` (0 new findings)
