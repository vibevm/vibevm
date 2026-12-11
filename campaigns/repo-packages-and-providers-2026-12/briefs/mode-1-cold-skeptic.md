# Mode 1 Read-Only Audit Packet — Cold Security, Wire & Conformance Skeptic

`##subagent-quiet-clause` — Do NOT run the full 145k session boot lane. Read ONLY this packet, `/data/git/vibevm/campaigns/repo-packages-and-providers-2026-12/VISION.md`, and perform scoped read-only source inspection (`Grep` / `Glob` / `Read`, plus `wc -l`) in `/data/orca/workspaces/vibevm/vibevm-builder-8` at pinned commit `f47aef82b`.

## Hard Rules
- **STRICTLY READ-ONLY** on all repository tracked files: do NOT edit source files, do NOT run `cargo build` or `cargo test`, do NOT run `git commit`.
- Write your severity-ranked (`High` / `Medium` / `Low`) line-cited Markdown report ONLY to:
  `/data/git/vibevm/campaigns/repo-packages-and-providers-2026-12/audit/raw/cold-skeptic.md`

## Six Adversarial Audit Axes

1. **Archive & Secret Boundary Hazards (`.vibepkg` + `kind = "repo"`):**
   - Inspect `vibe_registry::spot::wire` archive tar/zip readers, `vibe-safefs`, `SpotAccessFile` (`crates/vibe-core/src/spot/access.rs`), `vibe-secrets`, and `registry.toml` writers.
   - Check tar/zip extraction hazards (zip-slip `..`, symlinks/hardlinks, decompression bombs, manifest/hash mismatch).
   - Check secret leakage hazards: if a `kind = "repo"` package carries an encrypted Telegram Spot `access.json` (`key_b64`, `invite`) inside its `.vibepkg`, wait — once installed into `~/.vibe/store` or cache, where do those bytes sit on disk (`0600` permissions vs world-readable CAS/store?), how does `key_b64` move into `vibe-secrets`, and how do we guarantee `registry.toml`, CLI output, `--json` envelopes, and error messages NEVER echo `key_b64` or private invite tokens?
   - Check `registry.toml` alias collision hazards: what if a `repo` package tries to register `name = "default"` or overwrite a user's manually configured corporate registry?

2. **Namespace Squatting, Trust Policy & Provider Isolation (`vibe-pkg-provider/1`):**
   - Inspect `vibe_core::trust::TrustPolicy` (`crates/vibe-core/src/trust.rs`) and `commands/app/short_name.rs`.
   - What prevents a malicious or buggy external `package_provider` (`mini-steam`) from returning coordinates outside its declared `namespace_group` (e.g. claiming to resolve `org.vibevm.core/vibe` or `../escape`), or returning launcher paths that escape `slot_dir` (`../../bin/sh`)?
   - What happens on bare `vibe install -g foo` when `foo` exists in BOTH a configured registry AND an active external provider, or in TWO external providers?
   - What happens when a user runs `vibe uninstall -g org.arcade/mini-steam` while `io.arcade.steam/snake@1.0.0` (installed via `mini-steam`) is still installed?

3. **Subprocess Execution, Environment Hygiene, Offline Mode & Future Daemon Extensibility:**
   - Check `conform.toml` (`ambient-env`, `no-unwrap-in-domain`, `unsafe-gate`), `fs-guard` (`xtask`), and subprocess execution patterns in `vibe-app`.
   - What environment variables MUST be scrubbed or passed when invoking a provider CLI/script? What timeouts / output size caps prevent a hung or runaway script from wedging `vibe search` or `vibe install -g`?
   - How must `--offline` (`VIBE_OFFLINE`) and `[source_policy]` interact with `type = "provider"` entries in `registry.toml`?
   - Verify the `transport` schema design (`kind = "cli"` today vs future `"http"` / `"grpc"` daemons) so future daemon transports require zero breaking changes to `vibe.toml` or `registry.toml`.

4. **Wire Schemas, `deny_unknown_fields`, and Frozen Tests (`vibe-wire` & `vibe-cli/tests`):**
   - Inspect `crates/vibe-wire/` (`schemas/**` or generated types for `search`, `app_index`, `list`, `registry`, `manifest`), `Lockfile`, `vibe_app::Index`, and `RegistrySection` for `#[serde(deny_unknown_fields)]` or JTD schema checks (`cargo xtask check-codegen`!) that could reject new fields or new enum variants (`PackageKind::Repo`, `RegistryType::Provider`, `provided_by`).
   - Check if any existing integration tests assert `PackageKind::ALL.len() == 9` or exact help strings (`crates/vibe-cli/src/cli/pkg.rs:27`!).

5. **Live Telegram Rate-Limit / Safety & Cross-Platform (Windows GNU) Hazards:**
   - Inspect `vibe_registry::spot` (`create_and_enroll_spot_repo`, `publish`, `pacing.rs`, `daemon`) for live Telegram operational gotchas when creating an encrypted Spot repository and publishing a package on `@olegchir`.
   - Check Windows GNU cross-compilation (`--target x86_64-pc-windows-gnu`) requirements for launching Python/script providers and creating script shims (`RunnerSpec` on Windows vs Unix `+x` shebangs!).

6. **Ranked Blockers & Required Mode 2 Contract Invariants:**
   - Summarize all findings ranked `High` / `Medium` / `Low` with exact `file:line` references and concrete contract rules Mode 2 MUST enforce.

When finished writing `/data/git/vibevm/campaigns/repo-packages-and-providers-2026-12/audit/raw/cold-skeptic.md`, call `orca orchestration worker_done`.
