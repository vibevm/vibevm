# Frozen Product & Architectural Contract — `exe-runner-launchers-2026-12`

**Status:** Pending Owner Architectural Gate Confirmation (Mode 1 → Mode 2 boundary)
**Baseline SHA:** `1c42a2dbdb84ffa20794ce1954128696a425bb06`
**Supersedes:** Informal exploration; locks all 4 Owner Decision Sheet answers + Icon Fallback Cascade + `$HOME/opt` quiet pragmatic rule.

---

## 1. Product Goal & Scope

Deliver self-contained native binary **`exe-runner`** launchers as the default alternative to script wrappers across Linux (`x86_64`), Windows (`x86_64`), and macOS (`x86_64` Intel + `arm64` Apple Silicon), with **100% pure-Rust implementation** (zero Apple `codesign`/Xcode CLT, zero WinAPI/`rcedit`, zero PowerShell COM scripts):

1. **App-package wrappers (new default: `binary`):**
   - `LauncherDecl` gains declarative `env` (plus `system_launcher`) and `StepKind` gains declarative `kind = "wrapper"` so `kind = "app"` packages stop writing `.sh`/`.cmd` wrapper scripts inside `$VIBE_OUT/bin/`.
   - Emits an `exe-runner` binary by default (or a lossless managed script when `--launcher-mode script` / `[launchers] mode = "script"` is selected).
2. **OS desktop / menu launchers (script-free):**
   - Replaces macOS `.app/Contents/MacOS/vibe-launcher` (`#!/bin/sh`) with a pure-Rust ad-hoc signed `exe-runner` Mach-O binary (+ pure-Rust `.icns` & `Info.plist`).
   - Replaces Windows Start Menu PowerShell `WScript.Shell` `.lnk` generation with a direct `exe-runner` `.exe` carrying embedded `.rsrc` icon and proper `SUBSYSTEM:WINDOWS` (`Gui`) vs `SUBSYSTEM:CONSOLE` (`Command`/`Tui`).
   - Keeps Linux `.desktop` entries pointing to an `exe-runner` binary (with `.png`/`.svg` icon installation as before).
   - Direct execution by default (zero `vibe` CLI startup overhead); automatically refreshed/re-emitted on `vibe update -g`, `vibe app rollback`, and `vibe storage move` via the existing export/runner reconciliation hooks.
3. **PATH proxies (`<settings>/opt/bin/<cmd>[.exe]`):**
   - Keep `vibe-app-proxy` as the default binary in `opt/bin` (preserves immutable single hash, `VIBE_APP_USE`, slot switching, upgraded to honor `LauncherDecl.env` via lowest-protocol `vibe-user-applications/9` ladder).
   - Support bidirectional `binary <-> script` conversion on BOTH app wrappers/OS launchers AND `opt/bin` proxies.
4. **System-wide launchers (all 3 platforms):**
   - Optional CLI flags (`--system-launcher` / `--no-system-launcher`), `vibe.toml` manifest fields (`system_launcher = true` on `[application]` and/or `[[installer_options.launchers]]`), and `[launchers]` settings in `config.toml` & `site-profile.toml`.
   - Precedence: `CLI flag > user config.toml > site-profile.toml > package vibe.toml > false`.
   - Covers both OS menu entries AND system CLI entries:
     - **Linux:** `/usr/local/share/applications/` (+ `/usr/local/share/icons/hicolor/`) & `/usr/local/bin/<cmd>`
     - **macOS:** `/Applications/<Name>.app` & `/usr/local/bin/<cmd>`
     - **Windows:** `%ProgramData%\Microsoft\Windows\Start Menu\Programs\[<group>\]<Name>.exe` & `%ProgramData%\vibevm\bin\<cmd>.exe`
   - **Never self-elevates** (`sudo`/UAC forbidden): fail-closed preflight write check before mutating any file or receipt, returning a clear `PermissionDenied` error naming the path and suggesting an elevated shell or `--no-system-launcher`.
   - **Pragmatic `$HOME/opt` rule (Owner A3):** Since `vibe` installs payloads under `~/.vibe/opt` by default, targeting payloads in `$HOME` from a system-wide launcher is allowed quietly without nagging warnings (no noise on normal desktop installs).
   - **No silent removal error swallowing:** Fix `export.rs` so `PermissionDenied` on uninstall/`--remove-system` is reported explicitly with the exact path instead of `let _ = fs::remove_file(...)`.
5. **Bidirectional `binary <-> script` conversion & inspection (`vibe app runner`):**
   - `vibe app runner convert [<PACKAGE> | --all | --path <FILE>] --to <binary|script> [--force] [--dry-run]`
   - `vibe app runner inspect <FILE> [--json]`
   - `vibe app runner create --target <PATH> --out <FILE> [--arg <ARG>...] [--env <K=V>...] [--unset-env <K>...] [--path-prepend <DIR>...] [--cwd <DIR>] [--icon <PATH>] [--gui] [--relative] [--format <binary|script>]`
   - `vibe install -g ... --launcher-mode <binary|script>` + `--system-launcher` / `--no-system-launcher`.

---

## 2. Binary Architecture & Pure-Rust Format Specification

### 2.1 Stub Crate & Distribution Strategy (Zero `DISTRIBUTIONS.json` Breakage)
- New dedicated `std`-only crate **`crates/vibe-exe-runner`** (zero `serde`/`toml`/`vibe-wire`/`signal-hook` dependencies).
- Built per host target with size-optimized release flags (`opt-level = "z"`, `lto = "fat"`, `codegen-units = 1`, `panic = "abort"`, `strip = "symbols"`; Windows `-C target-feature=+crt-static`), targeting ~360–550 KB raw / ~120–220 KB gzipped.
- **Shipping mechanism:** Gzip-compressed stub binary for the host target is **embedded directly into `vibe`** (preserving `DISTRIBUTIONS.json` closed 3-variant `DistributionComponentName` enum so `vibe <= 1.0.15` `vibe self update` remains 100% compatible, offline bundles stay self-contained, and `cargo test` / `cargo run` work seamlessly).
- **Windows Console vs GUI Subsystem:** Single Windows PE32+ stub with 2-byte `OptionalHeader.Subsystem` patched (`3` `CUI` ↔ `2` `GUI`) + PE `CheckSum` recomputed. Verified live on `base` (Windows NT 10.0.26300); if MSVC CRT exhibits any GUI-subsystem anomaly on `base`, ship a second embedded `vibe-exe-runner-gui` stub as a drop-in fallback without changing any external contract.

### 2.2 Fixed Pre-Allocated Static Config Slot (Zero Runtime File I/O)
- Compiled into `vibe-exe-runner` as a `#[used]` mutable/interior-mutable static buffer (`65536` bytes = 64 KiB, zero-initialized after a 16-byte unpatched sentinel magic — compresses to ~100 bytes in gzip).
- Runtime reads header through `std::hint::black_box` + volatile byte read so LLVM never constant-folds the unpatched sentinel.
- Binary layout inside slot (little-endian, deterministic compact binary encoding — zero `serde` in stub):
  - `[0..16]`: magic — unpatched `b"VIBE_EXERUN_TMPL"` → patched `b"VIBE_EXERUN_CFG1"`
  - `[16..20]`: `format_version: u32` (`1`)
  - `[20..24]`: `flags: u32` (bit 0 = `target_is_exe_dir_relative`, bit 1 = `cwd_is_exe_dir_relative`, bit 2 = `gui_subsystem`, bit 3 = `path_prepend_entries_may_be_exe_dir_relative`)
  - `[24..28]`: `payload_len: u32` (`<= 65536 - 60`)
  - `[28..60]`: `payload_sha256: [u8; 32]` (integrity check verified by `inspect` and runtime sanity check)
  - `[60..60+payload_len]`: canonical TLV/length-prefixed UTF-8 payload:
    - `target: String` (executable path, either absolute or `$exe_dir`-relative)
    - `args: Vec<String>` (fixed leading CLI arguments; runtime `argv[1..]` are appended verbatim pass-through)
    - `env_set: Vec<(String, String)>` (supports `$exe_dir` placeholder expansion at runtime!)
    - `env_unset: Vec<String>`
    - `path_prepend: Vec<String>` (prepended to `PATH` using OS separator `;`/`:`, supports `$exe_dir` expansion)
    - `working_directory: Option<String>` (optional; supports `$exe_dir` expansion)
    - `metadata`: optional `launcher_key`, `vibe_home`, `scope` (`user`/`system`) for `inspect` and lossless `binary -> script` round-trip!
- **Execution semantics in `vibe-exe-runner`:**
  - Unpatched template invoked directly (e.g. `--version` or smoke check): prints `vibe-exe-runner <version>` on `--version`, else exits non-zero with concise diagnostic.
  - Unix (`Linux`, `macOS`): resolves paths/env, applies `env_unset`, `env_set`, `path_prepend`, `current_dir`, prepends `fixed_args` before `args_os().skip(1)`, and calls `CommandExt::exec()` (`execve` — replaces process in-place, zero resident wrapper, native signals & exit code, clean macOS Dock identity!).
  - Windows: spawns child directly via `CreateProcessW` (`std::process::Command`, never via `cmd.exe` unless target itself is `.cmd`/`.bat`), forwards Ctrl+C/job supervision for console launchers, returns exact full DWORD exit code; for `GUI` subsystem launches cleanly with zero console window flash!

### 2.3 Pure-Rust Cross-Platform Icon Pipeline & Fallback Cascade (Owner Requirement)
- Dedicated pure-Rust module/crate (`crates/vibe-exe-runner-kit` — shared by `vibe-app` and `vibe-cli`, 100% platform-independent so PE/Mach-O/icon patching is unit-tested on Linux, Windows, and macOS alike!):
- **Icon resolution cascade (exact priority):**
  1. **Explicit icon** from `--icon` CLI flag, `LauncherDecl.icon`, or `ApplicationDecl.icon` (supports `.ico`, `.icns`, `.png`; resizes `.png` to multi-size frames `[16, 32, 48, 256]` using `image = "0.25.10"` already in `Cargo.lock` with `default-features = false, features = ["png"]`). If only `.svg` is declared, skip PE/`.icns` embedding gracefully (Linux `.desktop` still uses `.svg` directly).
  2. **Automatic clone from target executable** (when no explicit icon is set):
     - **Windows PE target (`.exe`):** pure-Rust PE32/PE32+ `.rsrc` reader extracts lowest-ID `RT_GROUP_ICON` (`14`) and all referenced `RT_ICON` (`3`) blobs and clones them directly into the generated `exe-runner` PE `.rsrc` (and can also convert PNG-framed icons for `.icns` if needed).
     - **macOS `.app` bundle target (`.../App.app` or `.../App.app/Contents/MacOS/...`):** pure-Rust `Info.plist` reader extracts `CFBundleIconFile`, copies `Contents/Resources/<icon>.icns` into the generated `.app` bundle.
  3. **Fallback when target has no icon (script, CLI tool without icon, Linux ELF):** do nothing and leave the `vibe-exe-runner` stub template's default icon untouched.
- **Pure-Rust PE32+ `.rsrc` writer:** appends (or replaces trailing) `.rsrc` section with sorted 3-level resource tree (`RT_ICON=3`, `RT_GROUP_ICON=14`, lang `0x0409`), full RVA `OffsetToData`, updates `NumberOfSections`, `DataDirectory[2]`, `SizeOfImage`, zeroes `DataDirectory[4]` (`SECURITY`), patches `Subsystem` (`2` GUI / `3` CUI), and recomputes PE `CheckSum`.
- **Pure-Rust macOS `.app` bundle + `.icns` writer:** emits `Contents/Info.plist` (deterministic XML with `VibeKey`/`VibeHome`/`CFBundleExecutable`/`CFBundleIconFile`), `Contents/Resources/icon.icns` (raw `icns` container with PNG OSTypes `icp4`/`icp5`/`icp6`/`ic07`/`ic08`/`ic09`/`ic10`), and ad-hoc signed `Contents/MacOS/vibe-launcher` Mach-O binary.

### 2.4 Pure-Rust macOS Ad-Hoc `LC_CODE_SIGNATURE` Signer (ZERO Apple Tools)
- Pure-Rust 64-bit Mach-O signer (`MH_MAGIC_64` `0xFEED_FACF`, supports both `x86_64` `0x0100_0007` and `arm64` `0x0100_000C`):
  - Locates `__TEXT` and `__LINKEDIT` (`LC_SEGMENT_64`), updates or appends `LC_CODE_SIGNATURE` (`0x1D`) at `align_up(code_limit, 16)`.
  - Updates `LC_CODE_SIGNATURE.{dataoff, datasize}`, `__LINKEDIT.filesize`, and `__LINKEDIT.vmsize` (aligned to **`16384` on ARM64**, **`4096` on x86_64**) **before** computing page hashes.
  - Emits big-endian `CS_SuperBlob` (`0xFADE_0CC0`) + `CS_CodeDirectory` (`0xFADE_0C02`, `version = 0x0002_0400`, `flags = 0x0000_0002` `CS_ADHOC`, `hashType = 2` SHA-256 via `sha2`, `pageSize = 12` = 4096B on both archs, `execSegBase = __TEXT.fileoff`, `execSegLimit = __TEXT.filesize`, `execSegFlags = 0x1` `CS_EXECSEG_MAIN_BINARY`).
  - Always writes to a new temp file in the destination directory, `chmod 0o755`, and atomically `rename()`s to force a fresh XNU vnode (avoiding cached code-signature invalidation).
  - Verified live on **both** `flash` (macOS 15.7.7 Intel) AND `wmac` (macOS 27.2.1 Apple Silicon `arm64`) with ZERO invocation of `/usr/bin/codesign`!

---

## 3. Managed Script Format, Conversion & Ownership Receipts

### 3.1 Lossless Managed Script Format
- **POSIX (`#!/bin/sh`):**
  - Header lines: `# vibe-managed-launcher: 1` + `# vibe-spec-b64: <standard-base64 of canonical JSON spec>`
  - Body: `here="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"` (when any `$exe_dir`-relative path is used), `unset ...`, `export K='...'`, `PATH=...`, optional `cd '...'`, `exec '<target>' '<fixed_args>...' "$@"`.
- **Windows (`.cmd`):**
  - Header lines: `@echo off`, `@rem vibe-managed-launcher: 1`, `@rem vibe-spec-b64: <standard-base64 of canonical JSON spec>`
  - Body: `setlocal`, `set "VIBE_EXE_DIR=%~dp0"`, `set "K="`, `set "K=V"`, `set "PATH=..."`, optional `cd /d "..."`, `"<target>" <fixed_args> %*`, `exit /b %ERRORLEVEL%`.
- Because both the binary config slot and the script `# vibe-spec-b64:` carry the exact same `RunnerSpec`, `binary -> script -> binary` is **100% lossless** (preserving `target`, `args`, `env`, `unset`, `path_prepend`, `cwd`, `gui`, `icon_source`, `launcher_key`, `vibe_home`, `scope`).

### 3.2 Ownership & Foreign-File Protection
- **Receipts:** Extended `applications/proxies.toml` (schema 2, backward-compatible reader for schema 1) + `applications/runners.toml` (schema 1, storing runner/system-export metadata `scope`, `format`, `sha256`, `cli_paths`, keeping `vibe-app-exported/1` `exported.json` JTD schema untouched for `1.0.15` compatibility).
- **Safety invariant:** Before converting, overwriting, or deleting ANY launcher file (user or system scope):
  1. Compute SHA-256 of existing file on disk.
  2. If recorded SHA-256 matches (or file is a valid unmodified `exe-runner`/`vibe-app-proxy` with matching magic/marker) → safe to replace/convert/remove.
  3. If file was modified by the user or is foreign → **refuse** before any mutation (`ForeignLauncher` / `ModifiedLauncher`), unless `--force` is explicitly passed on `convert`.
  4. On Windows filename swaps (`foo.exe <-> foo.cmd`), check BOTH source ownership AND that the destination filename is `Absent` or `Recorded` before writing.

---

## 4. Manifest, Config & Index Compatibility (`vibe 1.0.15` Safe)

1. **`vibe.toml` additions (all optional `#[serde(default, skip_serializing_if = ...)]`):**
   - `[application]`: `system_launcher: Option<bool>` (default `None` → `false`).
   - `[[installer_options.launchers]]`:
     - `env: BTreeMap<String, String>` (supports `$app_root`, `$app_bin`, `$project_root`, `$vibe_home`).
     - `system_launcher: Option<bool>` (overrides `[application].system_launcher`).
   - `[[installer_options.steps]]` new `StepKind::Wrapper` (`kind = "wrapper"`):
     - `output: String` (relative path under `$VIBE_OUT`, e.g. `"bin/hermes"` — `.exe` or `.cmd` appended automatically on Windows according to active launcher mode!).
     - `target: String` (supports `$app_root`, `$app_bin`, `$vibe_home`, `command:NAME`, or `$exe_dir`-relative).
     - `args: Vec<String>`, `env: BTreeMap<String, String>`, `env_unset: Vec<String>`, `path_prepend: Vec<String>`, `working_directory: Option<String>`, `gui: bool`, `icon: Option<String>`.
   - Existing packages without these keys stay 100% `vibe 1.0.15`-compatible; packages using them declare `min_vibe_version = "1.0.16"`.
2. **`config.toml` & `site-profile.toml` additions (both optional, merged in `UserConfig::over_site`):**
   - `[launchers]`: `mode: Option<LauncherMode>` (`"binary"` default | `"script"`), `system: Option<bool>`.
3. **`applications/index.json` protocol ladder (`vibe-user-applications/8` → `/9`):**
   - Bump latest reader to `vibe-user-applications/9` ONLY to carry `LauncherDecl.env` for `vibe-app-proxy`.
   - Maintain strict lowest-protocol writer (`minimum_reader()`): homes with zero launchers setting `env` continue writing `vibe-user-applications/3..=8`!
   - Update `vibe-app-proxy` to read `/9` and apply `launcher.env` before spawning, with existing `proxies::before_publication` atomic proxy upgrade gate.
   - Store runner/export/system-launcher receipts strictly in sidecars (`runners.toml`, `proxies.toml`, `exported.json`), NOT in `index.json`.

---

## 5. Cross-Platform Live Verification Contract (Mode 3 Final Gate)

Every item below MUST pass with observed command output before declaring the campaign done:
1. **Local Linux (`x86_64`):** full `cargo test` across `vibe-exe-runner-kit`, `vibe-core`, `vibe-app`, `vibe-cli`, `cargo xtask specmap`, `fs-guard`, `conform`, `rustfmt --edition 2024 --check`; live ELF `exe-runner` execution (ENV + fixed args + pass-through args + exit code + `$exe_dir`-relative relocation + `binary -> script -> binary` lossless round-trip + `inspect` + foreign-script refusal + system-launcher preflight `PermissionDenied` fail-closed test).
2. **`ssh base` (Windows NT 10.0.26300 `x86_64`):** native build + live Windows `exe-runner.exe` Console AND GUI execution, pass-through args + ENV + exit code, pure-Rust `.rsrc` icon embedding from `.png` AND pure-Rust icon cloning from a real Windows `.exe` (verified via Win32 `ExtractIconExW` / PowerShell `Icon.ExtractAssociatedIcon`!), `.exe <-> .cmd` bidirectional conversion, Start Menu `exe-runner` creation with ZERO PowerShell COM!
3. **`ssh flash` (macOS 15.7.7 `x86_64` Intel):** native build + live Mach-O `exe-runner` execution signed purely in Rust (verified with `codesign --verify` as read-only oracle — ZERO `codesign -s` used during creation!), `.app` bundle execution with pure-Rust `.icns`, `binary <-> script` conversion.
4. **`ssh wmac` (macOS 27.2.1 `arm64` Apple Silicon):** native build + live ARM64 Mach-O `exe-runner` execution signed purely in Rust with ZERO Apple `codesign` tool — proving strict Apple Silicon kernel acceptance (`exit 0`, zero `SIGKILL`, `codesign --verify` PASS as read-only oracle)!
