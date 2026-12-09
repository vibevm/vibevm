# Verification Report — Cycle A: `worktree-family-2026-12`

- **Campaign:** `worktree-family-2026-12` (Process Neon + VibeSDD; Cycle A of 3)
- **VibeSDD Change:** `chg-9976d776e8e7d69efdcfb867d18b72d6` (`vibevm/vibespecs/changes/chg-9976d776e8e7d69efdcfb867d18b72d6/`)
- **Authoritative Spec Anchor:** `spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-FAMILY` (`status="impl/done"`)
- **Date:** 2026-12-09
- **Candidate Binaries Verified:**
  - `target/debug/vibe`: `sha256:3294cf833534fbdde09ec6f70be423848b2ed3426da1ac053949a2fef999d24f`
  - `target/debug/vwt`: `sha256:809cfb6e89a39b40a40ef3729caccea89602c39c28d79ff39eabcb501c8474d0`
  - Live harness: `/home/olegchir/.local/bin/agy` (`1.5.27`)

## Landed Commit Chain (Local `main`, Unpushed)

| Wave | Entry | Commit | Scope |
|---|---|---|---|
| Wave 0 | `WTF-00` | `f1a85708f` | `PROP-074` `#WORKTREE-FAMILY` specification anchor (`spec/plan`) |
| Wave 1 | `WTF-01` | `ccd3fbc77` | `crates/vibe-wt`: `<git_common_dir>/vwt/family.json` + persistent `family.lock` (`File::try_lock` bounded backoff), `revision` + `prev_sha256` CAS, durable `PendingOp` create/remove reservations, strict UTF-8 admin-ID self-healing reconciliation, cycle-free `reparent` API |
| Wave 2 | `WTF-02a` | `a6ca9f94e` | `crates/vibe-wt` + host hydration handoff: `vwt switch --child [--no-stash]`, read-only 3-state dirty transfer (temp `GIT_INDEX_FILE` + `read-tree I` + no-follow `vibe-reflink` `Auto` working bytes, zero parent/stash mutation), `ProtectionManifest` before crate & host hydration, deferred `finalize_pending_child` / `mark_pending_child_partial` |
| Wave 3 | `WTF-02b` | `ca496399d` | `crates/vibe-wt`: agent-first single-line `vwt family` CLI (`pairs` with percent-encoded paths, `tsv`, JSON Lines, scalar `parent|children|siblings|root|lineage`, `reparent`), family-parent default `vwt merge` + `--target` + `expected_target_oid`, centralized non-leaf `remove`/`--reparent`/`--recursive`/`prune` guards |
| Wave 4 | `WTF-03` | `ac3f06847` | `crates/vibe-cli`: `+child` / `+wt --child` / `--no-stash` / `+no-stash` unified grammar, pure `--dry-run --json` (`parent_worktree`, `transfer_dirty`), protected host hydration + `finalize_pending_child`, family-parent + parent-edge `WorktreeLease` pinning & revalidation, inherited dirt preserved on plain `+remove` |
| Wave 5 | `WTF-04` | *(this closeout commit)* | `PROP-074` promotion to `impl/done`, `specmap.json`, campaign & VibeSDD closeout |

## Gate Matrix

| Gate | Command | Result |
|---|---|---|
| Wave 1 Store, Locking & Contention | `wtf_` unit (default + `--no-default-features`) + `wtf_family_store` (multi-process contention, crash recovery, reconciliation) | **PASS** (5 + 5 + 6/9 subprocess runs) |
| Wave 2 3-State Dirty Transfer & Protected Hydration | `wtf_dirty_transfer` + full `vibe-wt` (default + `--no-default-features`) + `cargo check -p vibe-cli --bin vibe` | **PASS** (7/7 transfer witnesses, all suites green) |
| Wave 3 Family CLI, Merge & Remove Guards | `wtf_family_cli` + full `vibe-wt` (436 default / 432 `--no-default-features`) + `mcp_inventory_worktree_help` | **PASS** (8/8 CLI witnesses, all suites green) |
| Wave 4 Unified `+child` & Family Leases | `mcp_inventory` (4/4) + `--bin vibe wtf_` (1/1) + `cli_wt_family` (6/6) + combined regression suites (23/23) + 3-way compile check | **PASS** |
| Candidate Binary Build | `cargo build --bin vibe --bin vwt` | **PASS** (`target/debug/vibe`, `target/debug/vwt`) |
| Candidate `vibe check` | `target/debug/vibe check` | **PASS** (`0 errors · 27 warnings · 17 info`) |
| `fs-guard` | `cargo xtask fs-guard check` | **PASS** (`372 calls across 256 entries; 0 stale`) |
| `conform` | `cargo xtask conform check` | **PASS** (`0 new`, `39 crates gated`) |
| `specmap` | `cargo xtask specmap` | **PASS** (`10600 spec units, 12222 tagged code items, 11103 edges, 0 suspects, 0 gated orphans, 0 unresolved host edges`) |
| Windows Cross-Check | `cargo check --target x86_64-pc-windows-gnu -p vibe-wt -p vibe-cli` | **PASS** (0 errors; zero new warnings in touched files) |

## Live E2E Observations (Candidate Binaries + Live `agy 1.5.27`)

1. **3-State `MM` Dirty Transfer + `vwt family | grep` + Linked Parent Default `vwt merge`:**
   - Created linked parent `feat-auth` (`wt1`) under `main` (`wt0`), created `MM` partially staged `partial.txt` (`HEAD=A`, `index=B`, `worktree=C`) + untracked `note.txt` in `feat-auth`, hashed `feat-auth`'s real Git index.
   - `target/debug/vwt switch -c auth-dirty --child` created `wt2` under `wt1`: verified `git show :partial.txt == B`, working `partial.txt == C`, `note.txt == untracked-note`, AND parent `feat-auth` real index SHA-256 unchanged!
   - `target/debug/vwt family` and `target/debug/vibe wt family` emitted byte-identical single-line `pairs` output matching `grep 'parent=wt1'`:
     ```text
     id=wt0 parent=- depth=0 slot=0 state=clean ahead=- locks=0 path=/tmp/wtf-e2e-pNEuj0/demo
     `- id=wt1 parent=wt0 depth=1 slot=1 state=dirty ahead=0 locks=0 path=/tmp/wtf-e2e-pNEuj0/demo.feat-auth
        `- id=wt2 parent=wt1 depth=2 slot=2 state=dirty ahead=0 locks=0 path=/tmp/wtf-e2e-pNEuj0/demo.auth-dirty
     ```
   - `target/debug/vwt switch -c auth-clean --child --no-stash` started clean (`partial.txt == A`), committed `clean.txt`, and `target/debug/vwt merge` (omitting target!) merged cleanly into linked parent **`feat-auth`** (NOT `main`!).
2. **Live `vibe agent agy +child +keep` against `/home/olegchir/.local/bin/agy` (`1.5.27`):**
   - Disposable opted-in repo with 359 KB `AGENT-LANE.md` (`FINAL_SENTINEL: WTF-CHILD-E2E-73194`) and uncommitted `wip.txt` in `main`.
   - `target/debug/vibe agent agy +child +keep --dry-run --json` emitted `"worktree_target":"create-child-auto","transfer_dirty":true,"parent_worktree":{"id":"wt0",...}` and created ZERO `family.json` / worktrees!
   - Live `target/debug/vibe agent agy +child +keep -- --print-timeout 60s -p='...'` created auto petname child `prevalent-gazelle` (`wt1`, `parent=wt0`), transferred `wip.txt`, delivered the 359 KB `AGENT-LANE.md` intact via `agy` hook carrier, received exact reply `WTF-CHILD-E2E-73194` with zero tool calls, and preserved the child worktree cleanly.

## Known Non-Blocking & Platform Notes
- Physical Windows runtime (`LockFileEx` contention, symlink privilege handling) and macOS case/normalization runtime tests remain unexecuted on this Linux host (Windows GNU cross-compilation passed cleanly).
- Pre-existing untouched diagnostics (`crates/vibe-cli/src/commands/init/mod.rs:569` Clippy, `crates/vibe-wt/src/ops_inspect/df.rs:3:11` Windows unused import, `crates/vibe-app/tests/corporate_{fresh_slots,platform_options}.rs` fmt) remain untouched outside campaign scope.
