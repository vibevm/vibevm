# Entry EXR-01 — `crates/vibe-exe-runner` Minimal `std`-Only Native Stub

**Wave:** W1 | **Crate:** `crates/vibe-exe-runner` (+ root `Cargo.toml`, `Cargo.lock`, `conform.toml`) | **Depends On:** None

## Goal
Create the minimal, zero-dependency (`std`-only) native `vibe-exe-runner` executable stub containing a single file-backed 64 KiB `#[used]` static config slot (`.rodata`/`.data`, NEVER `.bss`), compact binary TLV decoder, built-in pure-Rust SHA-256 verifier, `$exe_dir` expansion, ENV/`PATH`/cwd application, pass-through CLI arguments, Unix `execve` launch, and Windows direct `CreateProcessW` launch.

## Allowed Files
- `Cargo.toml` (add `"crates/vibe-exe-runner"` to `members` & `default-members`)
- `Cargo.lock` (updated for new workspace member)
- `conform.toml` (add `[[rust.exempt]]` entry for `vibe-exe-runner` with explicit rationale: minimal `std`-only stub with zero external deps including `specmark`, reads ambient `PATH`/`args`, compiled by `vibe-exe-runner-kit/build.rs`)
- `crates/vibe-exe-runner/Cargo.toml`
- `crates/vibe-exe-runner/src/main.rs`
- `crates/vibe-exe-runner/src/config.rs`
- `crates/vibe-exe-runner/src/sha256.rs`
- `crates/vibe-exe-runner/src/exec.rs`

## Required Behaviour
1. **Zero external dependencies:** `[dependencies]` in `crates/vibe-exe-runner/Cargo.toml` MUST be empty (`std` only) so `build.rs` can compile `src/main.rs` directly with `$RUSTC` in <1s without nested Cargo.
2. **64 KiB single-array static config slot (`config.rs`):**
   - MUST be a **single initialized `[u8; 65536]`** (`#[used] static CONFIG_SLOT: [u8; 65536] = initial_slot();`) whose first 16 bytes are `b"VIBE_EXERUN_TMPL"` (remaining bytes zero), guaranteeing the entire 65536-byte array lives in file-backed `.rodata`/`.data` (NEVER `.bss`!).
   - Header (`60` bytes, little-endian):
     - `[0..16]`: unpatched sentinel `b"VIBE_EXERUN_TMPL"` → patched `b"VIBE_EXERUN_CFG1"`
     - `[16..20]`: `format_version: u32` LE (`1`)
     - `[20..24]`: `flags: u32` LE (bit 0 = `target_relative`, bit 1 = `cwd_relative`, bit 2 = `gui_subsystem`)
     - `[24..28]`: `payload_len: u32` LE (`<= 65536 - 60`)
     - `[28..60]`: `payload_sha256: [u8; 32]`
     - `[60..60+payload_len]`: TLV payload (`u8 tag | u32 len LE | bytes`):
       - `0x01`: `target` (UTF-8, required once)
       - `0x02`: `arg` (UTF-8, repeatable, order preserved)
       - `0x03`: `env_set` (`u32 key_len LE | key UTF-8 | val UTF-8`, repeatable)
       - `0x04`: `env_unset` (UTF-8, repeatable)
       - `0x05`: `path_prepend` (UTF-8, repeatable, order preserved)
       - `0x06`: `working_directory` (UTF-8, optional)
       - `0x10`: `launcher_key` (metadata, ignored at exec time)
       - `0x11`: `vibe_home` (metadata, ignored at exec time)
       - `0x12`: `scope` (metadata, ignored at exec time)
       - `0x13`: `icon_hint` (metadata, ignored at exec time)
       - Unknown metadata tags `0x10..=0x1F` are skipped cleanly for forward compatibility.
   - Read slot via `std::hint::black_box(CONFIG_SLOT.as_ptr())` + `read_volatile` on header/payload bytes so LLVM NEVER constant-folds the unpatched sentinel!
   - Verify `sha256(payload) == payload_sha256` using pure-Rust `sha256.rs` (FIPS 180-4); fail with exit code `126` and concise stderr error if corrupt.
3. **Unpatched behavior (`main.rs`):**
   - If slot magic == `b"VIBE_EXERUN_TMPL"`: if first arg is `--version`, print `vibe-exe-runner <CARGO_PKG_VERSION>` (using `option_env!("CARGO_PKG_VERSION").unwrap_or("0.0.0")`) and exit `0`; otherwise print concise diagnostic to stderr and exit `2`.
4. **Path & ENV expansion (`config.rs` + `exec.rs`):**
   - Compute `exe_dir` from `std::env::current_exe().parent()`.
   - Replace `$exe_dir` occurrences in `target`, `args`, `env_set` values, `path_prepend`, and `working_directory` with `exe_dir` string. Also if `target_relative` flag is set and `target` is relative, join onto `exe_dir` (same for `cwd_relative`).
   - Apply `env_unset`, then `env_set`, then prepend `path_prepend` entries onto `PATH` using `std::env::join_paths` (preserving existing `PATH` entries).
   - Fixed `args` come first, followed verbatim by `std::env::args_os().skip(1)` (pass-through).
5. **Process execution (`exec.rs`):**
   - Unix: `CommandExt::exec()` (`execve`) so the target replaces the stub directly (zero resident wrapper, native signals/exit code, clean macOS Dock identity).
   - Windows: spawn child via `std::process::Command::new(&target)` directly (never wrapping in `cmd.exe`), inherit stdio, wait and exit with exact child exit code (`exit_status.code()`).

## Red-at-Baseline Acceptance Checks
- `bash tools/cargo-test-ran.sh -p vibe-exe-runner -- --nocapture`
  - Required tests:
    - `sha256::tests::fips_vectors_match`
    - `config::tests::decode_tlv_round_trip_and_sha256_verify`
    - `config::tests::corrupt_sha256_is_rejected`
    - `config::tests::exe_dir_expansion_and_relative_target_work`
    - `tests::unpatched_version_flag_prints_version`

## Regression / Structural Gates
- `cargo test -p xtask every_crate_is_gated_or_exempt`
- Every `src/*.rs` file ≤ 600 lines.
