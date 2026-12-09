# Verification Report — `unified-wt-agent-2026-12`

- **Campaign:** `unified-wt-agent-2026-12` (Process Neon + VibeSDD)
- **VibeSDD Change:** `chg-a691bdac045ce075c07c83b68ad0de9f` (`vibevm/vibespecs/changes/chg-a691bdac045ce075c07c83b68ad0de9f/`)
- **Authoritative Spec Anchor:** `spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-AGENT` (`status="impl/done"`)
- **Date:** 2026-12-09
- **Candidate Binaries Verified:**
  - `target/debug/vibe`: `sha256:ae99d15181bd9aea154625d45cb51b7a83c04f461d6db04914cbf394633173a8`
  - `target/debug/vwt`: `sha256:74ce726f075f2ab51197d304fa03cd15cab92a8ce92e51b7dba30baa1ce86886`
  - Live harness: `/home/olegchir/.local/bin/agy` (`1.5.27`)

## Landed Commit Chain (Local `main`, Unpushed)

| Wave | Entry | Commit | Scope |
|---|---|---|---|
| Wave 0 | `UWT-00` | `07beca9a1` | `PROP-074` `#WORKTREE-UNIFIED-AGENT` specification anchor (`spec/plan`) |
| Wave 1 | `UWT-01` | `8654c0bef` | `crates/vibe-wt`: non-Jinja petname allocator, literal branch predicate, `SwitchOptions.require_new_branch` / `SwitchReport.branch_created`, pinned-OID branch integration & `branch_oid`, single shared `WtCommand::Agent`, standalone `vwt agent` & `Ctrl-E` sibling `vibe[.exe]` delegation (`VIBE_VWT_DELEGATED=1` loop guard via `WtEnv`, zero `vibe-cli` dependency) |
| Wave 2 | `UWT-02a` | `85dd4d8ac` | `crates/vibe-cli`: unified `PROP-076` launch engine (`launch_at`), `Result<i32>` exit plumbing through `main.rs`, universal external `vibedeps` store access (`--no-store-access`), pure `--dry-run --json`, `wt exec` deletion (`wt_exec.rs`, `WtCommand::Exec`, `cli_wt_exec.rs`), host interception of `WtCommand::Agent`, `Ctrl-E` launcher picker |
| Wave 3 | `UWT-02b` | `57bce89bd` | `crates/vibe-cli`: `+wt`, `+wt <name>`, `+wt=<name>`, `+wtui`, `+ask`, `+keep`, `+merge`, `+merge/force` (`force_merge`), `+remove`, `+remove/force` (`force_remove`) grammar + symmetric long flags (`--worktree`, `--on-exit`, `--force-merge`, `--force-remove`), `WorktreeLease` pinned-base ownership, lock-holder preflight before merge, guarded post-exit finalizer (`D1a-1` / `D1b-1` / `D2-A`) |
| Wave 4 | `UWT-03` | *(this closeout commit)* | `PROP-074` promotion to `impl/done`, `PROP-076` & `docs/system-prompt/README.md` updates, `specmap.json`, campaign & VibeSDD closeout |

## Gate Matrix

| Gate | Command | Result |
|---|---|---|
| Wave 1 `vibe-wt` default & lean witnesses | `bash tools/cargo-test-ran.sh -p vibe-wt --lib uwt_` + `--no-default-features --lib uwt_` + `--test uwt_agent_forward uwt_` | **PASS** (4 + 4 + 3 passed, 0 failed) |
| Wave 1 full `vibe-wt` suites & host compile | `cargo test -p vibe-wt` + `--no-default-features` + `cargo check -p vibe-cli --bin vibe` | **PASS** (all passed, unchanged host compiles) |
| Wave 2 `vibe-cli` inventory & agent unification | `bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe mcp_inventory` + `--test cli_wt_agent uwt_` + `--test cli_agent_launch uwt_` + full suites | **PASS** (4 + 5 + 1; 53 passed, 2 ignored) |
| Wave 3 `+wt` parser & guarded lifecycle witnesses | `bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe uwt_` + `--test cli_wt_agent_lifecycle uwt_` + all 4 integration suites | **PASS** (3 + 9; 62 passed, 2 ignored) |
| Candidate binary build | `cargo build --bin vibe --bin vwt` | **PASS** (`target/debug/vibe`, `target/debug/vwt`) |
| Candidate `vibe check` | `target/debug/vibe check` | **PASS** (`0 errors · 27 warnings · 17 info`) |
| `fs-guard` | `cargo xtask fs-guard check` | **PASS** (`372 calls across 256 entries; 0 stale`) |
| `conform` | `cargo xtask conform check` | **PASS** (`5592 files`, `39 crates gated`, `0 new`) |
| `specmap` | `cargo xtask specmap` | **PASS** (`10598 spec units, 12199 tagged code items, 11081 edges, 0 suspects, 0 gated orphans, 0 unresolved host edges`) |
| Windows cross-check | `cargo check --target x86_64-pc-windows-gnu -p vibe-wt -p vibe-cli` | **PASS** (0 errors; zero new warnings in touched files) |
| Retired `wt exec` audit | `grep -rnE "wt exec|worktree exec|WtCommand::Exec|wt_exec" crates/ docs/ vibevm/vibespecs/common/` | **PASS** (0 live references in `crates/`, `docs/`, or `PROP-076`; only negative rejection test `uwt_wt_exec_and_worktree_exec_are_rejected` and `PROP-074` retirement statement) |
| Formatting & Clippy | `cargo fmt -p vibe-wt -- --check`, `rustfmt --edition 2024 --check` on all modified/new files, `cargo clippy --no-deps` | **PASS** (0 diagnostics in any modified/new file; pre-existing untouched `crates/vibe-cli/src/commands/init/mod.rs:569` noted) |

## Live E2E Observations (Candidate Binaries + Live `agy 1.5.27`)

1. **`wt exec` & `worktree exec` rejection:**
   - `target/debug/vibe wt exec --dry-run agy` → non-zero exit (`unrecognized subcommand 'exec'`).
   - `target/debug/vibe worktree exec --dry-run agy` → non-zero exit (`unrecognized subcommand 'exec'`).
2. **Standalone `vwt agent` vs hosted `vibe wt agent` parity:**
   - `target/debug/vibe wt agent agy --dry-run --json` and `target/debug/vwt agent agy --dry-run --json` produced **byte-identical JSON**:
     `{"agent":"agy","launcher":"agy","program":"agy","argv":[],"env_overrides":{},"use_prefix":true,"agy_carrier":"hook","worktree_target":"current","target_dir":"/data/git/vibevm","source_kind":"in-repo","delivery_mode":"deferred","store_access_roots":[],"store_access_enabled":false,"note":"Prefix composition, harness probes and carrier publication are deferred until launch; argv lists only known arguments."}`
3. **Pure `+wt --dry-run --json` + live `vibe agent agy +wt +keep` against `/home/olegchir/.local/bin/agy` (`1.5.27`):**
   - Disposable Git repository initialized with `target/debug/vibe init --path .` and a 359,109-byte `AGENT-LANE.md` carrying `FINAL_SENTINEL: UWT-E2E-PETNAME-94827` at the end of `00-core.md`.
   - `target/debug/vibe agent agy +wt +keep --dry-run --json` returned `"worktree_target":"create-auto","target_dir":null,"source_kind":"pending","delivery_mode":"deferred"` and left worktree count at `1` (zero worktrees created).
   - `target/debug/vibe agent agy +wt +keep -- --print-timeout 60s -p='...'` created auto petname worktree `demo.kindred-nuthatch` on fresh branch `[kindred-nuthatch]`, hydrated the worktree, delivered the full 359,109-byte `AGENT-LANE.md` via `agy`'s hook carrier, received exact reply `UWT-E2E-PETNAME-94827` with zero tool calls, exited `0`, and retained the worktree (`worktrees_after_live_run=2`). Disposable directory cleaned up afterwards.

## Known Pre-Existing & Non-Blocking Findings

- **Stealth override resolver with stale inherited `GIT_*` env vars (`vibe-workspace`, out of campaign write area):** `vibe_workspace::user_project::stealth::resolve_stealth_override_for_path` invokes `git rev-parse --git-common-dir` without scrubbing inherited `GIT_COMMON_DIR` / `GIT_OBJECT_DIRECTORY`. Worktree discovery in `vibe-wt` and the launched child process in `vibe-cli` both scrub all five `INHERITED_GIT_PATH_VARS`; stealth lookup with stale exported `GIT_*` remains a tracked follow-up in `vibe-workspace`.
- **Pre-existing untouched baseline diagnostics:** `crates/vibe-cli/src/commands/init/mod.rs:569` (`needless_borrows_for_generic_args` in Clippy), `crates/vibe-wt/src/ops_inspect/df.rs:3:11` (unused `fs::Metadata` import on Windows), and formatting drift in untouched `crates/vibe-app/tests/corporate_{fresh_slots,platform_options}.rs`.
- **Untested on physical Windows/macOS hosts:** Windows behavior was verified via `x86_64-pc-windows-gnu` cross-compilation (`UWT-03`) and Linux integration suites; physical Windows console PTY & `vwt.exe` sibling execution remain unexecuted on this Linux host.
