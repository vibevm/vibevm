# Intent — `vwt-parity-polish-v2-2026-12` (`chg-6fb61dbacd4f94095e4fed7632432296`)

## Why
Campaign 1 (`vwt-reflink-vibedeps-2026-12`) shipped a cross-OS-verified `vibe-reflink` + standalone `vibe-wt` (`vwt`) + stealth `vibe wt exec` engine (~71% functional parity with `worktrunk v0.83.0`). Real-world usage at 100 GB+ monorepo scale, 1,500+ parallel AI-agent worktrees, ~1 TB/hour Rust build artifact churn, and concurrent IntelliJ IDEA / Orca / Windows sessions exposes two complementary needs:
1. Close Campaign 1's polish gaps (wire per-disk CAS + `--link-mode` into `vibe install`/`reinstall`, APFS directory `clonefile(2)`, per-slot partial-lock donor hydration, `vwt --help` doctest leak fix, unified `is_symlink_or_junction`) and all 5 dogfooded VibeSDD UX paper-cuts.
2. Achieve full Worktrunk parity **and surpass it** on rich PROP-060 CLI UX + deterministic `--plain` agent mode, consent-gated Shell RC installer & dynamic completions, sandboxed `minijinja` + fast tokens + `vwt eval`, structured detached `run-pipeline` hook runner, parallel non-CoW `COPY_POOL`, cross-OS native `ratatui` fuzzy-picker, 5-forge PR/MR & CI shortcuts including native **GitVerse** (`api.gitverse.ru`), 16,384-file-capped set-associative atomic caches + progressive TTY `list` + cache-only `statusline`, deleted-CWD recovery, atomic `step diff/rebase/squash/push/publish`, and IDE/Orca-safe journaled `promote`, same+cross-device `relocate`, deferred `--reap`, and opt-in identity-verified `--kill-holders`.

## Canonical Design & Plan
- Vision: `campaigns/vwt-parity-polish-v2-2026-12/VISION.md`
- Audit & Frozen Decisions: `campaigns/vwt-parity-polish-v2-2026-12/audit/DECISION-SHEET.md`
- Architecture Contract: `campaigns/vwt-parity-polish-v2-2026-12/CONTRACT.md`
- Execution Plan: `campaigns/vwt-parity-polish-v2-2026-12/PLAN.md`
