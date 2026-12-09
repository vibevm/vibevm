# Mode 1 Baseline — `agy-prefix-2026-12`

- **Revision:** `dfeac84f70d6e83aaa0257780a16f05a0b984b5d` (`main`, unpushed, clean tracked tree)
- **Date:** 2026-12-09
- **Host:** Linux (`x86_64`), `/data/git/vibevm`

## Observed Gates at Baseline

| Gate / Probe | Command | Result | Status |
|---|---|---|---|
| Installed `agy` version | `agy --version` | `1.5.27` (`/home/olegchir/.local/bin/agy`) | `observed` |
| `agy` CLI flags | `agy --help` | Has `--add-dir`, `--agent`, `--settings`, `--dangerously-skip-permissions`, `--mode`, `--sandbox`, `-i`/`--prompt-interactive`, `-p`/`--print`; NO system-prompt flag | `observed` |
| `vibe check` | `/data/git/vibevm/target/debug/vibe check` | Exit 0: `0 errors · 27 warnings · 17 info` | `observed` |
| `vibe-core` system_prompt unit suite | `cargo test -p vibe-core --lib system_prompt` | Exit 0: `19 passed; 0 failed; 0 ignored` | `observed` |
| `vibe-workspace` harness unit suite | `cargo test -p vibe-workspace --lib system_prompt::harness` | Exit 0: `22 passed; 0 failed; 0 ignored` | `observed` |
| `vibe-cli` `wt exec` integration suite | `cargo test -p vibe-cli --test cli_wt_exec` | Exit 0: `6 passed; 0 failed; 0 ignored` | `observed` |
| Offline `agy` agent discovery via `--add-dir` | `agy --add-dir <tmp>/carrier agents` | Discovers custom agent from `<carrier>/.agents/agents/*.md` without touching repo | `observed` |
| Authenticated live `agy` LLM turn (`SessionStart` / `--agent` 310 KB delivery & 4× tariff) | `agy -p="..."` from non-proxy bash subprocess | `Eligibility check failed: Your current account is not eligible for Antigravity, because it is not currently available in your location` | `unverified` (requires owner's authenticated `agy` terminal) |
| Full workspace `self-check.sh` | `bash tools/self-check.sh` | Not run during Mode 1 baseline (reserved for Mode 3 closeout; prior clean gates recorded at `dfeac84f7`) | `unverified` |
