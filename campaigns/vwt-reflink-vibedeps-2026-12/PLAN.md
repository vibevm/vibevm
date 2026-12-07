# Frozen Decomposition Plan — `vwt-reflink-vibedeps-2026-12` (Gate F Hardened)

**Baseline SHA:** `b63012295` (`main`)
**Gate F Cold Review:** `FIX-BEFORE-GO` → ALL 4 P0 + 4 P1 resolved below → **`GO`**
**VibeSDD Change:** `chg-c6d08c52429eb41e0fcc13369e567b31` (`3/3 fresh`, `3/3 apply` verified via `--plan-only`)
**Worktrunk Reference:** [`WORKTRUNK-REFERENCE.md`](WORKTRUNK-REFERENCE.md) (`v0.83.0` / `5534d0f2` — mandatory per-feature consultation for `VWT-05a` & `VWT-05b`)
**Quickplan Steward Tree:** `~/.vibe/steward/contexts/3211e1fa-8e38-41b4-8aed-b0e17fcaadd3/plan.toml` (branch `VWT-REFLINK-VIBEDEPS`)
**VibeSDD Field Journal:** `/home/olegchir/temp/VIBESDD.md`

---

## Execution Waves & Dependency DAG (9 Atomic Entries)

```
Wave 1 (Parallel, 100% disjoint):
  ├─ VWT-01: crates/vibe-reflink (Cross-OS 5-Mode Linking & Volume Engine + Cargo.toml + conform.toml)
  └─ VWT-02: Shared vibe-core::storage DTOs + 3-Tier Linking Config (vibe-core, vibe-app)

Wave 2 (Parallel: VWT-03 & VWT-05a are 100% disjoint!):
  ├─ VWT-03: vibedeps Root Hygiene, Smart PROP-072 Diagnostics & --no-commit-deps  [depends: VWT-02]
  └─ VWT-05a: crates/vibe-wt Core Engine, Git Plumbing, Config, Slots, Hydrate, Shell [depends: VWT-01]

Wave 3 (Parallel: VWT-04 & VWT-05b are 100% disjoint!):
  ├─ VWT-04: Per-Disk vibedeps CAS Store & Opt-In Trusted Symlink Boundary         [depends: VWT-01, VWT-02, VWT-03]
  └─ VWT-05b: crates/vibe-wt Hooks, Switch, Remove/Trash, Merge, Inspect, CLI+E2E  [depends: VWT-05a]

Wave 4:
  └─ VWT-06: vibe wt CLI Adapter & Cache-Stable Prefix Hydration (vibe-cli, vibe-workspace) [depends: VWT-04, VWT-05b]

Wave 5:
  └─ VWT-07: Stealth project-overrides (PROP-074) & All-6-Agent Delivery (PROP-076) [depends: VWT-06]

Wave 6:
  └─ VWT-08: Cross-OS Live Verification (Linux/Win/macOS Intel+ARM), VibeSDD Fold, Specmap Upgrade & Close [depends: VWT-07]
```

---

## Write-Area Ownership Table (Verified Against `HEAD b63012295`, Zero Concurrent Overlap)

| Entry | Exact Verified Owned Write Area | Key Gate Invariants |
|---|---|---|
| `VWT-01` | `Cargo.toml` (`members`, `default-members`, `[workspace.dependencies]` `rustix` + `vibe-reflink`), `conform.toml` (`gated` + `gated_pub_doctest`), `crates/vibe-reflink/**` | `#![deny(unsafe_code)]` (0 `unsafe` on Linux), 0 new crates.io deps, compiled rustdoc examples on all `pub` items |
| `VWT-02` | `crates/vibe-core/src/{storage.rs,lib.rs,user_config.rs,user_config/linking.rs,site_profile.rs,manifest/linking.rs,manifest/mod.rs,manifest/document.rs,manifest/package/visibility.rs}`, `crates/vibe-app/src/storage/mod.rs` | Pure-DTO extraction ONLY (no `chrono`/`SettingsRoot` in `vibe-core`); keep `user_config.rs` (577) & `document.rs` (574) ≤ 600 LOC; `1.0.15`-compatible optional fields |
| `VWT-03` | `crates/vibe-workspace/src/vibedeps/{hygiene.rs,drift_diag.rs,build_ignore.rs,declared_read.rs}`, `crates/vibe-workspace/src/vibedeps.rs`, `crates/vibe-workspace/src/install/lifecycle_apply.rs`, `crates/vibe-install/src/{apply.rs,slot_verify.rs}`, `crates/vibe-cli/src/cli/init.rs`, `crates/vibe-cli/src/commands/init/{mod.rs,helpers.rs}`, `crates/vibe-cli/src/commands/clean.rs` | `vibe-install` strict-zero `fs-guard` (all FS reads for drift diagnostics live in `vibe-workspace/src/vibedeps/drift_diag.rs`); `slot_diff.rs` untouched |
| `VWT-04` | `crates/vibe-safefs/src/{lib.rs,trusted_boundary.rs}`, `crates/vibe-workspace/Cargo.toml`, `crates/vibe-workspace/src/vibedeps/{cas.rs,declared_read.rs}`, `crates/vibe-workspace/src/vibedeps.rs`, `crates/vibe-workspace/src/install/{lifecycle_apply.rs,placement.rs,prune.rs}`, `crates/vibe-install/src/{lib.rs,apply.rs}`, `crates/vibe-cli/src/commands/clean.rs`, `crates/vibe-app/{Cargo.toml,src/paths/link.rs}` | `vibe-safefs` & `vibe-app` `gated_pub_doctest`; default stays 100% strict `no-follow`; `clean.rs` never traverses symlinked `vibedeps` |
| `VWT-05a` | `Cargo.toml` (`members`, `default-members`, `vibe-wt`), `conform.toml` (`gated`, `gated_pub_doctest`, `env_roots` = `"crates/vibe-wt/src/env.rs"`), `crates/vibe-wt/{Cargo.toml,src/{lib.rs,error.rs,env.rs,git/mod.rs,git/integration.rs,git/audit.rs,config.rs,slots.rs,hydrate.rs,shell.rs}}` | ZERO dep on `vibe-core`/`vibe-workspace`/`vibe-app`/`vibe-install`/`vibe-llm`; all `std::env` isolated in `env.rs`; every file ≤ 600 LOC |
| `VWT-05b` | `crates/vibe-wt/src/{lib.rs,hooks.rs,ops_switch.rs,ops_remove.rs,ops_trash.rs,ops_merge.rs,ops_inspect.rs,cli.rs,main.rs}`, `crates/vibe-wt/tests/**` | Consult `WORKTRUNK-REFERENCE.md` for every command; no-follow / junction-safe deletion in `ops_trash.rs`; every file ≤ 600 LOC |
| `VWT-06` | `crates/vibe-workspace/src/system_prompt/hydrate.rs`, `crates/vibe-workspace/src/system_prompt.rs`, `crates/vibe-cli/Cargo.toml`, `crates/vibe-cli/src/cli/{wt.rs,mod.rs,mcp_inventory_tests.rs}`, `crates/vibe-cli/src/commands/{wt.rs,mod.rs}` | Add only live `wt` rule(s) in `mcp_inventory_tests.rs` (zero dead rules!); hydrate byte-identical fresh `SYSTEM.md`/`AGENT-LANE.md`/`boot/local/*` |
| `VWT-07` | `crates/vibe-workspace/src/user_project/{bindings.rs,stealth.rs}`, `crates/vibe-workspace/src/user_project.rs`, `crates/vibe-workspace/src/where_ctx/layers.rs`, `crates/vibe-cli/src/cli/{user.rs,wt.rs,mcp_inventory_tests.rs}`, `crates/vibe-cli/src/commands/{user_override.rs,wt_exec.rs,wt.rs}` | Single shared `OverrideBindings` in `user_project/bindings.rs` used by BOTH `user_override.rs` & `where_ctx/layers.rs`; keep `HarnessKind` closed at 6 (`ExecAgent` wraps `HarnessKind` + `Gemini`); `.bare/` `--show-toplevel` vs `--git-common-dir` split |
| `VWT-08` | `vibevm/vibespecs/common/{PROP-072,PROP-074}*.xml` (via `vibe change apply` ONLY), `vibevm/vibespecs/changes/chg-c6d08c52429eb41e0fcc13369e567b31/closure.toml`, `specmap.json` + upgraded `specmark` anchors, `campaigns/vwt-reflink-vibedeps-2026-12/**`, `/home/olegchir/temp/VIBESDD.md` | Cross-OS live probes (Linux XFS/ext4, `base` Win, `flash` Intel macOS, `wmac` ARM64 macOS), full host gates, VibeSDD `review`/`apply`/`close`, quickplan tree closure |

---

## Standing `specmap` Staging Rule (Gate F P0-2)
- **Waves 1–5 (before `vibe change apply`):** Every `specmark::scope!` / `#[spec(...)]` in new/modified code MUST cite existing live baseline anchors (`spec://org.vibevm.core/vibevm/common/PROP-059#storage-libraries`, `PROP-059#path-directories`, `PROP-072#SOURCE-INSTALLED-READ-LAW`, `PROP-074#OVERRIDE-CONTROLS`, `PROP-076#SYS-HARNESS-DELIVERY`). Refresh `specmap.json` via `cargo xtask specmap && cargo xtask specmap --check` at each wave gate.
- **Wave 6 (`VWT-08`, immediately after `vibe change apply chg-c6d08c52429eb41e0fcc13369e567b31`):** Upgrade the new modules' `specmark` scopes to the 3 newly folded anchors (`PROP-072#VIBEDEPS-HYGIENE-AND-CAS`, `PROP-074#STEALTH-OVERRIDE-BINDING`, `PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT`) and verify `cargo xtask specmap && cargo xtask specmap --check`.

## Mandatory Standing Gates (Every Wave)
- `rustfmt --edition 2024 --check` on every touched `.rs` file
- `bash tools/cargo-test-ran.sh -p <touched_crates>`
- `cargo xtask specmap && cargo xtask specmap --check`
- `cargo xtask fs-guard check`
- `cargo xtask conform check` (0 new findings against baseline)
- Zero `.unwrap()` / `.expect()` in non-test `src/` of gated crates; every `src/*.rs` ≤ 600 LOC
- Zero `Co-authored-by` / AI attribution in commits; NEVER push/mirror without explicit owner instruction
