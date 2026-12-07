# Scope — `exe-runner-launchers-2026-12`

- **Baseline SHA:** `1c42a2dbdf...` (current `main` HEAD after `workflow-diagnose-perf-2026-12`; exact SHA recorded in `BASELINE.md`)
- **Campaign directory:** `campaigns/exe-runner-launchers-2026-12/`
- **Mode:** Mode 1 (Audit) — strictly read-only investigation. ZERO edits to product code, manifests, or normative specs.

## Owner Vision & Question

In corporate environments, executables are often permitted while scripts (`.cmd`, `.bat`, `.ps1`, `.sh`) are blocked by policy. Replace/complement app-package wrapper scripts with a **self-contained, platform-specific binary launcher template (`exe-runner`)** as the new default, while retaining full script mode support:

1. **Binary `exe-runner` (default):** Platform-specific universal binary stub into which target path, ENV variables, fixed CLI arguments, working directory, subsystem (`console`/`gui`), and **icon** are embedded directly (cross-platform icon embedding in pure Rust). Pass-through all runtime CLI arguments, exit codes, and signals to the actual executable.
2. **Self-contained macOS signing:** Generate valid macOS ad-hoc `LC_CODE_SIGNATURE` in **pure Rust with zero Apple toolchain / `codesign` dependency**, working on both Intel (`flash`) and Apple Silicon (`wmac`).
3. **Dual-mode + bidirectional conversion:** Support BOTH `binary` (default) and `script` launchers, plus a dedicated CLI command to convert existing launchers `script <-> binary` cleanly and reversibly.
4. **System-wide launcher installation:** Check existing manifest support; design opt-in/opt-out system-wide launcher installation across Windows, macOS, and Linux — controllable via CLI flags (`--system-launcher` / `--no-system-launcher`), with explicit default declaration in `vibe.toml` (overridable in both directions by CLI flags).
5. **Real cross-platform verification:** Plan live verification on `base` (Windows x64), `flash` (macOS Intel), `wmac` (macOS ARM64), and local Linux x64.

## In Scope

1. `crates/vibe-core/src/manifest/package/application*` (`ApplicationDecl`, `InstallerOptionDecl`, `LauncherDecl`, `StepDecl`, `Epoch` / compatibility).
2. `crates/vibe-app/src/` (`installer/`, `launch/`, `proxies.rs`, `icons.rs`, `desktop.rs`, `catalog/`, `index/`, `exposure.rs`, `ecosystem/elevation.rs`).
3. `crates/vibe-cli/src/bin/vibe-app-proxy*`, `crates/vibe-cli/src/cli/app.rs`, `crates/vibe-cli/src/commands/app/`, `crates/vibe-core/src/user_config/`.
4. `xtask/src/dist/`, `.github/workflows/release-distributions.yml`, `crates/vibe-publish/src/` (how `vibe-app-proxy` / new runner stubs are built, attested, packaged, and distributed across the 5 targets).
5. Existing `kind = "app"` packages in `vibevm/vibepacks/` (wrapper script patterns).
6. Normative specs `PROP-044`, `PROP-049`, `PROP-059`, `PROP-065`, `PROP-069`, `PROP-075`, `PROP-019`.

## Out of Scope

- Replacing `vibe self` VVM shims unless explicitly decided in the Decision Sheet.
- Apple Developer ID / Notarization or Windows Authenticode EV signing with third-party CAs (only pure-Rust ad-hoc signing for macOS is in scope).
- Pushing or releasing any packages/binaries during Mode 1.
