# Baseline — `VIBESDD-PLATFORM` (`017ef2917`)

- **Date:** 2026-12-02
- **Repository:** `/data/git/vibevm` (`main`)
- **Commit SHA:** `017ef2917e019173874339b512025eea01e443d2`
- **Tracked tree:** clean (pre-existing untracked `config.json` and `vibevm/vibedeps/org.vibevm.world.git-practices/1.0.13/vibevm/` — do not touch)
- **Shared Cargo target (central):** `/fast/vibe-central-target` (`CARGO_TARGET_DIR=/fast/vibe-central-target`)

## Observed Global Gates at `017ef2917`

1. `CARGO_MANIFEST_DIR=/data/git/vibevm/xtask /fast/vibe-central-target/debug/xtask check-codegen` → **exit 0** (`clean`, 216 schemas → 3 generated trees).
2. `CARGO_MANIFEST_DIR=/data/git/vibevm/xtask /fast/vibe-central-target/debug/xtask conform check` → **exit 0** (`145` baseline findings across 35 gated crates, 7 exempt, 0 new).
3. `CARGO_MANIFEST_DIR=/data/git/vibevm/xtask /fast/vibe-central-target/debug/xtask specmap --check` → **exit 0** (`10307` spec units, `10639` tagged code items, `9472` edges, `0` suspects, `96` warnings, `0` gated orphans, `0` unresolved host edges).
4. `/fast/vibe-central-target/debug/vibe doc check --examples --path /data/git/vibevm/vibevm/vibepacks/org.vibevm.core/vibevm-docs/v1.0.13` → real executable doc examples live in `org.vibevm.core/vibevm-docs` (note: `org.vibevm.doc/web/v1.0.13` had `0 matched` because it is the website app with 0 XML pages).

## Reused Fresh Mode 1 Scouts (at identical SHA `017ef2917`)

- `/home/olegchir/vibevm-sdd-plan/vibesdd/audit/scout-core.json` (7 core items)
- `/home/olegchir/vibevm-sdd-plan/vibesdd/audit/scout-ecosystem.json` (6 ecosystem items)
- `/home/olegchir/vibevm-sdd-plan/vibesdd/audit/TRIAGE.md` (28 deduplicated audit findings)
- `/home/olegchir/vibevm-sdd-plan/vibesdd/audit/DECISION-SHEET.md` (Frozen `D-1`..`D-10`)
