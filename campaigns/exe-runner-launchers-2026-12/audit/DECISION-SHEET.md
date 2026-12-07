# Mode 1 Decision Sheet — `exe-runner-launchers-2026-12`

Before entering **Mode 2 (Decompose)** and freezing `CONTRACT.md`, please resolve these **5 product/architecture forks**. Every fork is genuine (cannot be inferred solely from code) and directly determines the public manifest schema, CLI commands, binary format, and security boundaries.

*(Note: Purely mechanical choices already settled by observed invariants:
- `vibe-exe-runner` stub is gzip-embedded inside `vibe` — keeps `DISTRIBUTIONS.json` & `vibe <= 1.0.15` `self update` 100% intact.
- Fixed pre-allocated `#[used]` static config slot — orthogonal to PE `.rsrc` and Mach-O `LC_CODE_SIGNATURE`, zero runtime file I/O.
- 100% pure Rust for PE `.rsrc` icons + PE `Subsystem`/`CheckSum` + macOS ad-hoc `LC_CODE_SIGNATURE` + `.icns`/`Info.plist` — ZERO Apple `codesign`, ZERO WinAPI/`rcedit`, ZERO PowerShell.
- `vibe` never self-elevates (`sudo`/UAC) — fails closed with clear guidance on `PermissionDenied`.
- All new `vibe.toml` / `config.toml` / `site-profile.toml` fields are optional so existing packages stay 100% compatible with `vibe 1.0.15`.
- **Owner-settled icon fallback cascade (2026-12-07):** (1) explicit icon from `vibe.toml` / `--icon` → (2) if unset, pure-Rust clone from target executable (Windows PE `.rsrc` `RT_GROUP_ICON`+`RT_ICON`; macOS `.app` bundle `CFBundleIconFile` `.icns`) → (3) if target is a script or carries no icon, keep the `vibe-exe-runner` stub template's default icon untouched.)*

---

## Fork 1 — Which Launcher Surfaces Use `exe-runner` by Default?

Today `vibe` has three launcher surfaces:
1. **App-package wrappers** inside `$VIBE_OUT/bin/` (currently recipe-written `.sh`/`.cmd` scripts in `hermes`, `openspec-cli`, `specify-cli`, `vibevm-doc`, etc.)
2. **OS desktop/menu launchers** (`vibe app launchers --export-system`: currently Linux `.desktop`, Windows `.lnk` via PowerShell, macOS `.app` with `#!/bin/sh` shim)
3. **CLI PATH shims** (`<settings>/opt/bin/<cmd>[.exe]`: already native `vibe-app-proxy` binary for dynamic slot switching)

- **Option A `(Recommended)` — App-package wrappers + OS desktop/menu wrappers use `exe-runner` by default; `opt/bin` keeps `vibe-app-proxy` (with `binary <-> script` conversion supported on both!):**
  - App packages gain declarative `env` on `[[installer_options.launchers]]` + automatic `exe-runner` wrapper generation (eliminating `.sh`/`.cmd` wrapper scripts inside app payloads!).
  - macOS `.app/Contents/MacOS/vibe-launcher` becomes a pure-Rust ad-hoc signed `exe-runner` Mach-O (zero `#!/bin/sh`!).
  - Windows Start Menu / standalone desktop launchers become `exe-runner` `.exe` with embedded `.rsrc` icon and proper `GUI`/`CONSOLE` subsystem (zero PowerShell `WScript.Shell`!).
  - Linux keeps `.desktop` pointing to an `exe-runner` binary (or direct CLI binary in `/usr/local/bin` for system scope).
  - `<settings>/opt/bin/<cmd>` stays on `vibe-app-proxy` (already a native binary, preserves 1 immutable hash + `VIBE_APP_USE` + slot switching, upgraded with per-launcher `env`), AND `convert` can switch both app wrappers and `opt/bin` proxies `binary <-> script`.
- **Option B — Replace `vibe-app-proxy` in `opt/bin` with `exe-runner` too:**
  - Single binary format everywhere, smaller per-copy size (~450 KB vs ~1.5 MB).
  - *Cost:* Every `vibe app use` / `update -g` / `storage move` would have to rewrite binaries in `opt/bin`, and per-shell `VIBE_APP_USE` overrides stop working unless `exe-runner` duplicates `vibe-app-proxy`'s `index.json` + `storage.toml` parser (which pulls `serde`/`toml` back in and bloats the stub).
- **Option C — App-package wrappers + standalone CLI `exe-runner` only (leave `--export-system` untouched for now):**
  - Narrower scope, leaves PowerShell `.lnk` and macOS `#!/bin/sh` `.app` shim as-is.

---

## Fork 2 — Target Resolution Mode Inside `exe-runner` (Relocation, Updates & Telemetry)

How should an `exe-runner` locate what it executes?

- **Option A `(Recommended)` — Hybrid two-mode config inside one `exe-runner` stub:**
  1. **`Direct` mode** (default for **in-payload app wrappers** and standalone wrappers): embeds `$exe_dir`-relative (or explicit) target path + `env` (`set`/`unset`/`path_prepend`) + fixed `args` + optional `cwd`. Survives `vibe storage move` and library re-attach with ZERO rewrites and ZERO `vibe` CLI startup overhead!
  2. **`Direct` mode with baked absolute path (or `VibeStart` mode)** for **OS-exported / system launchers**:
     - Sub-choice **A1 (`Recommended`)**: OS-exported / system launchers default to **direct execution** of the resolved target/proxy (or `$exe_dir`-relative payload when possible) — zero `vibe` startup overhead, 100% self-contained, automatically refreshed on `vibe update -g` / `rollback` / `storage move` (using the same `export::rekey` hook!).
     - Sub-choice **A2**: OS-exported / system launchers invoke `<vibe> app start <group>/<name>#<id>` (with baked `VIBE_SETTINGS`), preserving `usage.json`, `vibe app running`, `stop`, `watch`, and live `storage move` without rewriting system binaries.
- **Option B — Always `Direct` (baked target + ENV + args, never invokes `vibe`):**
  - Simplest mental model: every `exe-runner` is purely `exec(target, fixed_args + argv[1..], env, cwd)`.
  - *Trade-off:* External/system launchers bypass `usage.json` / `vibe app running` / `stop` / `watch`, and need re-sync after `update -g` / `storage move` (which may require elevation if in system dirs).
- **Option C — Always dynamic (`vibe app start`):**
  - Loses the self-contained "baked ENV + args + target" property for app-package wrappers.

---

## Fork 3 — System-Wide Launcher Scope, Manifest Field & Cross-User Safety

Owner requested: optional CLI flag to install a system-wide launcher (all 3 OSes) + manifest declaration in `vibe.toml` to enable it by default + negative CLI flag to override/cancel it.

1. **Manifest + CLI + Config precedence (`proposed`):**
   - `vibe.toml`: `system_launcher = true` (optional `bool`, default `false`) on `[application]` (app-wide default) and/or `[[installer_options.launchers]]` (per-launcher override).
   - `config.toml` & `site-profile.toml`: `[launchers] system = true|false` (optional) and `[launchers] mode = "binary" | "script"` (default `"binary"`).
   - CLI on `vibe install -g` / `update -g` / `vibe app launchers --export-system`: `--system-launcher` / `--no-system-launcher` (highest precedence: `CLI > user config > site-profile > package vibe.toml > false`).
2. **What gets installed into system-wide paths?**
   - **Option A `(Recommended)` — Both OS Menu AND System CLI path (per launcher kind):**
     - **GUI/Menu launchers:** Linux `/usr/local/share/applications/` (+ `/usr/local/share/icons/hicolor/`), macOS `/Applications/<Name>.app`, Windows `%ProgramData%\Microsoft\Windows\Start Menu\Programs\...` (`exe-runner` `.exe` with embedded icon!).
     - **CLI (`Command`) launchers / `public_commands`:** Linux `/usr/local/bin/<cmd>`, macOS `/usr/local/bin/<cmd>`, Windows `%ProgramData%\vibevm\bin\<cmd>.exe`.
   - **Option B — OS Desktop/Menu entries only** (`/usr/local/share/applications`, `/Applications`, `%ProgramData%\...\Start Menu\Programs`), NOT `/usr/local/bin` or `%ProgramData%\vibevm\bin`.
3. **Security policy when a system-wide launcher targets a binary inside the user's private `~/.vibe`:**
   - **Option S1 `(Recommended)` — Allow on single-user/explicit invocation with clear security warning, OR require `--allow-user-target` when running as root/admin? Let's make it crisp:**
     - **Strict (`S-Strict`)**: Refuse writing a system-wide launcher pointing into a user's writable `$HOME` unless `--allow-user-home-target` is passed (prevents cross-user LPE on multi-user machines; ideal for shared servers/IT).
     - **Pragmatic (`S-Pragmatic`, `Recommended` for desktop/laptop)**: Allow when the user explicitly requests `--system-launcher` (or consents on manifest-declared `system_launcher = true`) and emit a clear notice when the target lives under user `$HOME` (other OS accounts may lack read permission; for multi-user machines use a shared system `install_root` / library).

---

## Fork 4 — `binary <-> script` Conversion CLI Surface & Scope

- **Option A `(Recommended)` — New `vibe app runner` subcommand family + `--launcher-mode binary|script` default:**
  - `vibe app runner convert [<PACKAGE> | --all | --path <FILE>] --to <binary|script> [--force] [--dry-run]`
    - Converts managed app wrappers, OS launchers (`.app` / Start Menu), and optionally `opt/bin` proxies losslessly `binary <-> script`!
    - Also supports converting a standalone `exe-runner` binary ↔ managed vibe script by `--path <FILE>`.
    - Uses SHA-256 ownership receipts + structured script header (`vibe-managed-launcher: 1`) so user-edited or foreign scripts are NEVER overwritten without `--force`.
  - `vibe app runner inspect <FILE>` — prints the embedded target, `env`, `args`, `cwd`, subsystem, icon presence, signature status, and SHA-256 (critical for InfoSec auditability!).
  - `vibe app runner create --target <PATH> --out <FILE> [--arg ...] [--env K=V ...] [--cwd ...] [--icon ...] [--gui] [--format binary|script]` — direct standalone builder (also handy for testing & power users!).
  - `vibe install -g ... --launcher-mode <binary|script>` (overrides `[launchers] mode`, default `binary`).
- **Option B — Only managed packages (`vibe app runner convert [<PACKAGE> | --all] --to binary|script`), no standalone `create` / `--path` mode:**
  - Smaller CLI surface; still includes `inspect`.

---

## Fork 5 — Declarative Wrapper Syntax in `vibe.toml` (for App Package Authors)

How should `kind = "app"` packages (like `hermes`, `openspec-cli`, `specify-cli`, `vibevm-doc`, `qwen-code`) declare wrappers without writing `install.sh` / `install.ps1` wrapper generators?

- **Option A `(Recommended)` — Declarative `env` on `[[installer_options.launchers]]` + declarative `kind = "launcher_wrapper"` step (or automatic wrapper emission from `launchers`):**
  - Add `env = { KEY = "VALUE" }` (supporting `$app_root`, `$app_bin`, `$vibe_home`, plus optional path-prepend syntax or `env_prepend`) and optional `system_launcher = true` directly to `LauncherDecl` (`[[installer_options.launchers]]`) + `system_launcher = true` on `[application]`.
  - Add a declarative install step `kind = "wrapper"` (generates `$VIBE_OUT/<output>` as `exe-runner` by default or managed script under `--launcher-mode script`, with `target`, `args`, `env`, `cwd`, `gui`, `icon`), so recipes like `hermes`/`openspec-cli`/`specify-cli`/`vibevm-doc` stop writing `bin/foo` + `bin/foo.cmd` by hand!
  - Packages NOT using the new fields remain 100% compatible with `vibe 1.0.15`; packages using them set `min_vibe_version = "1.0.16"`.
- **Option B — `LauncherDecl.env` + `system_launcher` only (no new `StepKind` variant):**
  - Avoids adding a 9th `StepKind`, generates wrappers automatically from `[[installer_options.launchers]]` when `wrapper = true` (or during export/proxy sync), without touching the step engine.
