# Entry `RPP-02` — `.vibepkg` Universal Archive Engine & Secret-Aware `kind = "repo"` Lifecycle

- **Wave:** 2a *(parallel with `RPP-03` & `RPP-04`, disjoint write set)*
- **Builder:** `vibevm-builder-6` (`claude-fable-5-2[1m]`), branch `rpp/RPP-02`
- **Spec Anchors:** `PROP-097#VIBEPKG-PORTABLE-ARCHIVE`, `PROP-097#REPO-PROVIDER-PACKAGES`

## Owned Write Area
- `crates/vibe-registry/src/vibepkg.rs` (and `vibepkg/**` if split)
- `crates/vibe-registry/src/repo_packages.rs` (and `repo_packages/**`)
- `crates/vibe-registry/src/lib.rs` (exporting `vibepkg` & `repo_packages`)
- `crates/vibe-registry/src/spot/accounts/store.rs` (only if exposing key-deletion/lookup helper already present at line 291)
- `crates/vibe-registry/tests/repo_packages_and_vibepkg.rs`

## Exact Deliverables
1. **`vibepkg` Packer & Bounded Local Archive Extractor (`crates/vibe-registry/src/vibepkg.rs`):**
   - `pack_vibepkg(source_dir: &Path, out_file: &Path, force: bool) -> Result<PackedVibepkg>`: validates `vibe.toml`, stages clean shippable files (excluding `.git`, `.vibe`, `target`), packs deterministic `.vibepkg` (tar.gz), self-decodes to verify canonical tree SHA-256 and validate any `SpotAccessFile` referenced by `[[repository]].access_file`, and writes `out_file` atomically (`0600` on Unix when secret-bearing).
   - `extract_verified_archive(archive_path: &Path) -> Result<VerifiedArchiveStage>`: bounded size (`<= 256 MiB`), magic-byte detection (`gzip` vs `zip`), extraction into a `0700` `TempDir` via `spot::wire` decoders, returning `manifest`, `archive_sha256`, `tree_sha256`, and `stage_dir` (`into_store(&store_root)` helper for non-secret packages).
2. **`repo_packages` Enrollment, Receipt Ledger, Uninstall & Spot Export (`crates/vibe-registry/src/repo_packages/`):**
   - `enroll_repo_package`: preflights all `[[repository]]` aliases against `default`, `vibespecs`, and foreign-owned rows in `registry.toml`; enrolls Git (`monorepo`, `github`, `gitverse`, `localdir` + `index_url`), plain Spot, and encrypted Spot (`SpotAccessFile` → Spot private `<settings>/tg/private/keys/<key_ref>.json`, optional live verification / join consent when transport supplied, offline refusal before mutation); stamps `provided_by = Some("<group>/<name>@<version>")`; never writes secret-bearing files into `<settings>/cache/`; writes `0600` receipt `<settings>/repos/installed/<group>__<name>.json`; atomically updates `registry.toml` via temp file + rename over `toml_preserve`.
   - `list_installed_repo_packages(settings: &Path)` & `uninstall_repo_package(settings: &Path, reg_path: &Path, target: &str, keep_repo: bool)`: removes owned `provided_by` rows (or detaches when `keep_repo`), garbage-collects unreferenced `<settings>/tg/private/keys/<key_ref>.json` and plain locators, and deletes the receipt.
   - `export_spot_repo_package(settings: &Path, reg_path: &Path, repo_alias: &str, group: &Group, pkg_name: &str, version: &semver::Version, description: Option<&str>, out_file: &Path, force: bool) -> Result<PackedVibepkg>`: synthesizes a `kind = "repo"` `.vibepkg` (`0600`) from an existing enrolled plain or encrypted Spot repository without leaving temporary plaintext access files on disk.
3. **Witness Suite (`crates/vibe-registry/tests/repo_packages_and_vibepkg.rs`):**
   - Deterministic `.vibepkg` packing, tamper refusal, Git + plain/encrypted Spot enrollment, zero `key_b64`/invite canary leakage in `<settings>/cache` / `registry.toml` / receipts / errors, foreign-alias collision refusal, upgrade preserving `enabled = false`, and `uninstall_repo_package` cleaning up both `registry.toml` and orphaned Spot key files while preserving shared keys.
