##subagent-quiet-clause

# Mode 1 Read-Only Audit — Cold Skeptic: Adversarial Risk, Dependency & Architecture Review

**Role:** Independent Adversarial Cold Skeptic (DO NOT edit any tracked source file; DO NOT run `git commit`; keep your worktree clean). Your job is to **attack** the Phase 0 Vision, expose hidden coupling, dependency bloat, Windows/macOS/Linux traps, 1,500-worktree failure modes, IDE/Orca hazards, and identify the exact irreversible Product Freeze forks the owner must decide before Mode 2 Decompose!  
**Output file:** Write your complete Markdown audit report to `/data/git/vibevm/campaigns/vwt-parity-polish-v2-2026-12/audit/raw/cold-skeptic.md`, then finish with `orca orchestration worker-done` containing a concise executive summary.

## Context & Files to Read

Read ONLY these files (do not read the full 145k boot lane):
1. `/data/git/vibevm/campaigns/vwt-parity-polish-v2-2026-12/VISION.md`
2. `/data/git/vibevm/campaigns/vwt-parity-polish-v2-2026-12/audit/SCOPE.md`
3. `Cargo.toml` (workspace dependencies & features)
4. `conform.toml` (rules for `vibe-wt`, `vibe-reflink`, `vibe-install`, `vibe-cli`, `env_roots`, `fs-guard`, `gated_pub_doctest`)
5. `crates/vibe-wt/Cargo.toml`, `crates/vibe-wt/src/lib.rs`, `cli.rs`, `env.rs`
6. `crates/vibe-reflink/Cargo.toml`, `crates/vibe-reflink/src/lib.rs`
7. `crates/vibe-cli/src/cli/mcp_inventory_tests.rs` (to check how new CLI subcommands affect MCP inventory gates!)
8. `crates/vibe-cli/src/commands/wt.rs` & `crates/vibe-cli/src/cli/wt.rs`

## Exact Adversarial Challenges to Investigate

1. **Standalone `vwt` Dependency & Binary Bloat Attack:**
   - Currently `crates/vibe-wt/Cargo.toml` has only 12 tiny deps and builds standalone in seconds.
   - Adding `minijinja`, `ratatui-core`/`ratatui-widgets`/`ratatui-crossterm`, `console`, `indicatif`, `dialoguer`, and `reqwest` (with `rustls-tls-native-roots`!) will dramatically change `vwt`'s compile graph, binary size, and cross-OS probe tarball build time!
   - Attack this honestly: which deps are ALREADY in `Cargo.lock` (zero lock churn vs `minijinja`), which should be default Cargo features (`tui`, `forge-http`, `jinja`), what about `vibe-net` proxy/corporate CA rules if `vwt` uses raw `reqwest` (does standalone `vwt` bypass `vibe-net`'s corporate proxy config?!), and how does this affect the standalone cross-OS probe tarball for `base` / `flash` / `wmac`?
2. **100 GB Monorepo / 1,500 Worktrees Scale & Resource-Exhaustion Attack:**
   - Where will naive implementations die at 1,500 worktrees or 100 GB `target/`?
   - Check: OS file-descriptor limits, `git status` taking 15s on a 100 GB repo, `du` walking 10M files in `target/`, cache storm / race conditions when 50 Claude Code agents run `vwt statusline` simultaneously, and JSON/stdout pipe backpressure.
3. **IntelliJ IDEA / Orca / VS Code / Windows Failure-Mode Attack (B13):**
   - Attack `step promote`, `step relocate`, and `remove --reap` ruthlessly:
     - What happens during `step promote` if the primary worktree has untracked `.idea/` files, submodules, sparse-checkout, or a running Gradle daemon?
     - What happens during `step relocate` if Orca tracks the worktree path in its own SQLite/state DB? Should `vwt` REFUSE to relocate Orca-managed worktrees unless `--force` (and how to detect Orca worktrees reliably)?
     - What happens on Windows if Restart Manager (`RmGetList`) needs extra `windows-sys` features or fails under restricted permissions?
     - What happens if a detached background reaper or hook runner crashes mid-flight?
4. **Dual CLI Surface & Flag Parity Attack (`vwt` vs `vibe wt` + Agent Mode + MCP Inventory):**
   - Look at `vibe-cli/src/cli/wt.rs` and `mcp_inventory_tests.rs`: every new subcommand/flag added to `vibe wt` must be cleanly wired AND classified in `mcp_inventory_tests.rs` (remember dead rules fail the test too!).
   - Attack agent-mode flag naming (`--plain` vs `--simple` vs `--agentic`) and global flag collisions with `vibe`'s own global flags (`--json`, `--quiet`, `--color`, `--yes`, etc. in `vibe-cli/src/cli.rs`!).
5. **Security & Trust Boundary Attack:**
   - `minijinja` template injection / secret exfiltration (`.vwt.toml` from untrusted cloned repos!).
   - GitVerse/GitHub/GitLab API tokens leaking into error messages, hook logs, or `--json` output.
   - Shell RC installer touching symlinked/read-only `~/.zshrc` / `$PROFILE` or corrupting user PATH.
6. **Top 5–6 Irreversible Product Freeze Forks for `DECISION-SHEET.md`:**
   - Distill the sharpest, most concrete owner decisions (with clear trade-offs and recommended defaults) so the Mode 1 Decision Sheet is surgical and zero-fluff.
