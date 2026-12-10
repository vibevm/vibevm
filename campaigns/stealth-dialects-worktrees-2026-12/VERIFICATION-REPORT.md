# Verification Report — `stealth-dialects-worktrees-2026-12`

**VibeSDD Change:** `chg-27ca394277bdda80496f9fd46b9d0fe2` (closed — `closure.toml` written)
**Spec Anchor:** `spec://org.vibevm.core/vibevm/common/PROP-074#STEALTH-DIALECTS-AND-WORKTREES` (`status="impl/done"`)
**Candidate Binary:** `/data/git/vibevm/target/debug/vibe`

## Integrated Commits on `main`
| Wave | Entry | Commit | Summary |
|---|---|---|---|
| Mode 2 | Spec + Contract + Plan | `8c327ec8f` | Mode 1 audit, frozen contract, entries, Gate F fixes, `PROP-074` anchor, change envelope |
| Wave 1 | `SDW-01` | `6084bdc89` | `SourceAnchor`, `ProcessMode`, bounded capture, stealth discovery, per-worktree mirrors, SafeFS `Pinned::lock`, dialect-aware redirect, protected `materialize`, serialized exclude & artifact cleanup |
| Wave 2 | `SDW-02` | `46b57a60e` | Target-anchored `vibe-requirements` (`DialectSourceRead`, `DialectPins`, `dialect_apply`, `process_status_selected`, historical target status) & `vibe-check` per-worktree `LoweredMirrorCheck` |
| Wave 3b | `SDW-04` | `00236855b` | Per-worktree atomic `STEALTH-BOOT-<checkout-key>.md`, donor-based `+child --dry-run` preview, protected `materialize-local` propagation, `HostHooks.on_removed` cleanup, read-only TUI stealth badge |
| Wave 3a | `SDW-03` | `08cc53c61` | 4 Process Modes + Isolated vs Overlay Stealth `vibe init` wizard & bilingual EN/RU `[F1]` help, brownfield Overlay adoption, `TargetPairArgs` & stealth discovery across SDD CLI commands |
| Wave 4 | Closure | *(this commit)* | `PROP-074` promoted to `impl/done`, `specmap.json` updated, `chg-27ca394277bdda80496f9fd46b9d0fe2` closed, live subagent matrix `S1..S6` verified |

## Automated Gates on Integrated `main`
- `cargo build --locked -p vibe-cli --bin vibe`: **PASS**
- `cargo check --locked --workspace --all-targets`: **PASS**
- `cargo check --locked --target x86_64-pc-windows-gnu -p vibe-cli --bin vibe -p vibe-wt`: **PASS**
- `cargo test --locked -p vibe-cli` integrated suites:
  - `cli_stealth_dialects`: **6/6 PASS**
  - `cli_wt_stealth_synergy`: **5/5 PASS**
  - `cli_stealth_override`: **4/4 PASS**
  - `cli_wt_agent`: **5/5 PASS**
  - `cli_wt_family`: **6/6 PASS**
  - `cli_dialect_mirror`: **6/6 PASS**
  - `cli_change_dialect`: **2/2 PASS**
  - `cli_change_pin_openspec`: **2/2 PASS**
  - `cli_change_apply_openspec`: **4/4 PASS**
  - `cli_change_close_openspec`: **2/2 PASS**
  - `cli_init` (UTF-8 env): **29/29 PASS**
  - `foundation_init`: **2/2 PASS**
- Per-wave unit suites verified: `vibe-core` manifest 672/672, `vibe-facts` scan 10/10 + dialect_tree 4/4, `vibe-workspace` 1118/1118 (1 ignored), `vibe-safefs` 183 unit + 74 doctests, `vibe-requirements` change 114/114 + process 16/16, `vibe-check` lowered_mirror 4/4, `vibe-wt` 459/459 (2 ignored), `vibe-cli` init unit 29/29 + dir_prober 4/4.
- `cargo xtask fs-guard check`: **PASS** (372 calls across 256 entries, 0 stale, 0 violations)
- `cargo xtask conform check`: **PASS** (0 new findings)
- `cargo xtask specmap` + `cargo xtask specmap --check`: **PASS** (2 units added, 22 edges added, 0 orphans, 0 unresolved)
- `target/debug/vibe check`: **PASS**
- `target/debug/vibe change close chg-27ca394277bdda80496f9fd46b9d0fe2` + `vibe change check`: **PASS**
- Physical line limit (`< 600` lines on every modified/created `.rs` file): **PASS** across all 4 waves (`launch.rs` reduced from 598 → 549).

## Live Blind Antigravity Subagent Behavioral Matrix (`S1..S6`)
Executed in an isolated temp lab (`/tmp/vibe-sdw-e2e`, cleaned after verification) against the freshly built `/data/git/vibevm/target/debug/vibe` binary. Each subagent received ONLY its source checkout path (or injected `STEALTH-BOOT-<key>.md` for `S6`) with zero hints about `<vibe_dir>` or canaries.

| Scenario | Mode & Variant | CLI & Git Isolation | Blind Antigravity Subagent Verdict |
|---|---|---|---|
| **S1** | `VibeSDD` Isolated Stealth × linked worktree | `git status = 0`, `vibe check = OK` | **PASS** — identified `VibeSDD`, found `CANARY_S1_VIBESDD_ISOLATED_4291`, located `s1-vibe/vibevm/vibespecs/` |
| **S2** | `VibeVM Classic` Isolated Stealth | `git status = 0`, `vibe check = OK` | **PASS** — identified `VibeVM Classic`, found `CANARY_S2_CLASSIC_7714`, refused creating `vibe.toml` in `s2-src` |
| **S3** | `OpenSpec` Isolated Stealth (Variant A, `anchor="project"`) | `dialect check = 0 errors`, `s3-src/openspec = NO`, `git status = 0`, `vibe check = OK` | **PASS** — identified `OpenSpec + VibeVM Extensions` / `Isolated`, found `CANARY_S3_OPENSPEC_ISOLATED_8831`, confirmed changes belong ONLY in `s3-vibe/openspec/changes/` |
| **S4-A** | `OpenSpec` Overlay Stealth (Variant B, `anchor="target"`) — Worktree A (`feat-a`) | Brownfield `config.yaml` preserved verbatim; `vibe change pin` + `apply` folded `add-audit` ONLY in `wt-a`; 3 isolated mirror dirs; `vibe check = OK` | **PASS** — identified `Overlay`, found `CANARY_S4_BRANCH_A_1101` + `CANARY_S4_AUDIT_FOLDED_A` (zero `B` leak), distinguished `s4-wt-a/openspec/changes/` vs `s4-vibe` |
| **S4-B** | `OpenSpec` Overlay Stealth (Variant B, `anchor="target"`) — Worktree B (`feat-b`) | `wt-b` unaffected by `wt-a` fold; independent mirror verified via `vibe check = OK` | **PASS** — identified `Overlay`, found ONLY `CANARY_S4_BRANCH_B_2202` (zero `A` leak), refused touching sibling worktrees or creating `openspec/` in `s4-vibe` |
| **S5-A** | `SpecKit` Isolated Stealth (Variant A, `anchor="project"`) | `vibe check = OK` | **PASS** — identified `SpecKit + VibeVM Extensions` / `Isolated`, found `CANARY_S5A_SPECKIT_ISOLATED_5501`, located `s5a-vibe/{specs,.specify}` |
| **S5-B** | `SpecKit` Overlay Stealth (Variant B, `anchor="target"`) | Brownfield `.specify/` + `specs/` preserved; `vibe check = OK` | **PASS** — identified `SpecKit + VibeVM Extensions` / `Overlay`, found `CANARY_S5B_SPECKIT_OVERLAY_6602` in constitution & FR-001, distinguished `s5b-src` vs `s5b-vibe` |
| **S6** | `vibe wt switch --child` + dirty OpenSpec + `materialize-local` propagation + `vibe agent` per-worktree `STEALTH-BOOT-<key>.md` + `vibe wt remove` | Dirty OpenSpec transferred; redirect propagated; `vibe agent` passed `--append-system-prompt-file .../STEALTH-BOOT-ddfbbdb7193b91fd.md --add-dir .../s4-vibe`; `vibe wt remove --force --force-delete` cleaned `exclude 2→1`, `boot 1→0`, `mirrors 2→1`, `MAIN_CHECK_AFTER_REMOVE=OK` | **PASS** — identified `Overlay Stealth`, read `CANARY_S4_MAIN_BASE` + transferred `CANARY_S6_DIRTY_CHILD_9909`, distinguished child `openspec/` vs `s4-vibe` |
