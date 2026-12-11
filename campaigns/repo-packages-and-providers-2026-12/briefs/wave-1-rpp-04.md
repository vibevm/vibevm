# Worker Packet — Wave 1 Parallel (`RPP-04`: Playable Python Snake 1.0/1.1 & Mini-Steam Provider Demo Package)

`##subagent-quiet-clause` — Do NOT run the full 145k session boot lane. Read ONLY this packet, `campaigns/repo-packages-and-providers-2026-12/CONTRACT.md` (§1.3, §3.1, §4), `campaigns/repo-packages-and-providers-2026-12/entries/RPP-04.md`, and `crates/vibe-core/src/manifest/package/application.rs` (lines 80–120 & 220–360, read-only, to match exact `[application]` and `[[installer_options]]` TOML syntax).

## Worktree & Branch
- Worktree: `/data/orca/workspaces/vibevm/vibevm-builder-8`
- Branch: `rpp/RPP-04`

## Authorized Write Area (100% Disjoint From Rust Crates!)
- `campaigns/repo-packages-and-providers-2026-12/demo/**` ONLY! Do NOT edit any file outside `campaigns/repo-packages-and-providers-2026-12/demo/`.

## Exact Deliverables
1. **`campaigns/repo-packages-and-providers-2026-12/demo/.gitignore`:**
   - Ignore `dist/` and `__pycache__/` and `*.pyc` so live secret-bearing `.vibepkg` exports generated in Wave 3b under `demo/dist/` can never be accidentally committed to Git!
2. **Playable Terminal Python Game (`demo/catalog/snake-1.0.0/snake.py` & `demo/catalog/snake-1.1.0/snake.py`):**
   - Pure Python 3 standard library (zero external dependencies):
     - `--version`: prints `Terminal Snake 1.0.0` (or `Terminal Snake 1.1.0 [Golden Edition]`) and exits 0.
     - `--self-test`: runs a deterministic headless simulation of the game engine (board init, movement ticks, eating food, snake length + score increase, wall/self collision detection; in `1.1.0`, also golden-apple bonus food & high-score tracking!) without needing a TTY, printing `SNAKE_SELF_TEST_OK version=1.0.0 score=<N>` (or `version=1.1.0`) and exiting 0.
     - Interactive play (no flags): full playable arcade game using `curses` on POSIX terminals (`WASD` and Arrow keys, bordered arena, live score & controls bar, speed ramp, `p` pause, `r` restart on game over, `q` quit), with a clean Windows fallback (`msvcrt` + ANSI escape rendering if `import _curses` fails on Windows!).
3. **Mini-Steam External Package Provider (`demo/mini-steam-pkg/`):**
   - `src/mini_steam_provider.py` implementing BOTH:
     - Human CLI (`mini-steam info`, `mini-steam catalog`, `mini-steam search <q>`) for interactive user inspection; AND
     - `--vibe-provider-rpc`: exact `vibe-pkg-provider/1` JSON-over-stdio contract from `CONTRACT.md` §3.1!
       - Reads one UTF-8 JSON request from `sys.stdin`:
         - `op == "info"`: returns `{"protocol":"vibe-pkg-provider/1","ok":true,"provider_id":"steam","title":"Mini-Steam Arcade Store","capabilities":["search","resolve","versions","install","uninstall"]}`
         - `op == "search"`: matches `query` (case-insensitive substring over `name`, `title`, `description`, `keywords`, `aliases`; empty query returns all catalog items up to `limit`). Notice: inspect `os.environ.get("MINI_STEAM_CATALOG_PHASE", "all")` — if `"v1_only"`, advertise only `1.0.0` (useful for testing `1.0.0` install then `update -g` when `1.1.0` becomes available!), and by default (`"all"`) advertise both `1.0.0` and `1.1.0` (with `1.1.0` as latest, while `version_req = "=1.0.0"` or `"1.0.0"` selects `1.0.0`!).
         - `op == "versions"`: supports queries `"snake"`, `"terminal-snake"`, `"1001"`, `"appid-1001"`, returning `{"protocol":"vibe-pkg-provider/1","ok":true,"name":"snake","versions":["1.0.0","1.1.0"]}` (or `["1.0.0"]` if `MINI_STEAM_CATALOG_PHASE == "v1_only"`), and `{"protocol":"vibe-pkg-provider/1","ok":false,"code":"not_found","message":"..."}` for unknown games!
         - `op == "resolve"`: resolves `"snake"`, `"terminal-snake"`, `"1001"`, or `"appid-1001"` against optional semver `version_req` (`"*"`, `""`, `"=1.0.0"`, `"1.0.0"`, `"^1.0"`, `"=1.1.0"`, etc.), returning `external_id: "1001"`, `name: "snake"`, `version`, `title`, `description`, `license: "UPL-1.0"`, and `commands`:
           - On `"windows"` platform: `[{"name":"snake","executable":"command:python","args":["$app_root/snake.py"],"gui":false}]`
           - On `"linux"` / `"macos"` (all other platforms): `[{"name":"snake","executable":"command:python3","args":["$app_root/snake.py"],"gui":false}]`
         - `op == "install"`: validates `external_id`/`name`/`version`, emits 2 JSONL progress lines on `stdout` (`{"event":"progress","message":"Downloading snake payload from Mini-Steam...","bytes":..., "total":...}` and `100%`), copies the matching bundled `catalog/snake-<version>/snake.py` into `stage_dir/snake.py` (`0o755`), and emits final line `{"protocol":"vibe-pkg-provider/1","ok":true,"installed_files":["snake.py"]}`!
         - `op == "uninstall"`: if `os.environ.get("MINI_STEAM_RECEIPT_LOG")` is set, appends a line recording `uninstall:<name>@<version>`; returns `{"protocol":"vibe-pkg-provider/1","ok":true}`.
   - `build_package.py`: builds a clean, deterministic `demo/mini-steam-pkg/package/` directory containing:
     - `payload.tar.gz` (deterministic gzipped tar of `mini_steam_provider.py` + `catalog/snake-1.0.0/snake.py` + `catalog/snake-1.1.0/snake.py`)
     - `vibe.toml` with valid `[package]` (`group = "org.arcade"`, `name = "mini-steam"`, `version = "1.0.0"`, `epoch = 1`, `kind = "app"`, `description = "Mini-Steam external app ecosystem provider for VibeVM"`, `license = "UPL-1.0"`), `[application]` (`id = "mini-steam"`), `[[package_provider]]` (`id = "steam"`, `title = "Mini-Steam Arcade Store"`, `namespace_group = "io.arcade.steam"`, `protocol = "vibe-pkg-provider/1"`, `capabilities = ["search", "resolve", "versions", "install", "uninstall"]`, `[package_provider.transport]` `kind = "cli"`, `launcher = "mini-steam-provider"`), and `[[installer_options]]` covering Linux (`x86_64`, `aarch64`), macOS (`x86_64`, `aarch64`), and Windows (`x86_64`) with `[installer_options.installation]` (`type = "tar_gz"`, `source = "payload.tar.gz"`, `sha256 = "<computed-sha256>"`), launcher `mini-steam-provider` (`executable = "command:python3"` on Unix, `"command:python"` on Windows, `args = ["$app_root/mini_steam_provider.py"]`), and `public_commands = [{ name = "mini-steam", launcher = "mini-steam-provider" }]`!
   - Run `python3 build_package.py` so `demo/mini-steam-pkg/package/{vibe.toml,payload.tar.gz}` is committed and ready to pack/publish!
4. **Automated Python Verification (`demo/test_demo.py`):**
   - Exercises `snake.py --version` and `snake.py --self-test` for both `1.0.0` and `1.1.0`, rebuilds/verifies `payload.tar.gz` SHA-256 against `vibe.toml`, unpacks `payload.tar.gz` to a temp dir, and tests every `vibe-pkg-provider/1` RPC (`info`, `search`, `versions`, `resolve` by name & alias & version pin, `install` + executing installed `snake.py --self-test`, `uninstall`, and `not_found` error handling).

## Mandatory Gates Before `worker_done`
1. `python3 campaigns/repo-packages-and-providers-2026-12/demo/mini-steam-pkg/build_package.py`
2. `python3 campaigns/repo-packages-and-providers-2026-12/demo/test_demo.py` (100% PASS)
3. Verify `git status -s` shows ONLY files under `campaigns/repo-packages-and-providers-2026-12/demo/`.
4. Commit cleanly on `rpp/RPP-04` (`feat(demo): add playable Python Snake 1.0/1.1 and Mini-Steam provider package`), ZERO AI attribution, NO `git push`, and call `orca orchestration worker_done`.
