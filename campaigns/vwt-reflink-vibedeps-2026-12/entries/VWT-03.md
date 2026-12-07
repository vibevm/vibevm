# Entry `VWT-03` — `vibedeps` Root Hygiene Dotfiles, Smart `PROP-072` Diagnostics & `--no-commit-deps`

- **Milestone:** M2 (`vibedeps` Hygiene & Diagnostics) · **Wave:** 2 · **Depends on:** `VWT-02`
- **Live `specmark` Anchor (Waves 1–5):** `spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-INSTALLED-READ-LAW`
- **Owned Write Area (Verified Against `HEAD b63012295`):**
  - `crates/vibe-workspace/src/vibedeps/hygiene.rs` (new)
  - `crates/vibe-workspace/src/vibedeps/drift_diag.rs` (new — hosts ALL filesystem reads for whitespace/EOL drift heuristics so `vibe-install` keeps 0 raw `std::fs`!)
  - `crates/vibe-workspace/src/vibedeps/{build_ignore.rs, declared_read.rs}`
  - `crates/vibe-workspace/src/vibedeps.rs` (currently 500 LOC — keep ≤ 600 LOC!)
  - `crates/vibe-workspace/src/install/lifecycle_apply.rs`
  - `crates/vibe-install/src/{apply.rs, slot_verify.rs}` (**strict-zero `fs-guard`** — 0 raw `std::fs` calls! `apply.rs` is 567 LOC — keep ≤ 600 LOC!)
  - `crates/vibe-cli/src/cli/init.rs`
  - `crates/vibe-cli/src/commands/init/{mod.rs, helpers.rs}`
  - `crates/vibe-cli/src/commands/clean.rs` (preserve committed root hygiene dotfiles)

## Exact Scope & API Contract
1. **Deterministic Root Hygiene Dotfiles (`vibedeps/hygiene.rs`):**
   - `ensure_vibedeps_hygiene(vibedeps_root: &Path) -> Result<HygieneReport, ...>` writes/verifies exactly three managed dotfiles at `vibevm/vibedeps/` root (**NEVER inside version slots**):
     - `.gitattributes`:
       ```
       # Managed by VibeVM — preserve exact materialized slot bytes for PROP-072 SHA-256 verification.
       * -text
       ```
     - `.editorconfig`:
       ```ini
       # Managed by VibeVM — prevent editors/formatters from altering PROP-072 materialized bytes.
       [*]
       trim_trailing_whitespace = false
       insert_final_newline = false
       ```
     - `.gitignore`: preserves existing `build_ignore.rs` rules (`**/target/`, `**/node_modules/`).
   - Wired cleanly into `vibe install` (called through `vibe-workspace` so `vibe-install` keeps 0 raw `std::fs` calls!).
   - `crates/vibe-cli/src/commands/clean.rs`: when `vibedeps/` is committed (default, not gitignored), preserves the 3 managed root hygiene dotfiles while removing materialized slots.
2. **Smart `PROP-072` Digest Mismatch Diagnostics (`vibedeps/drift_diag.rs` + `declared_read.rs` + `vibe-install/src/slot_verify.rs`):**
   - Put all diagnostic logic & byte checks in `crates/vibe-workspace/src/vibedeps/drift_diag.rs` (pure helper `diagnose_digest_drift(rel_path: &str, actual_bytes: &[u8], expected_sha256: &str) -> Option<DriftDiagnosis>` + formatting helper).
   - Called by BOTH `vibe-workspace/src/vibedeps/declared_read.rs` AND `vibe-install/src/slot_verify.rs` (passing already-read bytes so `vibe-install` has ZERO raw `std::fs`!).
   - Always includes the exact failing relative path inside the slot.
   - Heuristics tested against `expected_sha256`:
     - `actual + "\n"`, `actual + "\r\n"`, strip single trailing `\n` / `\r\n`, `CRLF -> LF`, `LF -> CRLF`, strip trailing spaces/tabs per line.
   - When matched, emits clear root cause (*"trailing newline stripped — likely `pre-commit` (`end-of-file-fixer` / `trailing-whitespace`) or an auto-formatter"* or *"CRLF/LF line-ending conversion — likely `git config core.autocrlf`"*) + exact fix: `run 'vibe reinstall'` and `add 'exclude: ^vibevm/vibedeps/' to .pre-commit-config.yaml`.
3. **Opt-In Gitignored `vibedeps/` (`vibe init --no-commit-deps` & `[install] gitignore_deps = true`):**
   - Default remains committed `vibedeps/` (`PROP-009`).
   - Passing `--no-commit-deps` to `vibe init` sets `[install] gitignore_deps = true` in `vibe.toml` and idempotently appends `/vibevm/vibedeps/` to project `.gitignore`.
4. **Discipline:** Do NOT touch `slot_diff.rs` (already 603 LOC). Keep every touched file ≤ 600 LOC, 0 `.unwrap()`/`.expect()` in non-test `src/`, `vibe-install` strict-zero `fs-guard`.

## Verification (Fail-Before / Pass-After)
- `rustfmt --edition 2024 --check` on all touched files
- `bash tools/cargo-test-ran.sh -p vibe-workspace -p vibe-install -p vibe-cli` (including full bug-report reproducer test: strip `\n\n` -> `\n` and LF -> CRLF in a materialized slot -> verify smart diagnostic names exact file, root cause, `vibe reinstall`, and `.pre-commit-config.yaml`!)
- `cargo xtask specmap && cargo xtask specmap --check && cargo xtask fs-guard check && cargo xtask conform check` (0 new findings)
