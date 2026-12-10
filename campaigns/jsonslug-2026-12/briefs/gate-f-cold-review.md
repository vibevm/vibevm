##subagent-quiet-clause

# Mode 2 Gate F — Cold Entry Review for Cycle D1 (`jsonslug-2026-12`)

You are a **read-only** Gate F cold reviewer for Cycle D1 (`jsonslug-2026-12`) pinned at `3cf76c1b26a2f917bde280d48fcdbb0f012d774f`. Do NOT edit any product files, do NOT run `cargo build`/`cargo test`, and do NOT commit anything. Write your verdict (`PASS` or `REVISE` with numbered blockers) ONLY to:
`/data/git/vibevm/campaigns/jsonslug-2026-12/audit/raw/gate-f-review.md`

## Files to Read
1. `/data/git/vibevm/campaigns/jsonslug-2026-12/CONTRACT.md`
2. `/data/git/vibevm/campaigns/jsonslug-2026-12/PLAN.md`
3. `/data/git/vibevm/campaigns/jsonslug-2026-12/audit/TRIAGE.md`
4. `/data/git/vibevm/campaigns/jsonslug-2026-12/entries/JSL-01.md`
5. `/data/git/vibevm/campaigns/jsonslug-2026-12/entries/JSL-02.md`
6. `/data/git/vibevm/campaigns/jsonslug-2026-12/entries/JSL-03.md`
7. `/data/git/vibevm/campaigns/jsonslug-2026-12/entries/JSL-04.md`
8. `/data/git/vibevm/campaigns/jsonslug-2026-12/entries/JSL-05.md`
9. `/data/git/vibevm/campaigns/jsonslug-2026-12/entries/JSL-06.md`
10. Spot-check actual pinned workspace files at `3cf76c1b2`:
    - `Cargo.toml` (available workspace deps like `sha2`, `hmac`, `getrandom`, `hex`, `libc`, `windows-sys`, `tempfile`, `clap`, `serde`, `serde_json`, `thiserror`, `specmark`)
    - `conform.toml` and `specmap.toml` (exact entries needed when adding `"jsonslug"` to `rust.gated` + `ambient-env` sanctioned CLI root file!)
    - ALL occurrences of `DistributionComponentName` across `crates/` and `xtask/` to check whether `JSL-04` will fail `cargo check -p vibe-cli --bin vibe` due to exhaustive matches in `vibe-cli`!
    - Line counts of `vibe-wire/src/behaviour/release_manifest.rs` (565), `xtask/src/dist/release/tests.rs` (565), `vvm/install.rs` (561), `vvm/store.rs` (562).

## Gate F Audit Criteria
1. **Per-wave compilation completeness:** Especially verify `DistributionComponentName` exhaustive matches between `JSL-04` and `JSL-05`, and `crates/jsonslug` workspace dependency availability (`hmac`, `sha2`, `getrandom`, `libc`, `windows-sys`, etc.).
2. **Governance & conform accuracy:** Verify exact `conform.toml` sections (`rust.gated`, `gated_pub_doctest`, `ambient-env` sanctioned root file for `jsonslug` CLI!) so `JSL-01`..`JSL-03` pass `cargo xtask conform check` with `0 new` on the first try!
3. **Contract & Triage coverage:** Does every finding (`C1`–`C2`, `H1`–`H14`, `M1`–`M2`) have a concrete owner and executable witness?
4. **Line-budget realism & gate honesty:** Check all files near 560–598 lines and all `Check:` commands.

Give a crisp `Verdict: PASS` or `Verdict: REVISE` with exact numbered blockers (`file:line` cited).

Placement: this machine (local), the user named it.
