# Mode 1 Baseline — `sdd-vibe-do-2026-12`

- **Repository:** `/data/git/vibevm`
- **Branch / HEAD:** `main` @ `23cc5e649d8cb984c26f38eeecdb392bac09e54b`
- **Open VibeSDD Changes at Baseline:** `0` (`vibe change list` clean)
- **System & Target Binary:** `vibe 1.0.16` (`/data/git/vibevm/target/debug/vibe`, imported as `tag:1.0.16#14`)
- **Enrolled Host SDD Packages (`vibe.toml`):**
  - `flow:org.vibevm.sdd/bounded = "=1.0.16"`
  - `flow:org.vibevm.sdd/vibesdd = "=1.0.16"`
  - `flow:org.vibevm.sdd/quickplan = "=1.0.16"` (`link = "static-transitive"`)
- **Observed Baseline Gates (from commit `23cc5e649d8cb984c26f38eeecdb392bac09e54b` verification):**
  - All 55 `v1.0.16` packages in `vibevm/vibepacks/` pass `vibe check` and `vibe_publish::compat::inventory`.
  - `cargo xtask specmap --check`, `cargo xtask fs-guard check` (0 stale, 0 violations), `cargo xtask conform check` (0 new findings), and `xtask` 372-test suite green at `23cc5e649d`.
  - Unverified in this Mode 1 start turn: new `vibe-*` / `*-do` / `*-do-group` / `vibe change fold` / `vibe specmap --check --with-change` tests (not yet authored).
