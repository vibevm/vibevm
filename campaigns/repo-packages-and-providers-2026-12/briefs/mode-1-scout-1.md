# Mode 1 Read-Only Audit Packet — Scout 1: `PackageKind`, `registry.toml`, Spot Access & `.vibepkg`

`##subagent-quiet-clause` — Do NOT run the full 145k session boot lane. Read ONLY this packet, `/data/git/vibevm/campaigns/repo-packages-and-providers-2026-12/VISION.md`, and perform scoped read-only source inspection (`Grep` / `Glob` / `Read`, plus `wc -l`) in `/data/orca/workspaces/vibevm/vibevm-builder-6` at pinned commit `f47aef82b`.

## Hard Rules
- **STRICTLY READ-ONLY** on all repository tracked files: do NOT edit source files, do NOT run `cargo build` or `cargo test`, do NOT run `git commit`.
- Write your complete line-cited Markdown report ONLY to:
  `/data/git/vibevm/campaigns/repo-packages-and-providers-2026-12/audit/raw/scout-1-package-kinds-registries-and-spot.md`

## Six Audit Questions (Cite exact `file:line` and report physical `wc -l` for every candidate file)

1. **`PackageKind` Exhaustive Match Inventory (`PROP-057 ##KIND-CODE-LAW`):**
   - Locate EVERY occurrence / exhaustive `match` on `vibe_core::PackageKind` across the entire workspace (`crates/**`, `xtask/**`).
   - Also inspect how `PackageKind::Remap` (`PROP-066`) is validated in `vibe-core::manifest`, rejected/handled in project `vibe install` vs global `vibe install -g`, listed in `vibe list -g`, and uninstalled in `vibe uninstall -g` (`crates/vibe-cli/src/commands/remap*`, `install/*`, `list.rs`, `uninstall*`).
   - Compare adding `PackageKind::Repo` (`kind = "repo"`) vs how `Remap` works: list every file and match arm that must be updated, with exact current physical line counts (`wc -l`).

2. **`registry.toml` Schema, `RegistrySection`, `RegistryType`, and `provided_by` Provenance:**
   - Inspect `RegistrySection`, `RegistryType`, `GlobalRegistryConfig`, `toml_preserve`, `merge_effective`, `crates/vibe-core/src/global_registry*`, `crates/vibe-core/src/manifest/*registry*`, and `crates/vibe-cli/src/commands/registry/*`.
   - Does `RegistrySection` use `#[serde(deny_unknown_fields)]` or custom TOML serialization?
   - How can we add an optional `provided_by: Option<String>` (e.g. `"org.arcade/arcade-vault-repo@1.0.0"`) and `RegistryType::Provider` (with provider metadata fields like `provider_id`, `namespace_group`, `provider_package`) to `RegistrySection` cleanly so `registry.toml` round-trips without breaking existing Git (`GitHub`/`GitVerse` monorepo & per-package + `index_url`), `Local`, or `Spot` entries or Workspace TUI repo views?

3. **Encrypted & Plain Telegram Spot Enrollment / Removal (`vibe-spot-access/1` & `vibe-secrets`):**
   - Trace `crates/vibe-core/src/spot/*`, `crates/vibe-registry/src/spot/manager*`, `access_source.rs`, `crates/vibe-cli/src/commands/tg_spot.rs` (`import_spot_repo_from_source`, `forget_spot_repo_local`, `add_unencrypted_repo_by_link`, `create_and_enroll_spot_repo`).
   - Where does `import_spot_repo_from_source` store `key_b64` and private `invite` (`vibe-secrets` keyring `SecretId` / `key_ref`)?
   - When `forget_spot_repo_local` runs today, does it also delete the keyring secret(s) (`key_ref` / `local_locator_ref`), or leave them behind? What exact function signature do we need so installing a `kind = "repo"` package enrolls either an ordinary Git registry OR a plain/encrypted Telegram Spot repository, and uninstalling that `repo` package cleanly removes the `registry.toml` row AND any package-owned keyring secrets?

4. **Universal Single-File Package Container (`.vibepkg`) & Direct `vibe install [-g] <file>`:**
   - Trace `vibe_registry::spot::wire::{pack_package_dir, pack_package_dir_zip}` (and unpack functions in `spot/wire*` / `share_link.rs`) and `crates/vibe-cli/src/commands/tg_share_install.rs` (`vibe install [-g] <t.me/...>`).
   - How does `tg_share_install.rs` turn downloaded bytes into a `CachedPackage` in `vibe_registry::store::store_root()` and feed `global::install_with_selected` (for `-g`) or `install::run_direct` (`message_pin`)?
   - Design the exact path for `vibe pkg pack` / `vibe registry spot export-package` producing a deterministic `.vibepkg` file and `vibe install [-g] ./foo-1.0.0.vibepkg` (and `.tar.gz` / `.zip` local package archives) reusing that exact store verification pipeline!

5. **Fence & Conformance Constraints:**
   - Check `crates/vibe-package-source/src/fence_tests.rs`, `crates/vibe-cli/src/composition/transfers/coverage_tests.rs` (or grep `coverage_tests.rs`), and `conform.toml` for any exact-set or module-boundary rules touching `vibe-core`, `vibe-registry`, `vibe-package-source`, or `vibe-cli`.

6. **Candidate File Physical Line Counts & Mode 3 Behavioral Witnesses:**
   - Table of every candidate `.rs` file with exact `wc -l` (flagging any file `>= 480` lines that must split into submodules to stay strictly `< 600` lines) + concrete Mode 3 test cases.

When finished writing `/data/git/vibevm/campaigns/repo-packages-and-providers-2026-12/audit/raw/scout-1-package-kinds-registries-and-spot.md`, call `orca orchestration worker_done`.
