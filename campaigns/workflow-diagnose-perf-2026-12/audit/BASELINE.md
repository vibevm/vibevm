# Baseline — `workflow-diagnose-perf-2026-12`

- **Revision:** `399df2babfabc586bfb1070aa972a7d6d78b81a6` (`main`, tag `v1.0.15`)
- **Date:** 2026-12-07
- **Active binary:** `vibe 1.0.15` (`tag:1.0.15#10`)

## Observed Gates & Timings (`observed`)

| Check / Measurement | Command | Result | Revision |
|---|---|---|---|
| `vibe-workflow` test suite | `cargo test -p vibe-workflow` | PASS (all unit + integration + 55 doctests) | `399df2bab` |
| `diagnose` on `/data/git/vibevm` (with 240 stale `.claude/worktrees/`, 1,942,839 files, 6,589 extra `vibe.toml`) | `vibe workflow diagnose --path .` | **>90s** (cancelled at 90s while still walking/scanning) | `399df2bab` |
| `diagnose` on clean `~/git/system-vibevm` (no `.claude/worktrees`, 11,390 regular files, 90 domains: 32 `vibe.toml` [9 `[project]`, 23 `[package]`], 58 other manifests/markers) | `time vibe workflow diagnose --path ~/git/system-vibevm --json` | **4.161s** wall (`1.184s` user, `1.162s` sys); `domains: 90`, `mixed: true`, root `.` = `L6` | `399df2bab` |
| `diagnose` on `/fast/git/sbt/vcode-marketplace` (8 domains) | `time vibe workflow diagnose --path /fast/git/sbt/vcode-marketplace --json` | **0.220s** wall (`0.120s` user, `0.104s` sys); `domains: 8`, root `.` = `L5` | `399df2bab` |
| Micro-benchmark: `revision()` across 9 `[project]` domains on `~/git/system-vibevm` | 2× (`git status` + `ls-files` + `rev-parse`) per domain | **54 git spawns, ~518.7 ms** (`120.6 ms/call` at `.`, `16.2–18.9 ms/call` per subdir) | `399df2bab` |
| Micro-benchmark: `git cat-file blob` vs `--batch` (200 blobs) | 200× `git cat-file blob` vs 1× `git cat-file --batch` | **366.8 ms (1.83 ms/call)** vs **14.6 ms** (25× faster; in-process SHA-1/256 ≈ <5 ms, 0 forks) | `399df2bab` |
| Full repo gate `bash tools/self-check.sh` | — | **unverified** in Mode 1 (reserved for Mode 3 closure) | `399df2bab` |

## File-Length Budgets (`conform.toml` `max_file_lines = 600`, `observed`)

| File | Current Lines | Headroom |
|---|---:|---:|
| `crates/vibe-workflow/src/diagnose.rs` | 599 | **1** (must split submodule before adding code) |
| `crates/vibe-workflow/src/diagnose/evidence.rs` | 530 | 70 |
| `crates/vibe-workflow/src/diagnose/import.rs` | 41 | 559 |
| `crates/vibe-workflow/src/slop/mod.rs` | 262 | 338 |
| `crates/vibe-workflow/src/slop/spec_smells.rs` | 434 | 166 |
| `crates/vibe-workflow/src/slop/code_signals.rs` | 200 | 400 |
| `crates/vibe-workflow/src/slop/test_signals.rs` | 279 | 321 |
| `crates/vibe-workflow/src/accelerator/mod.rs` | 84 | 516 |
| `crates/vibe-workflow/src/accelerator/ai_native.rs` | 222 | 378 |
| `crates/vibe-workflow/src/accelerator/intake.rs` | 145 | 455 |
| `crates/vibe-workflow/src/tracks/adopt.rs` | 442 | 158 |
| `crates/vibe-workflow/src/tracks/import_dialect.rs` | 506 | 94 |
