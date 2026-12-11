# Verification Report — `repo-packages-and-providers-2026-12` (`PROP-097`)

- **VibeSDD Change:** `chg-8f1569ab24a8d9fcd767e1118b99fb16`
- **Owning Spec:** `vibevm/vibespecs/common/PROP-097-repo-packages-and-ecosystem-providers.xml` (5/5 anchors `status="impl/done"`)
- **Date:** 2026-12-11

---

## 1. Delivered Commits (Process Neon Mode 1 → Mode 2 → Mode 3)

| Wave / Entry | Commit on `main` | Scope & Evidence |
|---|---|---|
| Mode 2 Spec & Gate F Rev 2 | `c9ae28521`, `994ccb9a0` | Authored `PROP-097`, change `chg-8f1569ab24a8d9fcd767e1118b99fb16`, frozen `CONTRACT.md`, cold Gate F review (`audit/raw/gate-f-review.md`) & Rev 2 reconciliation |
| Wave 1b (`RPP-04`) | `348a0564a` | Playable Python terminal `snake` (`1.0.0` & `1.1.0 [Golden Edition]`, POSIX `curses` + Windows `msvcrt` ANSI fallback, `--self-test`) + `org.arcade/mini-steam@1.0.0` `vibe-pkg-provider/1` package (`6/6` `test_demo.py` offline witnesses) |
| Wave 1a (`RPP-01`) | `329a8f9ef` | 10th package kind `PackageKind::Repo` (`kind = "repo"`), JTD + `xtask codegen`, `[[repository]]` positive allowlist, `[[package_provider]]` (`Cli | Http | Grpc`), `RegistrySection.provided_by`, `RegistryType::Provider`, and OS-locked atomic `mutate_registry_file_locked` |
| Wave 2b (`RPP-03`) | `81680c182` | `vibe-app::provider` (`vibe-pkg-provider/1` JSON-over-stdio `BoundProviderClient` with `env_clear()` runtime confinement, deadlines, concurrent stdout/stderr caps, staged `payload.tar.gz` + synthetic `vibe.toml` synthesis, `<settings>/providers/installations.json`, and `sync_installed_provider_registries` / `unregister_provider_registries`) |
| Wave 2a (`RPP-02`) | `d1a92befd` | `vibe-registry::{vibepkg, repo_packages}` (deterministic `.vibepkg` packing, `0700` private archive extraction, `VerifiedArchiveStage::into_store` secret-bearing `repo` hard fence, `enroll_repo_package`, `uninstall_repo_package` Spot key GC, and `export_spot_repo_package`; tightened `safefs-baseline.json` downward by 2) |
| Wave 3a (`RPP-05`) | `92a6fcc75` | `vibe pkg pack`, `vibe registry spot export-package`, direct `.vibepkg` / `t.me` `kind = "repo"` & `app` install, `steam:snake` & bare `snake` resolution (exit 7 on ambiguity), `vibe search`, optional default launcher in `vibe app run`, `vibe list -g`, `vibe app versions -g`, `vibe outdated -g`, `vibe update -g`, `vibe uninstall -g [--cascade] [--keep-repo]` (`32/32` CLI subprocess tests) |
| Wave 3c (`RPP-06`) | `69093f9f3` | Live Telegram finding fix: `retry_flood_wait_async` on read-only `messages::CheckChatInvite` & `resolve_public_peer_live`, secret-free `FloodWait` diagnostic preservation, and single-pass Spot resolution + `app::extras` reuse reducing `vibe install -g` invite checks from 3 to 1 |

---

## 2. Automated Test & Quality Gates

- `vibe-registry --test repo_packages_and_vibepkg` + `--lib`: **PASS** (3 integration + 628 unit tests)
- `vibe-app --test external_provider_engine` + `--lib`: **PASS** (4 integration + 387 unit tests)
- `vibe-cli --test cli_repo_packages_and_vibepkg --test cli_external_package_providers --test cli_remap_packages --test cli_app_short_name`: **PASS**
- `python3 campaigns/repo-packages-and-providers-2026-12/demo/test_demo.py`: **6/6 PASS**
- `cargo run --locked -p xtask -- check-codegen`: **PASS** (zero drift)
- `cargo run --locked -p xtask -- fs-guard check`: **PASS** (`0 stale, 0 violations`)
- `cargo run --locked -p xtask -- conform check`: **PASS** (`0 new findings`, every touched authored `.rs` file `< 600` physical lines; max 591)
- `cargo check --locked --workspace --all-targets`: **PASS**
- `cargo check --locked --target x86_64-pc-windows-gnu -p vibe-cli --bin vibe -p vibe-wt`: **PASS**
- `cargo run --locked -p xtask -- specmap --check` & `vibe --json check`: **PASS** (`0 errors`)

---

## 3. Live Encrypted Telegram + Mini-Steam + Python Snake End-to-End Witness (`@olegchir`)

*(All private invite links and encryption keys are redacted; bearer artifacts live exclusively in gitignored `demo/dist/` and `~/.vibe/tg/private/keys/` with `0600` permissions.)*

1. **Encrypted Telegram Spot Repository & Portable `.vibepkg` Export:**
   - Created private encrypted PNG Telegram Spot repository `arcade-vault` (`repo_id = spotrepo_f2e66b1fa8233d75`, `META generation 1 · #2 · packages: 1`) on `@olegchir`.
   - Published `org.arcade/mini-steam@1.0.0` (`tree_sha256 = sha256:7243c8fce1d50dd2ff23e077d703e874c4fe7ee1c425a9e625a4bfe675cf5965`).
   - Exported `campaigns/repo-packages-and-providers-2026-12/demo/dist/arcade-vault-repo-1.0.0.vibepkg` (`0600`, `470 B`, `archive_sha256 = 48df74ee3fed5e3253ff6322fcd3ea26d43491ba0941a6c6929a7ca1838defc3`), then ran `vibe registry spot forget arcade-vault` so `vibe registry spot list` was completely empty.
2. **Step 1 & 2 — Install `kind = "repo"` `.vibepkg`:**
   - `vibe install -g arcade-vault-repo-1.0.0.vibepkg --yes` → `install: repo org.arcade/arcade-vault-repo@1.0.0`.
   - Enrolled `arcade-vault` (`spot`, `provided by org.arcade/arcade-vault-repo@1.0.0`) in `~/.vibe/registry.toml`; verified `! -e ~/.vibe/cache/org.arcade/arcade-vault-repo` (`SECRET_FREE_CACHE_OK=1`) and `vibe list -g --kind repo`.
3. **Step 3 — Install `org.arcade/mini-steam` Live From Encrypted Telegram Spot:**
   - `vibe --unattended install -g org.arcade/mini-steam --yes` → fetched & decrypted `org.arcade/mini-steam@1.0.0` from Telegram `arcade-vault`, installed `mini-steam`, and auto-registered `steam` (`type = "provider"`, `namespace io.arcade.steam`, `provided by org.arcade/mini-steam@1.0.0`) in `~/.vibe/registry.toml`.
4. **Step 4 — Search, Bare-Name Resolution, Execution, Outdated & Upgrade (`1.0.0 → 1.1.0`):**
   - `vibe search snake` → `app io.arcade.steam/snake 1.1.0 steam · score 1 [provider]`.
   - `vibe --unattended install -g "snake@=1.0.0" --yes` → `resolved snake → io.arcade.steam/snake@1.0.0 (via provider steam)`; `snake --version` = `Terminal Snake 1.0.0`; `snake --self-test` & `vibe app run snake -- --self-test` = `SNAKE_SELF_TEST_OK version=1.0.0 score=1`.
   - `vibe outdated -g` → `io.arcade.steam/snake@1.0.0 1.0.0 → 1.1.0 [outdated]`.
   - `vibe --unattended update -g snake --yes` → upgraded to `Terminal Snake 1.1.0 [Golden Edition]` (`SNAKE_SELF_TEST_OK version=1.1.0 score=8`).
5. **Dependent Guard, Cascade Teardown & Final Live State Retention:**
   - Verified `vibe uninstall -g mini-steam --yes` refused while `snake` installations existed (`DEPENDENT_GUARD_OK=1`), then `vibe uninstall -g mini-steam --cascade --yes` and `vibe uninstall -g arcade-vault-repo --yes` cleanly removed `snake`, `mini-steam`, `steam`, and `arcade-vault` from `registry.toml`.
   - Re-installed the complete 4-step chain (`arcade-vault-repo-1.0.0.vibepkg` → `org.arcade/mini-steam@1.0.0` → `io.arcade.steam/snake@1.1.0`) and left it live on the machine for owner inspection.
