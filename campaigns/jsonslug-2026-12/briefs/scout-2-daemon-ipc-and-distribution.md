##subagent-quiet-clause

# Mode 1 Scout 2 — Cross-OS Detached Single-Leader Daemon, Loopback Bearer IPC, `DirectMode` Fallback & VibeVM Distribution

You are a **read-only** Process Neon Mode 1 scout for Cycle D1 (`jsonslug-2026-12`). Do NOT edit any product files, do NOT run `cargo build`/`cargo test`, and do NOT commit anything. Write your complete, evidence-cited audit report ONLY to:
`/data/git/vibevm/campaigns/jsonslug-2026-12/audit/raw/scout-2-daemon-ipc-and-distribution.md`

## Files to Read (Pin Every Claim to Exact File:Line)
1. `/home/olegchir/.gemini/antigravity-cli/brain/a33b0468-3d65-43f9-8657-c62bbc69fc7d/jsonslug-vision.md`
2. `/data/git/vibevm/campaigns/jsonslug-2026-12/VISION.md`
3. `/data/git/vibevm/campaigns/jsonslug-2026-12/audit/SCOPE.md`
4. `crates/vibe-cli/src/commands/tg_daemon_proc.rs`
5. `crates/vibe-registry/src/spot/daemon/{mod.rs,protocol.rs,client.rs,server.rs}` (inspect whatever files exist in `crates/vibe-registry/src/spot/daemon/`)
6. `crates/vibe-cli/src/commands/vvm/{builder.rs,env_shim.rs,provenance.rs,store_names.rs}`
7. `crates/vibe-cli/src/commands/vvm/bundle/{mod.rs,tests.rs,integrity_tests.rs}` (check exact files in `vvm/bundle/`)
8. `crates/vibe-wire/src/behaviour/release_manifest.rs` and `crates/vibe-wire/src/generated/distribution/` (inspect how `DistributionComponentName::Vwt` is declared & whether generated code has a generator or hand-authored schema!)
9. `crates/vibe-bootstrap/src/` and `crates/vibe-bootstrap/tests/validation.rs`
10. `crates/vibe-cli/tests/vvm.rs` and `crates/vibe-cli/src/commands/vvm/env_tests.rs`

## Audit Questions to Answer with Exact Citations
1. **Cross-OS Detached Per-User Daemon & Single-Leader Election:**
   - Inspect exact mechanisms in `tg_daemon_proc.rs` (`setsid` on Unix, `CREATE_NEW_PROCESS_GROUP | DETACHED_PROCESS | CREATE_NO_WINDOW` on Windows, `daemon.lock`, `DaemonStateFile`, verified PID/image shutdown on Linux/macOS/Windows) and `vibe-registry/src/spot/daemon/`.
   - Design the exact single-leader election protocol for `jsonslug` when **20 agents simultaneously call `jsonslug` as a Rust library inside `vibe` AND/OR via the `jsonslug` CLI binary**:
     - Canonical `runtime_dir` resolution (`--runtime-dir` / `JSONSLUG_RUNTIME_DIR` / `$XDG_RUNTIME_DIR/jsonslug` / user data dir).
     - Double-checked locking with `<runtime_dir>/spawn.lock` + non-unlinked `<runtime_dir>/daemon.lock` (so even if two processes somehow race, the second daemon sees `daemon.lock` held and exits `0` immediately!).
     - Binary discovery for library callers (`current_exe().with_file_name("jsonslug[.exe]")` → `PATH` lookup → optional explicit configured path; avoid needing any `vibe` coupling inside `crates/jsonslug`!).
     - Loopback `127.0.0.1:0` TCP + 256-bit random bearer token (constant-time compare) stored in `daemon.json` (`0600` on Unix, user-private ACL on Windows — remember `crates/jsonslug` cannot depend on `vibe-safefs`, so design minimal clean private-file creation inside `crates/jsonslug`!).
     - Framed JSON IPC protocol (`ping`, `open_or_exec`, `get`, `set`, `patch`, `del`, `query`, `eval_write`, `search`, `flush_json`, `import_json`, `evict_db`, `status`, `shutdown`) with bounded frame size (e.g. 16 MiB) and read/write socket timeouts.
     - LRU open-DB connection pool + idle DB close (e.g., 30–60s so Windows never holds orphaned handles!) + per-DB debounced shadow JSON flush + optional `--idle-exit-secs` for clean test/session teardown + transparent crash auto-restart + `DirectMode` sandbox fallback when loopback or spawning is blocked!
2. **Distribution & Packaging Alongside `vibe` and `vwt`:**
   - Trace EVERY single file touched when `vwt` was added to VibeVM's distribution pipeline (`vibe-wire`, `vibe-bootstrap`, `vvm/{store_names,env_shim,provenance,builder,bundle}`, tests, CI/release scripts if any!).
   - Check specifically whether `crates/vibe-wire/src/generated/distribution/e1/aggregate_distribution_manifest/` is generated from a schema file (and if so, where that source schema lives so we edit sources, not materializations!).
   - Check backward compatibility with existing release manifests that don't yet contain `jsonslug` (just like historical manifests without `vwt` in `vibe-bootstrap/tests/validation.rs:92`!).
3. **Line-Budget & File Inventory:**
   - Report exact current line counts and headroom for every existing file that distribution wiring will touch, and propose exact module split for `crates/jsonslug/src/daemon/**` (strictly `< 600` lines per file).

Report clearly separating **Observed** (with exact `file:line`), **Proposed Design**, and **Open Decisions / Verification Needs**.

Placement: this machine (local), the user named it.
