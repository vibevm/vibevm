# Wave 5 Verification Report — `vwt-parity-polish-v2-2026-12`

**Date:** 2026-12-08  
**Branch:** `main` (local, unpushed per standing rule)  
**Final Code Commit:** `018d9e5d2`  
**VibeSDD Change:** `chg-6fb61dbacd4f94095e4fed7632432296`

---

## 1. Cross-Platform Live Hardware Verification Matrix (4/4 Hosts GREEN)

| Host | OS / Arch / FS | Git Version | `vibe-reflink` | `vibe-wt` (Default Full) | `vibe-wt` (`--no-default-features` Lean) | Verdict |
|---|---|---|---|---|---|---|
| **Local** | Linux `x86_64` (XFS `reflink=1` + `ext4`) | Git 2.4x | 48/48 PASS | 346/346 PASS + isolated `tui`/`jinja`/`forge-http` + strict `clippy -D warnings` | 342/342 PASS | **GREEN** |
| **`ssh base`** | Windows NT 10.0.26300 `x86_64` (NTFS) | Git for Windows | 44/44 PASS | 332/332 PASS (0 warnings; Restart Manager, Job Object, PowerShell RC, `ratatui` picker) | 329/329 PASS (0 warnings) | **`WINDOWS_LIVE_PROBE_OK`** |
| **`ssh flash`** | macOS 15.7.7 Intel `x86_64` (APFS) | Apple Git 2.39.5 | 47/47 PASS (APFS `clonefile(2)` + `setiopolicy_np`) | 344/344 PASS (Apple Git `--porcelain` fallback + XNU zombie-kill fix) | 340/340 PASS | **`MACOS_INTEL_LIVE_PROBE_OK`** |
| **`ssh wmac`** | macOS 27.2.1 ARM64 Apple Silicon (APFS) | Apple Git 2.54.0 | 47/47 PASS (APFS `clonefile(2)` + `setiopolicy_np`) | 344/344 PASS (macOS SIP `/var` symlink + 1,500-WT list) | 340/340 PASS | **`MACOS_ARM64_LIVE_PROBE_OK`** |

### Real Cross-OS Bugs Caught & Fixed by Live Hardware Probes
1. **Apple Git `< 2.40` (`flash`):** `git worktree list --porcelain -z` returned exit 129 (`unknown switch 'z'`). Added transparent fallback to newline-delimited `git worktree list --porcelain` in `git/mod.rs`, `git/default_branch.rs`, `recover/mod.rs`, `step/push.rs`, `shell/completion.rs` (`db0ae31d7`).
2. **macOS SIP Root Symlinks (`wmac` & `flash`):** `shell/install.rs` ancestor walk rejected macOS's immutable `/var -> private/var` (and `/tmp`, `/etc`) root symlinks for temp/profile paths. Permitted only macOS's exact SIP root links while keeping strict refusal on all user-level symlinks and leaf symlinks (`db0ae31d7`).
3. **macOS XNU Kernel `EPERM` on Zombie Process-Group Kill (`flash`):** `libc::kill(-pid, SIGKILL)` on an already-exited unreaped child returns `EPERM` instead of `ESRCH` on Darwin. Fixed in `hooks/control_unix.rs` by treating `EPERM` when `self.exited()` is true as already exited (`018d9e5d2`).
4. **Windows Clean Build Warnings (`base`):** Added `#[allow(non_upper_case_globals)]` on Win32 `RmCritical | RmService | RmExplorer` in `lock_guard/probe_windows.rs` and `#[cfg(unix)]` on two Unix-only test imports (`db0ae31d7`) → **0 warnings on Windows**.

---

## 2. Standalone `vwt` Release Stripped Binary Sizes (Linux `x86_64`, Thin LTO)

| Profile | Cargo Flags | Stripped Binary Size |
|---|---|---|
| **Full Workstation (Default)** | `default = ["tui", "jinja", "forge-http"]` | **7.50 MiB** (`7,869,448` bytes) |
| **Lean Engine** | `--no-default-features` | **3.55 MiB** (`3,727,744` bytes) |

---

## 3. Host Quality & Workspace Integration Gates (All GREEN)

- **`cargo test -p vibe-workspace`:** PASS (verified per-disk CAS + `--link-mode` in `vibe install` / `vibe reinstall --force` + `is_symlink_or_junction` migration).
- **`cargo test -p vibe-workflow -p vibe-requirements`:** PASS.
- **`cargo test -p vibe-cli --bin vibe mcp_inventory`:** PASS (zero unclassified leaves, zero dead rules — including `workflow list` and fine-grained `wt` dispositions).
- **`cargo test -p vibe-cli --test 'cli_wt*' --test vibesdd_authoring_ux --test cli_reinstall_lock_pin`:** PASS.
- **`cargo xtask fs-guard check`:** PASS (0 regressions, `vibe-install` strict zero preserved).
- **`cargo xtask conform check`:** PASS (**0 new findings** across all 39 gated crates; every `src/**/*.rs` strictly ≤ 600 LOC).
- **`cargo xtask specmap --check`:** PASS (`10591` spec units, `12152` tagged items, `11036` edges, **0 suspects, 0 gated orphans, 0 unresolved host edges**).
- **`cargo xtask specmap --check --with-change chg-6fb61dbacd4f94095e4fed7632432296`:** PASS.
- **Live VibeSDD UX Dogfood:** `vibe workflow diagnose --domain .` compressed from **149,000 B → 155 B (960×)**; `vibe workflow list` discovers session cleanly; `vibe change list` displays `[open]`/`[closed]`; `vibe process status` on closed change reports `is already closed (closure.toml present)`; `vibe change new -h` fits on **28 lines**.
