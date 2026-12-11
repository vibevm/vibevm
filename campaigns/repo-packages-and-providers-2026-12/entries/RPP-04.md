# Entry `RPP-04` — Python Terminal Snake Game & Mini-Steam Ecosystem Provider Package

- **Wave:** 2c *(parallel with `RPP-02` & `RPP-03`, disjoint write set)*
- **Builder:** `vibevm-builder-8` (`claude-fable-5-2[1m]`), branch `rpp/RPP-04`
- **Spec Anchors:** `PROP-097#EXTERNAL-PACKAGE-PROVIDER-PROTOCOL`, `PROP-097#PROVIDER-APP-LIFECYCLE-AND-SEARCH`

## Owned Write Area
- `campaigns/repo-packages-and-providers-2026-12/demo/**` ONLY (zero touches to `crates/**`).

## Exact Deliverables
1. **Playable Terminal Python Game (`demo/catalog/snake-1.0.0/snake.py` & `demo/catalog/snake-1.1.0/snake.py`):**
   - Pure Python 3 standard library (zero pip dependencies):
     - Interactive `curses` arcade UI when run in a terminal (`WASD` / Arrow keys, score HUD, speed ramp, border, pause `p`, restart `r`, quit `q`), with `1.1.0` adding bonus golden apples & high-score display so `vibe update -g snake` produces a visibly verifiable upgrade!
     - `--version` prints `Terminal Snake 1.0.0` (or `1.1.0`) and exits 0.
     - `--self-test` runs a deterministic headless engine simulation (spawn, step movement, food consumption + growth + score increment, wall/self collision detection) without needing a TTY, printing `SNAKE_SELF_TEST_OK version=<ver> score=<n>` and exiting 0.
2. **Mini-Steam External Package Provider App (`demo/mini-steam-pkg/`):**
   - Complete, valid `org.arcade/mini-steam@1.0.0` `kind = "app"` package ready to pack/publish into the encrypted Telegram Spot repository:
     - `vibe.toml` declaring `[package]` (`group = "org.arcade"`, `name = "mini-steam"`, `version = "1.0.0"`, `epoch = 1`, `kind = "app"`), `[application]` (`id = "mini-steam"`), `[[package_provider]]` (`id = "steam"`, `title = "Mini-Steam Arcade Store"`, `namespace_group = "io.arcade.steam"`, `protocol = "vibe-pkg-provider/1"`, `capabilities = ["search", "resolve", "versions", "install", "uninstall"]`, `transport = { kind = "cli", launcher = "mini-steam-provider" }`), and `[[installer_options]]` for Linux/macOS/Windows staging `payload.tar.gz` (containing `mini_steam_provider.py` and bundled game catalog `catalog/snake-1.0.0/snake.py` + `catalog/snake-1.1.0/snake.py`, with optional `MINI_STEAM_MAX_VERSION` or catalog toggle so both `1.0.0` initial install and `1.1.0` update can be demonstrated!) and exposing launcher `mini-steam-provider` (`command:python3` / `python` + `$app_root/mini_steam_provider.py`) and public CLI `mini-steam`.
     - `mini_steam_provider.py` implementing both human CLI (`mini-steam catalog`, `mini-steam info`) AND `--vibe-provider-rpc` (`vibe-pkg-provider/1` over stdin/stdout: `info`, `search`, `versions`, `resolve` supporting `"snake"`, `"terminal-snake"`, and `"appid-1001"` + semver `version_req`, `install` emitting JSONL progress events + copying `snake.py` into `stage_dir`, and `uninstall` writing an optional receipt log when `MINI_STEAM_STATE_DIR` is set).
     - `build_payload.py` (deterministic `payload.tar.gz` builder + SHA-256 updater in `vibe.toml`) and `test_demo.py` (`python3 test_demo.py` exercising `snake.py --self-test` for both versions and every `vibe-pkg-provider/1` RPC operation!).
