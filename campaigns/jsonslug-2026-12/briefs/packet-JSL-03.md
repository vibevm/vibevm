##subagent-quiet-clause

# Mode 3 Execution Packet — `JSL-03` (Cross-OS Detached Single-Leader Multiplexing Daemon, Bidirectional Auth IPC, `DirectMode` & `jsonslug` CLI Binary)

You are executing **Wave 3 (`JSL-03`)** of Cycle D1 (`jsonslug-2026-12`) on branch `jsl/JSL-03` rooted at `9bd49a3818a9ac6b7e8ccd078d43c45b1bd03e72`.

## Required Reading (Read Only What Is Listed)
1. `/data/git/vibevm/campaigns/jsonslug-2026-12/CONTRACT.md` (Sections 4 and 6)
2. `/data/git/vibevm/campaigns/jsonslug-2026-12/entries/JSL-03.md`
3. `conform.toml` (`env_roots` section)
4. Existing `crates/jsonslug/Cargo.toml` and `crates/jsonslug/src/{lib.rs,error.rs,platform/**,eval/{mod.rs,worker.rs},projection/mod.rs,store/mod.rs}`
5. Read-only pattern reference ONLY (do NOT depend on any `vibe-*` crate!):
   - `crates/vibe-cli/src/commands/tg_daemon_proc.rs` (lines 135-160 for Unix `setsid` & Windows `CREATE_NEW_PROCESS_GROUP | DETACHED_PROCESS | CREATE_NO_WINDOW`)
   - `crates/vibe-registry/src/spot/daemon/{protocol.rs,frame.rs,client.rs,server.rs}` (bidirectional challenge-response pattern only!)

## Permitted Write Area (Edit ONLY These Files)
- `conform.toml`
- `crates/jsonslug/Cargo.toml`
- `crates/jsonslug/src/lib.rs`
- `crates/jsonslug/src/error.rs`
- `crates/jsonslug/src/main.rs` (NEW)
- `crates/jsonslug/src/platform/mod.rs` (only narrow private-lock/state helpers if needed)
- `crates/jsonslug/src/platform/unix.rs` (only narrow helpers if needed)
- `crates/jsonslug/src/platform/windows.rs` (only narrow helpers if needed)
- `crates/jsonslug/src/daemon/mod.rs` (NEW)
- `crates/jsonslug/src/daemon/options.rs` (NEW)
- `crates/jsonslug/src/daemon/runtime.rs` (NEW)
- `crates/jsonslug/src/daemon/discovery.rs` (NEW)
- `crates/jsonslug/src/daemon/state.rs` (NEW)
- `crates/jsonslug/src/daemon/locks.rs` (NEW)
- `crates/jsonslug/src/daemon/election.rs` (NEW)
- `crates/jsonslug/src/daemon/spawn.rs` (NEW)
- `crates/jsonslug/src/daemon/protocol.rs` (NEW)
- `crates/jsonslug/src/daemon/frame.rs` (NEW)
- `crates/jsonslug/src/daemon/auth.rs` (NEW)
- `crates/jsonslug/src/daemon/client.rs` (NEW)
- `crates/jsonslug/src/daemon/server.rs` (NEW)
- `crates/jsonslug/src/daemon/dispatch.rs` (NEW)
- `crates/jsonslug/src/daemon/pool.rs` (NEW)
- `crates/jsonslug/src/daemon/projection_queue.rs` (NEW)
- `crates/jsonslug/src/daemon/direct.rs` (NEW)
- `crates/jsonslug/src/cli/mod.rs` (NEW)
- `crates/jsonslug/src/cli/args.rs` (NEW)
- `crates/jsonslug/src/cli/commands.rs` (NEW)
- `crates/jsonslug/src/cli/render.rs` (NEW)
- `crates/jsonslug/tests/jsl3_daemon_leader.rs` (NEW)
- `crates/jsonslug/tests/jsl3_cli_and_direct.rs` (NEW)

## Detailed Deliverables
1. **`conform.toml` CLI Composition Root:**
   - Add `"crates/jsonslug/src/main.rs"` to `env_roots` in `conform.toml` so ONLY `main.rs` reads `std::env` (`JSONSLUG_RUNTIME_DIR`, `JSONSLUG_MODE`, `XDG_RUNTIME_DIR`, `XDG_DATA_HOME`, `HOME`, `LOCALAPPDATA`, `PATH`, `current_exe`), passing all resolved paths/options explicitly into `daemon` and `cli` modules!
2. **Cross-OS Detached Single-Leader Per-User Multiplexing Daemon (`crates/jsonslug/src/daemon/**`):**
   - **Private Runtime Root (`runtime.rs`, `state.rs`):** Create `runtime_dir` with `0700` (Unix) / private user-SID DACL (Windows) from first visible instant; reject relative, symlink/reparse, wrong-owner, or permissive (`mode & 0o077 != 0`) roots or `daemon.json` files cleanly — NEVER fall back to `DirectMode` on a trust/ACL failure (`C1`)!
   - **Single-Leader Election (`locks.rs`, `election.rs`, `spawn.rs`, `discovery.rs`):**
     - Double-checked `spawn.lock` (launcher-only, opened close-on-exec / non-inheritable so child NEVER inherits `spawn.lock`!) + distinct persistent non-unlinked `daemon.lock` (leader-only; contender calling `daemon serve` sees `WouldBlock` and exits `0` cleanly without touching winner's `daemon.json`!).
     - Detached spawn: Unix `setsid()` in audited `pre_exec` (`#[specmark::spec(deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules", reason = "...")]`); Windows `CREATE_NEW_PROCESS_GROUP | DETACHED_PROCESS | CREATE_NO_WINDOW`; `stdin/stdout/stderr = Stdio::null()`.
     - Sibling binary discovery (`discovery.rs`): `current_exe().with_file_name("jsonslug[.exe]")` → optional explicit pinned path → validated absolute PATH entries (rejecting relative dirs, scripts/shims, symlinks to untrusted targets, and unusable/wrong-version candidates `H12`!).
   - **Bidirectional HMAC-SHA256 Loopback IPC (`protocol.rs`, `frame.rs`, `auth.rs`, `client.rs`, `server.rs`):**
     - Implement RFC 2104 HMAC-SHA256 + constant-time equality + hex encoding cleanly over `sha2` (zero new external crate!).
     - Fresh 32-byte OS CSPRNG token (`getrandom`) + random `instance_id` stored in `daemon.json` (`0600` / private DACL; redacted in `Debug`/logs/status/errors!).
     - 4-byte big-endian u32 length-prefixed UTF-8 JSON (`16 MiB` cap on BOTH request and reply, pre-auth frames capped at `<= 1 KiB`, explicit connect/handshake/RPC deadlines).
     - **Server proves token possession FIRST** via HMAC-SHA256 over domain + protocol + instance + `(client_nonce, server_nonce)`; client verifies before sending client proof & request (`C1`!).
     - Negotiate `(protocol_version, schema_version)` cleanly; refuse stale protocol or newer DB schema without respawn loops or silent DirectMode fallback (`H2`!).
     - **Lost-reply safety (`H3`):** If socket drops AFTER sending a mutation, return explicit `Error::OutcomeUnknown` (NEVER blindly replay an ambiguous write or retry via DirectMode!); support optional caller `idempotency_key` deduplication (bounded in-DB or transactional receipt so retrying with the same key returns the original outcome cleanly!).
   - **DB Pool, Debounced Shadow Queue, Fenced `evict_db` & `DirectMode` (`pool.rs`, `projection_queue.rs`, `dispatch.rs`, `direct.rs`):**
     - LRU open-DB pool (default 32 DBs, 45s idle timer sweep) + per-DB debounced shadow flush (default 150 ms) + immediate `flush_json` + optional `--idle-exit-secs` + authenticated graceful `shutdown` (no raw PID kill in D1).
     - Fenced `evict_db` (`H6`): fence new opens for that DB identity, drain active leases & pending projection, run bounded `PRAGMA wal_checkpoint(TRUNCATE)` inspecting busy result, finalize statements and drop `Connection` before acking!
     - `DirectMode` (`direct.rs`): uses the exact same shared `store`/`query`/`eval`/`projection` engine; selected ONLY on explicit `--direct` / `JSONSLUG_MODE=direct`, missing usable binary in `auto`, or classified spawn/loopback policy denial BEFORE dispatch (NEVER on auth/ACL/protocol/conflict errors!).
     - Automatic crash re-election on next client call if daemon is killed (`SIGKILL`)!
3. **`jsonslug` CLI Binary (`crates/jsonslug/src/cli/**` + `src/main.rs`):**
   - **`jsonslug --version` MUST print exact `jsonslug <workspace-version>`** (e.g. `jsonslug 1.0.15`) WITHOUT spawning a daemon (required by `xtask/src/dist/build/version_verify.rs`!).
   - Commands: `get`, `set`, `patch`, `del`, `query`, `eval [--write]`, `search`, `flush`, `import`, `status`, `daemon {start,stop,status,evict,serve}`, plus hidden `__eval-worker` calling `eval::worker::run_eval_worker_stdio` (wiring `EvalRunner::Subprocess(binary_path)` so arbitrary `jaq` runs in a killable bounded child!).
4. Keep `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");` on every new file and clean doctests on public types/functions so `conform` passes with `0 new`.

## Hard Constraints
- Every added/modified `.rs` file (including `tests/*.rs`) MUST be strictly **`< 600` physical lines**.
- ZERO `vibe-*` dependencies; ZERO production `.unwrap()` / `.expect()`; `std::env` confined strictly to `crates/jsonslug/src/main.rs`.
- Zero `Co-authored-by` or AI/tool attribution. Do NOT `git push`.

## Mandatory Verification Gates (Run ALL Before Committing Locally on `jsl/JSL-03`)
1. `rustfmt --edition 2024 --check` on every added/modified `.rs` file.
2. `TMPDIR=/tmp bash tools/cargo-test-ran.sh -p jsonslug jsl3_` (must run real `jsl3_` witnesses proving:
   - **H1:** 20-process barrier-released mixed CLI + library cold-start electing exactly ONE leader, proving `spawn.lock` is not inherited by child, with zero lost updates;
   - **C1 + H2 + H12:** `daemon.json` `0600` enforcement, permissive mode refusal with zero DirectMode downgrade, BOTH server-proof failure AND client-proof failure sending zero application request, stale protocol refusal without respawn/fallback, and unusable/wrong-version discovery candidate rejection;
   - **H3 + H4 + H6:** `SIGKILL` crash auto-recovery, lost-reply `OutcomeUnknown` (no double write or direct replay) + `idempotency_key`, mixed daemon + DirectMode CAS race, and fenced `evict_db` under active lease + directory deletion;
   - **H8:** killable `__eval-worker` terminating BOTH a non-outputting infinite loop (`until(false; . + 1)`) AND an output bomb (`repeat(1)`) with child reaping while keeping the shared daemon healthy for a second DB;
   - **CLI + DirectMode:** `jsonslug --version` exact output `jsonslug 1.0.15` without spawning daemon, full CLI round-trip `set`/`get`/`query`/`eval --write`/`search`/`flush`/`daemon status`/`daemon stop`, and `--direct` mode).
3. `cargo test -p jsonslug` (including doctests!).
4. `cargo build --bin jsonslug`
5. `CC_x86_64_pc_windows_gnu=x86_64-w64-mingw32-gcc AR_x86_64_pc_windows_gnu=x86_64-w64-mingw32-ar cargo build --target x86_64-pc-windows-gnu -p jsonslug --bin jsonslug` (actual Windows PE executable link!).
6. `set -euo pipefail; TREE=$(cargo tree -p jsonslug --edges all); if printf '%s\n' "$TREE" | grep -E '\bvibe-'; then exit 1; fi`
7. `set -euo pipefail; FG=$(cargo xtask fs-guard check); printf '%s\n' "$FG"; printf '%s\n' "$FG" | grep -E '; 0 stale\)'`
8. `cargo xtask conform check` (verify `0 new`).
9. `wc -l` on every added/modified `.rs` file (verify ALL `< 600` and report exact final line counts in your completion message!).

Commit cleanly on `jsl/JSL-03` with a Conventional Commit message (no `Co-authored-by`, no push) and report exact commit hash, line counts, and gate results.

Placement: this machine (local), the user named it.
