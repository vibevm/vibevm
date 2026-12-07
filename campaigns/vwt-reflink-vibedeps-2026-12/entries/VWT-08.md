# Entry `VWT-08` — Cross-Platform Live Verification, VibeSDD Fold, Specmap Upgrade & Closure

- **Milestone:** M5 (Verification, Fold & Closure) · **Wave:** 6 · **Depends on:** `VWT-07`
- **VibeSDD Change:** `chg-c6d08c52429eb41e0fcc13369e567b31`
- **Owned Write Area:**
  - `vibevm/vibespecs/common/{PROP-072-boot-observability.xml, PROP-074-user-project.xml}` (ONLY via `vibe change apply chg-c6d08c52429eb41e0fcc13369e567b31`!)
  - `vibevm/vibespecs/changes/chg-c6d08c52429eb41e0fcc13369e567b31/closure.toml` (via `vibe change close`)
  - `specmap.json` + upgraded `specmark` anchors in new modules (Gate F P0-2: upgrade to newly folded `PROP-072#VIBEDEPS-HYGIENE-AND-CAS`, `PROP-074#STEALTH-OVERRIDE-BINDING`, `PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT` immediately after `vibe change apply`!)
  - `campaigns/vwt-reflink-vibedeps-2026-12/VERIFICATION-REPORT.md`
  - `/home/olegchir/temp/VIBESDD.md` (final complete VibeSDD dogfood review!)

## Exact Verification Matrix (Zero Skips)
1. **Local Linux (`x86_64`):**
   - `/data` (XFS `reflink=1`): live `vibe-reflink` CoW extent sharing + mutation isolation probe (`XFS_COW_OK`).
   - `/data` -> `/fast` (distinct XFS `st_dev`): live cross-volume `EXDEV` fallback + multi-disk `storage.toml` auto-selection (`CROSS_VOL_OK`).
   - `/home/olegchir` (`ext4`): live `EOPNOTSUPP` copy fallback (`auto`) & strict `ReflinkUnsupported` (`reflink`) (`EXT4_FALLBACK_OK`).
   - Full `vibedeps` bug-report reproducer + opt-in `symlink` mode + stealth `.bare/` + all-6-agent `exec --dry-run` + `vwt` full E2E (`LINUX_E2E_OK`).
2. **Windows (`ssh base`, NT 10.0.26300 `x86_64`):**
   - Build & run `vibe-reflink` + `vibe-wt` (`vwt.exe`) tests live on `base`: unprivileged NTFS directory junction (`LinkMode::Symlink`), NTFS `auto` -> `copy` fallback, `hardlink`, ReFS codepath compile/check, `vwt init`/`switch`/`list`/`remove` (lock-safe trash + `core.longpaths=true`), PowerShell `vwt shell-init pwsh` (`WINDOWS_LIVE_PROBE_OK`).
3. **macOS Intel (`ssh flash`, macOS 15.7.7 `x86_64`, APFS):**
   - Build & run `vibe-reflink` + `vibe-wt` tests live: APFS `clonefile(2)` file & dir CoW clone + mutation isolation + `vwt` E2E (`MACOS_INTEL_LIVE_PROBE_OK`).
4. **macOS ARM64 (`ssh wmac`, macOS 27.2.1 `arm64`, APFS):**
   - Build & run `vibe-reflink` + `vibe-wt` tests live: ARM64 APFS `clonefile(2)` + `vwt` E2E (`MACOS_ARM64_LIVE_PROBE_OK`).
5. **VibeSDD Fold, Specmap Upgrade & Closure (`vibesdd-review-fold`):**
   - `vibe change check chg-c6d08c52429eb41e0fcc13369e567b31`
   - `vibe change review chg-c6d08c52429eb41e0fcc13369e567b31 --against HEAD`
   - `vibe change apply --plan-only chg-c6d08c52429eb41e0fcc13369e567b31`
   - `vibe change apply chg-c6d08c52429eb41e0fcc13369e567b31`
   - Upgrade `specmark::scope!` / `#[spec(...)]` in the new modules to the 3 newly folded anchors and run `cargo xtask specmap && cargo xtask specmap --check`!
   - `vibe change close chg-c6d08c52429eb41e0fcc13369e567b31`
   - Log every fold/review/close observation in `/home/olegchir/temp/VIBESDD.md`!
6. **Full Host Repository Gates:**
   - `rustfmt --edition 2024 --check`
   - `bash tools/cargo-test-ran.sh -p vibe-reflink -p vibe-wt -p vibe-core -p vibe-safefs -p vibe-workspace -p vibe-install -p vibe-app -p vibe-cli`
   - `cargo xtask specmap --check`
   - `cargo xtask fs-guard check`
   - `cargo xtask conform check` (0 new findings)
7. **Quickplan Tree Closure:** Mark all `VWT-01`..`VWT-08`, `VWT-M1`..`VWT-M5`, and `VWT-REFLINK-VIBEDEPS` as `accepted` in `~/.vibe/steward/contexts/3211e1fa-8e38-41b4-8aed-b0e17fcaadd3/plan.toml` and regenerate `GOAL.md`, `GOAL-CLAUDE.txt`, and plan-tree HTML!
8. **Zero `git push` / `cargo xtask mirror`** unless explicitly requested by owner.
