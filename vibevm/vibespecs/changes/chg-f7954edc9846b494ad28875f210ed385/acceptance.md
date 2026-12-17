# Acceptance: `vwt-git-client-2026-12`

- Every wave (Waves 1–6) passes Cold Gate F, parallel builder implementation, independent diff review, `cargo fmt --check`, `bash tools/cargo-test-ran.sh`, `fs-guard`, `vibe --offline specmap --check`, `conform` (0 new findings), and `< 600` physical lines per touched Rust file.
- All dangerous-operation matrices from `BRIEF-GIT-CLIENT.md` §9 pass against real Git (8 hunk/line edge cases, 7 family invariants + `vwt undo` for history rewrites, interactive rebase conflict/edit/cold crash recovery, sibling `wtN` protection, 50k-commit Log pagination with zero I/O in `draw()`, and local bare-remote network fault recovery).
- Every wave delivers live `tmux` captures (`.ansi`, `.cmd`, `.note`) accepted by `vibevm-designer`, including EN + RU Commit captures, `MM` warning capture, and paired CLI `dry-run` + execute + `vwt undo` captures for history operations.
- Site and documentation are not rebuilt (`vibe doc build-site` never invoked).
