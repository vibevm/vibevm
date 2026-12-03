# Baseline Snapshot — `/data/git/vibevm`

- **Recorded:** 2026-12-03
- **Canonical Repository:** `/data/git/vibevm`
- **Baseline Commit SHA:** `04a7a88ee48c460d3547cbfea075ed0f06b4e653` (`chore(specmap): regenerate specmap.json after vibesdd-platform campaign`)
- **Workspace Version:** `1.0.14` (root `vibe.toml` still declares `version = "1.0.13"` and `^1.0.13` package deps; `org.vibevm.world/vibesdd` exists at `v1.0.14` and is NOT yet required by root `vibe.toml`)
- **Tracked Git Status:** Clean (`M` = 0; only 2 protected pre-existing untracked items: `config.json`, `vibevm/vibedeps/org.vibevm.world.git-practices/1.0.13/vibevm/`)
- **Build / Target Layout:** Central build target `/fast/vibe-central-target` (warm on `1.0.14`); use `CARGO_BUILD_JOBS=6 CARGO_INCREMENTAL=0`; zero-test wrapper: `bash tools/cargo-test-ran.sh`. Note: `vibesdd_lesson` / `trial_vibesdd` / `vibe doc check --examples` require `TERM=xterm-256color` (default `TERM=dumb` emits ASCII glyphs instead of UTF-8 goldens).

## Observed Global Gate Results at `04a7a88ee48c460d3547cbfea075ed0f06b4e653`

| Gate | Command | Exit | Exact Observed Denominators / Output |
|---|---|---|---|
| **Specmap check** | `CARGO_MANIFEST_DIR=/data/git/vibevm/xtask cargo run --manifest-path xtask/Cargo.toml -- specmap --check` | `0` | `clean (10497 spec units, 11238 tagged code items, 10164 edges, 0 suspects, 118 warnings)`; ratchet gate `0 gated orphan(s), 0 dispositioned (6 crate(s) exempt)`; resolve gate `0 unresolved host edge(s), 114 non-host edge(s)` |
| **Codegen check** | `cargo run --manifest-path xtask/Cargo.toml -- check-codegen` | `0` | `clean` (2 submodules under `core-ai-native-specmap/src/generated`) |
| **Conform check** | `cargo run --manifest-path xtask/Cargo.toml -- conform check` | `0` | `146 finding(s) in scope <workspace> (ambient-env: 31, no-unwrap-in-domain: 33, unsafe-gate: 82), 0 frozen in baseline, 0 new; 35 crate(s) gated, 7 exempt` |
| **Vibe check** | `/fast/vibe-central-target/debug/vibe check --path /data/git/vibevm` | `0` | `46 findings: 0 errors · 29 warnings · 17 info` |
| **VibeSDD integration suite** | `TERM=xterm-256color bash tools/cargo-test-ran.sh -p vibe-cli --test vibesdd_lesson --test trial_vibesdd --test vibesdd_eval_corpus --test vibesdd_eval_collector` | `0` | `14 test(s) passed` (`vibesdd_lesson`: 1/1, `trial_vibesdd`: 9/9 covering all 10 trials, `vibesdd_eval_corpus`: 1/1, `vibesdd_eval_collector`: 3/3) |
| **Offline eval grader** | `python3 fixtures/vibesdd-evals/check.py` | `0` | `denominator: 12`, all `12 / 12` cases (`EVAL-01`..`EVAL-12`) `"outcome":"pass"` |

## Pre-Existing Structural Facts Relevant to Wave 1 (`vibevm` itself)
- Root `vibe.toml` is on `version = "1.0.13"` with `spec_format = "xml"`, while `Cargo.toml` workspace is `1.0.14` and `org.vibevm.world/vibesdd` is `v1.0.14`.
- `xtask conform check` enforces `no-unwrap-in-domain`, `ambient-env`, `unsafe-gate`, and file/size/lint conventions across 35 gated crates.
- Mirrored root instruction files `CLAUDE.md`, `AGENTS.md`, `GEMINI.md` must stay byte-identical outside/inside `<vibevm>` markers (`vibe install` regenerates the `<vibevm>` block).
- `vibedeps/` is generated materialization — never hand-edited; canonical package sources live in `vibevm/vibepacks/`.
