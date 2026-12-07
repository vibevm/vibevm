# Entry EXR-08 — Cross-Platform Live Verification (`Linux`, `base`, `flash`, `wmac`) & Final Gates

**Wave:** W5 | **Crate:** Whole Workspace (verification + targeted platform fixes only if live hosts uncover edge cases) | **Depends On:** `EXR-07`

## Goal
Verify every feature in [CONTRACT.md](file:///data/git/vibevm/campaigns/exe-runner-launchers-2026-12/CONTRACT.md) live on all 4 real OS/architecture hosts (`local Linux`, `ssh base` Windows x64, `ssh flash` macOS Intel x64, `ssh wmac` macOS Apple Silicon arm64) and run all workspace gates to green.

## Verification Matrix (All Required, Observed Command Output)
1. **Local Linux (`x86_64`):**
   - `rustfmt --edition 2024 --check` on all changed/new Rust files
   - `cargo test -p vibe-exe-runner -p vibe-exe-runner-kit -p vibe-core -p vibe-wire -p vibe-app`
   - `cargo test -p vibe-cli --bin vibe mcp_inventory_tests` + `cargo test -p vibe-cli --test app_runner`
   - `cargo xtask specmap`, `cargo xtask fs-guard check`, `cargo xtask conform check`
   - Live smoke: `vibe app runner create` → run ELF binary (ENV + fixed args + pass-through + exit code) → relocate dir → run again → `inspect --json` → `convert --to script` → run `.sh` → `convert --to binary` → run ELF again → verify system-launcher fail-closed on unwritable dir.
2. **`ssh base` (Windows NT 10.0.26300 `x86_64`):**
   - Sync code cleanly to a temp workspace on `base` (never dirtying unrelated dirs), build `vibe-exe-runner-kit` & `vibe-cli`, run `cargo test -p vibe-exe-runner -p vibe-exe-runner-kit`.
   - Live Windows smoke:
     - Create Console `exe-runner.exe` targeting a test command with baked `ENV` + fixed args + pass-through args + non-zero exit code → run directly → verify output & exact exit code!
     - Create GUI `exe-runner.exe` (`--gui`) → verify PE `OptionalHeader.Subsystem == 2` (`WINDOWS`) AND executes cleanly!
     - Embed a `.png` icon into `exe-runner.exe` → verify Win32 `System.Drawing.Icon::ExtractAssociatedIcon` (or `ExtractIconExW`) returns a valid non-null icon!
     - Clone icon from a real Windows `.exe` (e.g. `C:\Windows\notepad.exe`) when `--icon` is omitted → verify extracted icon is present on the generated `exe-runner.exe`!
     - Target a `.cmd` script without icon → verify stub default icon is untouched!
     - Bidirectional `.exe -> .cmd -> .exe` conversion via `vibe app runner convert --path ...` → verify both execute identically!
3. **`ssh flash` (macOS 15.7.7 `x86_64` Intel):**
   - Sync to temp workspace on `flash`, run `cargo test -p vibe-exe-runner -p vibe-exe-runner-kit`.
   - Live Intel macOS smoke:
     - Generate `exe-runner` Mach-O with ZERO `/usr/bin/codesign` invocation → run directly (ENV + args + pass-through + exit code) → run `codesign --verify --verbose=2` as **read-only oracle** and assert PASS!
     - Export a `.app` bundle with pure-Rust `.icns` + ad-hoc signed `Contents/MacOS/vibe-launcher` → verify `Contents/MacOS/vibe-launcher` is a Mach-O executable (NOT `#!/bin/sh`) and executes cleanly!
     - Bidirectional `binary <-> script` conversion round-trip!
4. **`ssh wmac` (macOS 27.2.1 `arm64` Apple Silicon):**
   - Sync to temp workspace on `wmac`, run `cargo test -p vibe-exe-runner -p vibe-exe-runner-kit`.
   - Live Apple Silicon smoke (the ultimate test of pure-Rust `LC_CODE_SIGNATURE`!):
     - Generate ARM64 `exe-runner` Mach-O with ZERO Apple `codesign` tool → execute directly on `arm64` kernel → assert `exit 0` (NO `SIGKILL` / `Code Signature Invalid`!) + `codesign --verify --verbose=2` read-only oracle PASS!
     - Test relocation (`mv` to new path / copy? Note atomic write / rename) + `binary <-> script` conversion round-trip!

## Cleanup
- Remove all temporary test workspaces created on `base`, `flash`, `wmac` after verification completes.
- Do NOT `git push` or mirror without explicit owner instruction.
