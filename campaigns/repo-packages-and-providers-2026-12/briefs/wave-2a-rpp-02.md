# Worker Packet — Wave 2a (`RPP-02`: `.vibepkg` Universal Archive Engine & Secret-Aware `kind = "repo"` Lifecycle)

`##subagent-quiet-clause` — Do NOT run the full 145k session boot lane. Read ONLY this packet, `campaigns/repo-packages-and-providers-2026-12/CONTRACT.md` (§1.2, §1.3, §2), `campaigns/repo-packages-and-providers-2026-12/entries/RPP-02.md`, `campaigns/repo-packages-and-providers-2026-12/audit/raw/scout-1-package-kinds-registries-and-spot.md` (§3–§4), `vibevm/vibespecs/common/PROP-097-repo-packages-and-ecosystem-providers.xml`, and the existing files in `crates/vibe-registry/src/` (`lib.rs`, `store.rs`, `shippable.rs`, `spot/wire/**`, `spot/share_link.rs`, `spot/manager/**`, `spot/accounts/**`, `multi_registry_resolver/spot_source.rs`) and `crates/vibe-core/src/{spot/**,global_registry/**,manifest/package/repo_decl.rs}`.

## Worktree & Branch
- Worktree: `/data/orca/workspaces/vibevm/vibevm-builder-6`
- Branch: `rpp/RPP-02` (checked out from `main` after `RPP-01` merge).

## Authorized Write Area (100% Disjoint From `RPP-03`!)
- `crates/vibe-registry/src/vibepkg.rs` (and `crates/vibe-registry/src/vibepkg/**` if split)
- `crates/vibe-registry/src/repo_packages.rs` (and `crates/vibe-registry/src/repo_packages/**`)
- `crates/vibe-registry/src/lib.rs` (exposing `pub mod vibepkg;` and `pub mod repo_packages;`)
- `crates/vibe-registry/src/spot/accounts/store.rs` (ONLY if exposing an existing private key/locator read or delete helper needed by `repo_packages`)
- `crates/vibe-registry/tests/repo_packages_and_vibepkg.rs`

## Critical Constraints
1. Every touched/created `.rs` file strictly `< 600` physical lines (`wc -l`).
2. Attach `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-097#VIBEPKG-PORTABLE-ARCHIVE");` on `vibepkg` modules and `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-097#REPO-PROVIDER-PACKAGES");` on `repo_packages` modules.
3. Implement the **EXACT** public types and function signatures frozen in `CONTRACT.md` §2.1 & §2.2 so Wave 3 (`RPP-05`) compiles against them with zero signature mismatches!

## Exact Deliverables
1. **`crates/vibe-registry/src/vibepkg.rs` (`CONTRACT.md` §2.1):**
   - `PackedVibepkg`, `VerifiedArchiveStage` (`into_store(&Path) -> Result<CachedPackage, RegistryError>` refusing `kind == Repo` with any `access_file` as a hard `H1` fence!), `pack_vibepkg`, `extract_verified_archive`, `stage_from_fetched_message`.
   - `pack_vibepkg`: validates `source_dir/vibe.toml`, stages shippable files into a clean temp dir (excluding `.git`, `.vibe`, `target`), validates any `[[repository]].access_file` via `serde_json::from_slice::<vibe_core::spot::SpotAccessFile>` (never echoing raw secret bytes on error!), packs deterministic tar.gz via `spot::wire::pack_package_dir`, self-decodes to verify `tree_sha256`, refuses existing `out_file` unless `force`, and writes atomically (`0600` on Unix / `vibe_safefs::windows_private_file` on Windows when `secret_bearing`).
   - `extract_verified_archive`: enforces `<= 256 MiB` compressed file size AND bounded decompressed total stream bytes, sniffs gzip (`1f 8b`) vs ZIP (`50 4b 03 04`), extracts into a `0700` `TempDir`, validates `vibe.toml`, and computes `archive_sha256` (64 lowercase hex) and `tree_sha256` (`"sha256:<64 hex>"`).
2. **`crates/vibe-registry/src/repo_packages/` (`CONTRACT.md` §2.2):**
   - `InstalledRepoPackageReceipt`, `OwnedRegistryRecord`, `RepoSpotOnline`, `enroll_repo_package`, `list_installed_repo_packages`, `uninstall_repo_package`, `export_spot_repo_package`.
   - Use `vibe_core::global_registry::mutate_registry_file_locked(reg_path, ...)` for atomic locked updates to `registry.toml`.
   - Preflight all `[[repository]]` aliases against `"default"`, `"vibespecs"`, `effective_protected_aliases`, duplicate aliases within the batch, and manual or foreign-owned rows in `reg_path` BEFORE writing any Spot private key or contacting Telegram!
   - Support Git/Localdir (`Monorepo | Github | Gitverse | Localdir`, preserving `index_url`), plain/raw Spot (`Spot` without `access_file`, verifying head via `spot_online` and storing private invite locator if private invite URL), and encrypted Spot (`Spot` with `access_file`, verifying live head via `spot_online`, storing key + optional invite in `<settings>/tg/private/keys/<key_ref>.json` via Spot's `store_repo_key`, and projecting secret-free `RegistrySection` via `SpotAccessFile::to_registry_entry`). Stamp `provided_by = Some(format!("{}/{}@{}", pkg.group, pkg.name, pkg.version))` on every enrolled row!
   - Reinstall/upgrade of the same `<group>/<name>`: preserve `enabled = false` on surviving aliases, remove dropped aliases from `registry.toml`, and garbage-collect any retired Spot key unreferenced elsewhere.
   - `uninstall_repo_package`: match `<group>/<name>` or unique bare `<name>` across `<settings>/repos/installed/*.json`; remove owned `provided_by` rows (or clear `provided_by` when `keep_repo == true`), delete `<settings>/tg/private/keys/<key_ref>.json` and `<settings>/tg/private/locators/<alias>/<repo_id>` ONLY when referenced by zero remaining `reg_path` rows and zero remaining receipts, and delete the receipt file.
   - `export_spot_repo_package`: reads enrolled Spot repo `repo_alias` from `reg_path` + `<settings>/tg/private/keys/<key_ref>.json` (or plain locator/public URL), synthesizes a `0700` temp `kind = "repo"` package directory (`vibe.toml` + `spot-access.json` when encrypted), and calls `pack_vibepkg(..., out_file, force)`.
3. **Comprehensive Integration Tests (`crates/vibe-registry/tests/repo_packages_and_vibepkg.rs`):**
   - Deterministic `.vibepkg` packing & ZIP/tar.gz extraction, `into_store` hard refusal on secret-bearing `repo` stage, Git + plain Spot + encrypted Spot (using fake `TelegramTransport`) enrollment, canary verification proving zero `key_b64`/invite bytes in `<settings>/cache`, `registry.toml`, receipts, or errors, foreign alias collision refusal, upgrade `1.0.0 -> 1.1.0` preserving `enabled = false` and removing retired aliases, `export_spot_repo_package` round-trip into a fresh scratch consumer settings dir, and `uninstall_repo_package` cleaning up `registry.toml` + orphaned Spot key files while retaining shared keys!

## Mandatory Gates Before `worker_done`
1. `rustfmt --check --edition 2024` on all touched/created `.rs` files, and `wc -l` strictly `< 600` on each.
2. `TMPDIR=/tmp cargo test --locked -p vibe-registry --test repo_packages_and_vibepkg` and `TMPDIR=/tmp cargo test --locked -p vibe-registry --lib`
3. `TMPDIR=/tmp cargo run --locked -p xtask -- fs-guard check` (0 stale, 0 violations) and `TMPDIR=/tmp cargo run --locked -p xtask -- conform check` (0 new).
4. Commit cleanly on `rpp/RPP-02` (`feat(registry): implement vibepkg archives and secret-aware repo package lifecycle`), ZERO AI attribution, NO `git push`, and call `orca orchestration worker_done`.
