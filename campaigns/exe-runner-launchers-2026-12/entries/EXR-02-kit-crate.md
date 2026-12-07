# Entry EXR-02 — `crates/vibe-exe-runner-kit` Pure-Rust Format, PE Icons, macOS Ad-Hoc Sign & Embedded Stub

**Wave:** W1 | **Crate:** `crates/vibe-exe-runner-kit` (+ root `Cargo.toml`, `Cargo.lock`, `conform.toml`) | **Depends On:** `EXR-01`

## Goal
Build the 100% pure-Rust, cross-platform binary launcher kit (`#![forbid(unsafe_code)]`, zero `.unwrap()`/`.expect()` in `src/`, `conform`-gated with `specmark` anchors & compiled doctests) that:
1. Compiles `crates/vibe-exe-runner/src/main.rs` via `$RUSTC` inside `build.rs` and embeds the gzip-compressed host stub directly into the crate (zero nested `cargo`, zero `DISTRIBUTIONS.json` changes).
2. Patches & inspects the 64 KiB static config slot across ELF, PE32+, and Mach-O 64-bit.
3. Implements pure-Rust cross-platform PE32+ `.rsrc` icon embedding, PE32/PE32+ target `.exe` icon cloning, PE `Subsystem` (`CUI`↔`GUI`) patching, and PE `CheckSum` recomputation.
4. Implements pure-Rust 64-bit Mach-O ad-hoc `LC_CODE_SIGNATURE` signing (ARM64 + x86_64, zero Apple `codesign`), pure-Rust `.icns` writer, and macOS `.app` `Info.plist` icon extraction/writing.
5. Implements lossless managed script (`#!/bin/sh` & `.cmd`) emission and parsing (`vibe-managed-launcher: 1` + `vibe-spec-b64:`).
6. Implements the owner's 3-step icon fallback cascade (`explicit icon -> clone from target .exe/.app -> keep stub default icon`) and atomic executable write (temp + `0o755` + `rename()`).

## Allowed Files
- `Cargo.toml` (add `"crates/vibe-exe-runner-kit"` to `members`, `default-members`, `[workspace.dependencies]`; promote `image = { version = "0.25.10", default-features = false, features = ["png"] }` already locked in `Cargo.lock`)
- `Cargo.lock` (updated for new workspace crate & `image` direct dep)
- `conform.toml` (add `"vibe-exe-runner-kit"` to `gated`)
- `crates/vibe-exe-runner-kit/Cargo.toml` (includes `specmark.workspace = true`, `thiserror.workspace = true`, `serde.workspace = true`, `serde_json.workspace = true`, `base64.workspace = true`, `sha2.workspace = true`, `flate2.workspace = true`, `image.workspace = true`, `tempfile.workspace = true`; `[build-dependencies] flate2.workspace = true`)
- `crates/vibe-exe-runner-kit/build.rs`
- `crates/vibe-exe-runner-kit/src/{lib,error,spec,slot,pe,pe_icon,macho,icns,script,emit}.rs`
- `crates/vibe-exe-runner-kit/tests/*.rs`

## Required Behaviour
1. **`conform` & `specmark` compliance (mandatory for `gated` crates):**
   - `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime");` on modules (valid existing anchor so `cargo xtask specmap` passes!).
   - `KitError` (`thiserror::Error`) carries `#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]` and cites `PROP-059#launcher-runtime` in error messages.
   - Public seams carry compiled rustdoc examples (`/// ``` ... ``` `) so `conform` `SeamHasDoctest` passes.
   - `#![forbid(unsafe_code)]`, ZERO `.unwrap()`/`.expect()` in `src/`, every `src/*.rs` file ≤ 600 lines.
2. **`build.rs` (embedded host stub):**
   - Emits `cargo:rerun-if-changed=../vibe-exe-runner/src/main.rs` (and `config.rs`, `sha2.rs`, `exec.rs`).
   - Invokes `$RUSTC` directly with `--edition 2024 --crate-type bin --crate-name vibe_exe_runner --target $TARGET -C opt-level=z -C lto=fat -C codegen-units=1 -C panic=abort` + (`-C strip=debuginfo` on Windows MSVC or `-C strip=symbols` on Unix/non-MSVC; plus `-C target-feature=+crt-static` when `CARGO_CFG_TARGET_OS == "windows"` && `CARGO_CFG_TARGET_ENV == "msvc"`).
   - Explicitly forwards `.env("CARGO_PKG_VERSION", env!("CARGO_PKG_VERSION"))` to `$RUSTC`.
   - Gzip-compresses compiled stub with `flate2` into `$OUT_DIR/vibe-exe-runner.gz`.
   - `embedded_host_stub() -> Result<Vec<u8>, KitError>` decompresses and returns the host stub bytes.
3. **Config slot (`spec.rs`, `slot.rs`):**
   - `RunnerSpec` (`serde::{Serialize, Deserialize}`): `target`, `args`, `env_set: BTreeMap<String, String>`, `env_unset: Vec<String>`, `path_prepend: Vec<String>`, `working_directory: Option<String>`, `target_relative: bool`, `cwd_relative: bool`, `gui: bool`, `icon_hint: Option<String>`, `launcher_key: Option<String>`, `vibe_home: Option<String>`, `scope: LauncherScope`.
   - Exact TLV tag mapping matching `EXR-01`: `0x01` target, `0x02` arg, `0x03` env_set, `0x04` env_unset, `0x05` path_prepend, `0x06` working_directory, `0x10` launcher_key, `0x11` vibe_home, `0x12` scope, `0x13` icon_hint. Exact `flags` bits: `0`=`target_relative`, `1`=`cwd_relative`, `2`=`gui`.
   - `patch_config_slot(stub: &[u8], spec: &RunnerSpec) -> Result<Vec<u8>, KitError>`: finds `b"VIBE_EXERUN_TMPL"`, verifies **exact count == 1**, writes `b"VIBE_EXERUN_CFG1"` header + SHA-256 + TLV payload in place.
   - `inspect_binary(bytes: &[u8]) -> Result<InspectedRunner, KitError>`: locates `b"VIBE_EXERUN_CFG1"`, verifies SHA-256, decodes `RunnerSpec`, reports binary format (`Elf | Pe | MachO`), subsystem, embedded icon presence, Mach-O ad-hoc signature presence, and file SHA-256.
4. **Pure-Rust PE32+ icon & subsystem engine (`pe.rs`, `pe_icon.rs`):**
   - `extract_pe_icon(pe_bytes: &[u8]) -> Result<Option<IconBundle>, KitError>`: parses PE32 (`0x10B`) and PE32+ (`0x20B`) `.rsrc` tree, finds lowest-ID `RT_GROUP_ICON` (`14`), extracts `GRPICONDIRENTRY` list + referenced `RT_ICON` (`3`) raw blobs. Returns `Ok(None)` cleanly if non-PE or no `RT_GROUP_ICON`.
   - `icon_bundle_from_ico(bytes: &[u8])` and `icon_bundle_from_png(bytes: &[u8])`: builds multi-size PNG-encoded icon frames (`[16, 32, 48, 256]`) using `image::imageops::resize(..., FilterType::Lanczos3)`.
   - `patch_pe(pe_bytes: &[u8], gui: bool, icon: Option<&IconBundle>) -> Result<Vec<u8>, KitError>`: sets `OptionalHeader.Subsystem` (`2` if `gui`, `3` if console), zeroes `DataDirectory[4]` (`SECURITY`), appends or replaces trailing `.rsrc` with sorted 3-level tree (`RT_ICON=3`, `RT_GROUP_ICON=14`, lang `0x0409`) using full RVA `OffsetToData`, updates `NumberOfSections`, `DataDirectory[2]`, `SizeOfImage`, and recomputes PE `CheckSum`.
5. **Pure-Rust macOS Mach-O ad-hoc signer & `.icns` (`macho.rs`, `icns.rs`):**
   - `sign_macho_adhoc(bytes: &[u8], identifier: &str) -> Result<Vec<u8>, KitError>`: supports `MH_MAGIC_64` (`0xFEED_FACF`) for both `x86_64` (`0x0100_0007`, `vm_page = 4096`) and `arm64` (`0x0100_000C`, `vm_page = 16384`), updates `__LINKEDIT` and `LC_CODE_SIGNATURE` BEFORE hashing, emits big-endian `CS_SuperBlob` + `CS_CodeDirectory` (`version = 0x0002_0400`, `flags = 0x0000_0002`, `hashType = 2`, `pageSize = 12`, `execSegFlags = 1`) with 4096B SHA-256 page hashes.
   - `verify_macho_adhoc_structure(bytes: &[u8]) -> Result<bool, KitError>` verifies structure + every page hash.
   - `icns_from_png(bytes: &[u8]) -> Result<Vec<u8>, KitError>` (writes `icns` container with PNG chunks `icp4`/`icp5`/`icp6`/`ic07`/`ic08`/`ic09`/`ic10`) + `extract_macos_app_icns(target_path: &Path) -> Result<Option<Vec<u8>>, KitError>`.
6. **Lossless managed scripts (`script.rs`):**
   - `render_posix_script(&RunnerSpec) -> String` (`#!/bin/sh`, `# vibe-managed-launcher: 1`, `# vibe-spec-b64: ...`).
   - `render_windows_cmd(&RunnerSpec) -> String` (`@echo off`, `@rem vibe-managed-launcher: 1`, `@rem vibe-spec-b64: ...`).
   - `parse_managed_script(text: &str) -> Result<Option<RunnerSpec>, KitError>` (returns `Ok(None)` for foreign/unmanaged scripts, `Err` for corrupted managed headers).
7. **Unified emission & icon cascade (`emit.rs`):**
   - `resolve_icon(explicit_icon: Option<&Path>, target_path: Option<&Path>) -> Result<ResolvedIcon, KitError>`: explicit `.ico`/`.icns`/`.png` (gracefully skip `.svg`) → clone from target PE `.exe` / macOS `.app` → `ResolvedIcon::KeepStubDefault`.
   - `build_runner_binary(stub: &[u8], spec: &RunnerSpec, icon: &ResolvedIcon, ident: &str) -> Result<Vec<u8>, KitError>`.
   - `write_executable_atomic(dest: &Path, bytes: &[u8]) -> Result<String, KitError>`: temp file in dest dir + `0o755` on Unix + atomic `rename()`, returns hex SHA-256.

## Red-at-Baseline Acceptance Checks
- `bash tools/cargo-test-ran.sh -p vibe-exe-runner-kit -- --nocapture`
  - Required tests:
    - `live_host_runner_executes_env_args_passthrough_and_exit_code` (host-format-aware across Linux/Windows/macOS!)
    - `live_host_runner_relocates_with_exe_dir_relative_target`
    - `pe_patch_embeds_png_icon_flips_subsystem_recomputes_checksum_and_clones_back`
    - `macho_adhoc_signer_signs_both_arm64_and_x64_and_verifies_every_page_hash`
    - `icns_writer_and_app_bundle_icon_extractor_round_trip`
    - `managed_script_posix_and_cmd_round_trip_losslessly_and_reject_foreign`
    - `icon_cascade_prefers_explicit_then_target_clone_then_stub_default`

## Regression / Structural Gates
- `cargo test -p vibe-exe-runner-kit --doc`
- `cargo test -p xtask every_crate_is_gated_or_exempt`
- `cargo xtask specmap` & `cargo xtask conform check`
- Every `src/*.rs` file ≤ 600 lines; ZERO `.unwrap()`/`.expect()` in `src/`.
