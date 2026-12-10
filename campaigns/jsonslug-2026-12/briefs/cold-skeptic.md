##subagent-quiet-clause

# Mode 1 Cold Skeptic — Adversarial Risk Audit for `jsonslug` (Cycle D1)

You are a **read-only** Process Neon Mode 1 cold skeptic for Cycle D1 (`jsonslug-2026-12`). Do NOT edit any product files, do NOT run `cargo build`/`cargo test`, and do NOT commit anything. Write your complete, severity-ranked adversarial audit report ONLY to:
`/data/git/vibevm/campaigns/jsonslug-2026-12/audit/raw/cold-skeptic.md`

## Files to Read (Pin Every Finding to Exact File:Line)
1. `/home/olegchir/.gemini/antigravity-cli/brain/a33b0468-3d65-43f9-8657-c62bbc69fc7d/jsonslug-vision.md`
2. `/data/git/vibevm/campaigns/jsonslug-2026-12/VISION.md`
3. `/data/git/vibevm/campaigns/jsonslug-2026-12/audit/SCOPE.md`
4. `Cargo.toml`, `conform.toml`, `xtask/src/fs_guard.rs`
5. `crates/vibe-cli/src/commands/tg_daemon_proc.rs`
6. `crates/vibe-registry/src/spot/daemon/` (read protocol/client/server security checks)
7. `crates/vibe-cli/src/commands/vvm/{builder.rs,env_shim.rs,provenance.rs,store_names.rs}`
8. `crates/vibe-bootstrap/tests/validation.rs` and `crates/vibe-wire/src/behaviour/release_manifest.rs`

## Adversarial Threat & Failure-Mode Checklist
Hunt aggressively for concrete hazards and rank them `CRITICAL` / `HIGH` / `MEDIUM`:
1. **Multi-Agent Leader Election & Daemon Security Hazards:**
   - 20 processes cold-starting simultaneously (library callers inside `vibe` + CLI `jsonslug` callers): spawn storms, lock-order deadlocks (`spawn.lock` vs `daemon.lock`), stale `daemon.json` after `kill -9`, PID reuse if stopping by PID, unauthenticated local user connecting to loopback TCP if `daemon.json` permissions are too wide (`0644` / Windows default ACL), symlink attacks on `runtime_dir` / `daemon.json` / `.db` / shadow `.json`!
   - Version mismatch: what if an older `jsonslug` daemon is running from last week while a newer `vibe`/`jsonslug` binary connects? Protocol handshake & graceful upgrade/restart semantics!
2. **SQLite WAL, Cross-OS Handles & Mixed Direct+Daemon Access:**
   - What happens when Process A uses the daemon (WAL) and Process B runs `--direct` (`DirectMode`) against the **same `.db` file** simultaneously? Does SQLite WAL handle mixed daemon + direct access safely, AND what about the shadow `.json` projection race between daemon debounce and direct post-commit flush?
   - Windows file-handle retention: daemon holds `family.db` open when `vwt remove` or user tries to delete a repo/directory; how do idle-DB close, `evict_db`, and WAL checkpoint (`TRUNCATE`) behave on Windows?
   - Non-WAL filesystems (NFS/SMB/FUSE): WAL `-shm` failure handling and `DELETE` fallback.
3. **`jaq` & `FTS5` Denial-of-Service / Correctness Hazards:**
   - Infinite `jaq` generators (`while(true; .+1)`, `repeat(1)`), exponential output bombs, deep recursion crashing stack inside the shared per-user daemon (killing the daemon for ALL other agents!). How must `jsonslug` isolate/bound `jaq` execution (step budget, output byte cap, panic catch / worker thread)?
   - `jaq` floating-point vs integer precision & JSON key ordering; SQLite `JSONB` vs `serde_json` edge cases (big `u64` > `i64::MAX`, `-0.0`, NaN, NUL bytes in strings, path injection in `json_extract`!).
   - `FTS5` query syntax errors from arbitrary branch/path names (`feat/a-b`, `foo:bar`, `a*b`, `NOT`, `OR`).
4. **Shadow JSON Projection Hazards:**
   - External agent reads `family.json` while a projection is being written (must be atomic `tmp -> rename` in same dir, never `fs::write` truncating in place!).
   - Out-of-order shadow flush overwriting revision 50 with revision 49.
   - User or buggy agent manually editing `family.json` — does `jsonslug` silently clobber it, warn, or detect mismatch? And what if `shadow_json_path` is a symlink pointing outside the DB directory?
5. **Workspace Governance, Packaging & Cross-Compilation Hazards:**
   - `conform.toml` (`unsafe-gate`, `ambient-env`, `no-unwrap-in-domain`, `max_file_lines = 600`), `xtask/src/fs_guard.rs` (remember `crates/jsonslug` has zero `vibe-*` deps so it CANNOT depend on `vibe-safefs` — how does `fs-guard` handle a standalone non-`vibe` crate?!), `specmap` ratchet gate!
   - `vibe-wire` generated manifest vs source schema: editing generated files violates "Edit sources, not materializations"!
   - `rusqlite` `bundled` + `x86_64-pc-windows-gnu` cross-compile flags (`CC_x86_64_pc_windows_gnu`, `AR_x86_64_pc_windows_gnu`, `libsqlite3-sys` linking).

For each finding, include: severity, exact citation, concrete failure scenario, required contract invariant, and required Mode 3 acceptance witness.

Placement: this machine (local), the user named it.
