# Acceptance — `chg-8f1569ab24a8d9fcd767e1118b99fb16`

1. **Vocabulary, Wire & Schema Parity:**
   - `cargo xtask check-codegen` and `cargo test --locked -p vibe-wire --test vocabulary_parity --test open_vocabulary` pass with `repo` admitted as the 10th `PackageKind`.
   - `RegistrySection` round-trips `provided_by` across all registry types and `type = "provider"` (`provider_id`, `namespace_group`, `provider_package`) via `toml_preserve` without altering unrelated rows or comments.

2. **`.vibepkg` & `kind = "repo"` Lifecycle & Secret Hygiene:**
   - `vibe pkg pack` and `vibe registry spot export-package` produce deterministic `.vibepkg` archives; `vibe install -g ./<file>.vibepkg` and `t.me/...` share links enroll Git and plain/encrypted Telegram Spot repositories with `provided_by`.
   - Encrypted `SpotAccessFile` secrets (`key_b64`, `invite`) never persist in `<settings>/cache/`, `registry.toml`, receipts, stdout/stderr, or `--json` outputs; `vibe uninstall -g <repo-pkg>` removes owned `registry.toml` rows and deletes unreferenced `<settings>/tg/private/keys/<key_ref>.json`.

3. **External Package Ecosystem Provider (`vibe-pkg-provider/1`):**
   - Native binary and Python script providers declared via `[[package_provider]]` auto-register `type = "provider"` in `registry.toml` on `vibe install -g` and unregister on `vibe uninstall -g` (refusing orphaned dependent apps unless `--cascade`).
   - `vibe search`, `vibe install -g <name>` and `vibe install -g <provider>:<name>`, PATH shim execution, `vibe app run <name>`, `vibe list -g`, `vibe app versions <name>`, `vibe outdated -g`, `vibe update -g <name>`, and `vibe uninstall -g <name>` pass automated subprocess witnesses (including collision exit 7, `namespace_group` confinement, `$app_root` path confinement, and `--offline` / disabled zero-spawn).

4. **Live End-to-End Encrypted Telegram + Mini-Steam + Python Snake Demo:**
   - Executed against the logged-in `@olegchir` Telegram account: encrypted Spot repo created → Python `org.arcade/mini-steam` published → `org.arcade/arcade-vault-repo` `.vibepkg` exported → clean-state 4-step user chain verified end-to-end installing and running playable Python `snake`, updating `1.0.0` → `1.1.0`, testing teardown/re-enrollment, and leaving the live demo artifacts ready for owner inspection.
   - All repository gates pass: every touched `.rs` file `< 600` physical lines, `--workspace --all-targets`, Windows GNU cross-check, `fs-guard` (0 stale/0 violations), `conform` (0 new), `specmap --check`, and `vibe check` (0 errors).
