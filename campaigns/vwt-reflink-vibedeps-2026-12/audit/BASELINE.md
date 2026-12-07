# Mode 1 Baseline — `vwt-reflink-vibedeps-2026-12`

**Date:** 2026-12-07
**Repository:** `/data/git/vibevm`
**Branch:** `main`
**Baseline SHA:** `b63012295` (`observed`, synced to GitHub & GitVerse)

## 1. Observed Local Linux Filesystem Topologies (No `sudo` Needed)

| Mount | Device | FS Type | Reflink Support | Free Space | Verification Role |
|---|---|---|---|---:|---|
| `/data/git/vibevm` | `/dev/sdb1` | **XFS** (`bsize=4096`) | **`reflink=1`** (`xfs_info`) | ~722 GiB | Same-volume CoW `FICLONE` tests |
| `/fast` | `/dev/nvme0n1` | **XFS** (`bsize=4096`) | **`reflink=1`** (`xfs_info`, distinct `st_dev`) | ~221 GiB | Cross-volume `EXDEV` & multi-disk `storage.toml` tests |
| `/home/olegchir` | `/dev/sda4` | **ext4** | **No** (`EOPNOTSUPP`) | ~57.9 GiB | Live non-CoW `ext4` copy-fallback tests |
| `/tmp` | `tmpfs` | **tmpfs** | **No** (`EOPNOTSUPP`/`EINVAL`) | ~29.6 GiB | Fast non-CoW / cross-device tests |

## 2. Observed Remote Verification Hosts

| Host | OS & Arch | FS | Rust Toolchain | Role |
|---|---|---|---|---|
| `ssh base` | Windows NT `10.0.26300.0` (`x86_64`) | NTFS (ReFS check at runtime) | `rustc 1.93.1` | Windows junctions (unprivileged), NTFS copy/hardlink fallback, ReFS codepath, `vwt` lock-safe remove, `pwsh` `shell-init`, `core.longpaths=true` |
| `ssh flash` | macOS `15.7.7` (`x86_64` Intel) | APFS | `rustc 1.99.1` | APFS `clonefile(2)` file & dir CoW, `vwt` live E2E |
| `ssh wmac` | macOS `27.2.1` (`arm64` Apple Silicon) | APFS | `rustc 1.100.1` | APFS `clonefile(2)` on ARM64, `vwt` live E2E |

## 3. Observed Crate & Dependency Constraints

- **Crate dependency DAG (no cycle allowed):**
  `vibe-core` ← `vibe-safefs` ← `vibe-workspace` ← `vibe-install` ← `vibe-app` ← `vibe-cli`.
  `storage.toml` currently lives in `vibe-app`; sharing it with `vibe-workspace`/`vibe-install` requires extracting `StorageConfig`/`Library`/`LibraryMarker` into `vibe-core`.
- **Zero new external crates.io dependencies needed (`Cargo.lock` observed):**
  - `rustix 1.1.4` (already in `Cargo.lock`, safe `rustix::fs::ioctl_ficlone` on Linux!)
  - `libc 0.2.191` (`clonefile` on macOS)
  - `windows-sys 0.61.2` (`FSCTL_DUPLICATE_EXTENTS_TO_FILE`, `FSCTL_SET_REPARSE_POINT`, `FILE_SUPPORTS_BLOCK_REFCOUNTING`, `GetVolumeInformationByHandleW`)
  - `winapi-util 0.1.11` (`volume_serial_number`, `file_index`, `number_of_links`)
  - `walkdir 2.5.0`, `tempfile 3`, `thiserror 2`, `specmark`
- **`fs-guard` strict-zero crates (`xtask/src/fs_guard.rs:17-52`):** `vibe-secrets` and `vibe-install` allow **0** raw `std::fs` calls; `vibe-settings` is ratcheted. `vibe-workspace`, `vibe-core`, `vibe-app`, and new `vibe-reflink` / `vibe-wt` are not in `GUARDED`.
- **`DISTRIBUTIONS.json` closed enum (`schemas/distribution/e1/aggregate_distribution_manifest.jtd.json:40-46`):** closed to `["vibe", "vibe-index", "vibe-app-proxy"]`; standalone `vwt` MUST NOT be added as a 4th `DistributionComponentName` (use `TOOLS.json` open `companion_tool.name` or standalone release asset).

## 4. Observed File-Length Hotspots (`conform` 600-line Cap)

| Lines | File | Note |
|---:|---|---|
| **603** | `crates/vibe-workspace/src/vibedeps/slot_diff.rs` | Already >600 — do NOT grow; place new code in submodules |
| 594 | `crates/vibe-cli/src/commands/app/env.rs` | Near cap |
| 583 | `crates/vibe-workspace/src/vibedeps/derived.rs` | Near cap |
| 582 | `crates/vibe-workspace/src/install/rollback.rs` | Near cap |
| 580 | `crates/vibe-cli/src/main.rs` | Near cap — keep `Command::Wt` dispatch 1-line delegate |
| 577 | `crates/vibe-core/src/user_config.rs` | Near cap — add dedicated submodule |
| 567 | `crates/vibe-install/src/apply.rs` | Near cap |
| 549 | `crates/vibe-workspace/src/vibedeps/slot_record.rs` | Room, keep tight |
| 514 | `crates/vibe-cli/src/cli/command.rs` | Room for `Command::Wt(WtArgs)` |
| 386 | `crates/vibe-workspace/src/vibedeps/declared_read.rs` | Room for whitespace/CRLF drift heuristic |
| 247 | `crates/vibe-workspace/src/vibedeps/build_ignore.rs` | Room (or sibling `hygiene.rs`) for `.gitattributes`/`.editorconfig` |
