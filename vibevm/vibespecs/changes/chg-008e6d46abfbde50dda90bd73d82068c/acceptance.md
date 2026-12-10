# Acceptance

1. `vibe-core` parity tests pass for `[project]` and `[package]` (`process`, `kind`, `epoch`, `format`, `spec_format`, `materialization`, `license`, `description`, `title`, `homepage`, `keywords`) and `vibe init` accepts `--format`, `--spec-format`, `--materialization`, `--license`, `--description` on both roles.
2. `output::prompts::help` and `help_custom` unit tests prove plain `?` inserts into free-text and custom-row buffers without triggering help while `F1` / `Alt+?` toggle help without mutating input; `commands::init::help` unit tests prove all 19 `InitField` entries have non-empty EN/RU labels and articles.
3. `vibe-workspace::user_project::location` unit tests prove embedded slot resolution, `location.toml` external resolution, and refusal of ambiguous (`vibe.toml` + `location.toml`), chained (`location.toml` → `location.toml`), relative, and `..` pointers.
4. `cli_stealth_override` integration tests prove:
   - `vibe user override init --stealth --source-dir <repo> --vibe-dir <ext>` stores `location.toml` in the slot, `vibe.toml` in `<ext>`, keeps `<repo>` clean, and `materialize-local` writes redirects pointing to `<ext>/vibevm/vibespecs/boot/SYSTEM.md`;
   - `vibe init --stealth --source-dir <repo> --vibe-dir <ext>` creates a full `[project]` at `<ext>` and binds `<repo>`;
   - `vibe agent <launcher> --source-dir <repo> --dry-run --json` auto-resolves the external stealth `location.toml` (`source_kind == "stealth-override"`), and adding `--vibe-dir <other>` overrides it explicitly (`source_kind == "explicit-vibe-dir"`).
5. `cargo build --locked --bin vibe`, `cargo xtask specmap`, `target/debug/vibe check`, `cargo xtask fs-guard check` (`0 stale`), and `cargo xtask conform check` (`0 new`) all pass cleanly.
