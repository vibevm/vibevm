# Campaign Verification Report — `exe-runner-launchers-2026-12`

**Date:** 2026-12-07
**Baseline SHA:** `1c42a2dbdb84ffa20794ce1954128696a425bb06`
**Final HEAD SHA:** `62a6ebb42ac1becf0f69f936512db706535296da` (8 commits on `main`, NOT pushed)
**Rework Count:** `0` (all 8 code entries `EXR-01`..`EXR-07` landed first-try green; Gate F caught 16 issues before Wave 1)

## Landed Commits (`1c42a2dbd..62a6ebb42`)
1. `566f7b50d` — `feat(exe-runner): add minimal std-only vibe-exe-runner launcher stub (EXR-01)`
2. `a9c301865` — `feat(exe-runner): add pure-Rust vibe-exe-runner-kit engine and embedded stub (EXR-02)`
3. `0b171e952` — `feat(wire): add application index e8 schema for vibe-user-applications/9 (EXR-04)`
4. `7d434465c` — `feat(core): add launcher env, system_launcher, wrapper step and [launchers] config (EXR-03)`
5. `f800936d1` — `feat(app): wire index protocol /9, launcher env and StepKind::Wrapper (EXR-05)`
6. `53d2c6350` — `feat(app): emit script-free exe-runner OS exports and system-wide launchers (EXR-06a)`
7. `90f1c9ecd` — `feat(app): add bidirectional binary/script runner conversion and proxies schema 2 (EXR-06b)`
8. `62a6ebb42` — `feat(cli): wire vibe-app-proxy /9, vibe app runner CLI and launcher flags (EXR-07)`

## Cross-Platform Live Verification Matrix (Observed)

| Target Host | OS & Arch | Stub Size | Unit/Kit/Doc Tests | Live Execution & OS Oracle |
|---|---|---:|---|---|
| **local** | Linux `x86_64` | ~385 KB | `vibe-exe-runner` 7/7, `vibe-exe-runner-kit` 47/47, `vibe-wire` 468/468, `vibe-core` 1110+715 doc, `vibe-app` 387+137 doc, `vibe-cli` `app_runner` 3/3 + `mcp_inventory` 3/3 + `proxy_index_versions` 3/3 + `vibe-app-proxy` 11/11 | `LINUX_LIVE_SMOKE_OK`: real `vibe app runner create` → ELF run (`rc=42`, ENV + fixed + pass-through) → `mv` relocate dir → run again → `inspect --json` → `convert --to script` → run `.sh` → `convert --to binary` (byte-identical SHA-256 `4b69e544...`) → run ELF again |
| **`ssh base`** | Windows NT `10.0.26300.0` (`x86_64`, `rustc 1.93.1`) | 393,216 B | `vibe-exe-runner` 7/7, `vibe-exe-runner-kit` 47/47 (incl. 40 doc + live host PE runner & relocation) | `WINDOWS_LIVE_PROBE_ALL_OK`: Console (`Subsystem=3`) & GUI (`Subsystem=2`, single-stub bit-flip) live exec (`rc=42`), pure-Rust `.png` PE `.rsrc` icon (`ExtractAssociatedIcon` → `ICON_OK:32x32`), **pure-Rust icon cloned from `C:\Windows\notepad.exe`** (`ExtractAssociatedIcon` → `CLONED_ICON_OK:32x32`), script target keeps stub default icon, lossless `.exe -> .cmd -> .exe` round-trip |
| **`ssh flash`** | macOS `15.7.7` (`x86_64` Intel, `rustc 1.99.1`) | 386,952 B | `vibe-exe-runner` 7/7, `vibe-exe-runner-kit` 47/47 (incl. 40 doc + live host Mach-O runner & relocation) | `MACOS_LIVE_PROBE_ALL_OK`: pure-Rust ad-hoc `LC_CODE_SIGNATURE` (ZERO Apple `codesign`), live exec (`rc=42`), read-only oracle `/usr/bin/codesign --verify --verbose=2` → `valid on disk; satisfies its Designated Requirement`, `.app` bundle with pure-Rust `.icns` (34,649 B) + Mach-O launcher (zero `#!/bin/sh`), lossless `binary <-> script` round-trip |
| **`ssh wmac`** | macOS `27.2.1` (`arm64` Apple Silicon, `rustc 1.100.1`) | 386,000 B | `vibe-exe-runner` 7/7, `vibe-exe-runner-kit` 47/47 (incl. 40 doc + live host Mach-O runner & relocation) | `MACOS_LIVE_PROBE_ALL_OK`: strict ARM64 kernel acceptance (exit `42`, zero `SIGKILL`) with pure-Rust ad-hoc `LC_CODE_SIGNATURE` (ZERO Apple `codesign`), read-only oracle `/usr/bin/codesign --verify --verbose=2` → `valid on disk; satisfies its Designated Requirement`, `.app` bundle + `.icns` + lossless `binary <-> script` round-trip |

## Workspace Discipline Gates
- `cargo xtask specmap --check`: **clean** (`0 gated orphans`, `0 unresolved host edges`)
- `cargo xtask fs-guard check`: **ok** (`372 calls across 256 entries; 0 stale`)
- `cargo xtask conform check`: **0 new findings** across all 37 gated + 8 exempt crates
- `rustfmt --edition 2024 --check`: **clean** on all touched/new files
- Remote temp directories on `base`, `flash`, `wmac` and local `/tmp` bundle cleaned up.
