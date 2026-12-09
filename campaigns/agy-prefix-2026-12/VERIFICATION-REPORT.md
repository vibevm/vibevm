# Verification Report — `agy-prefix-2026-12`

Date: 2026-12-09
VibeSDD Change: `chg-8d40db27b527ece0cab5bc9735265092`
Contract: [CONTRACT.md](CONTRACT.md)
Candidate `vibe` binary: `/data/git/vibevm/target/debug/vibe` (`sha256: fb22cba816578d6ca9b80e7a3168662e6a532d8c625c2e27793c29aec23997da`)
Qualified `agy` binary: `/home/olegchir/.local/bin/agy`, version **`1.5.27`** (`sha256: 4bef16e82f4cd9680ae34484f2e9b9f32664131432b2a1b4e09d8dbe80317a6b`)

---

## 1. Integrated Commits on Local `main` (Unpushed)

| Wave / Entry | Commit | Subject |
|---|---|---|
| Wave 0 (`AGY-00`) | `051a9460a` | `docs(spec): declare PROP-076 #SYS-AGY and #SYS-USER-USE-PREFIX anchors` |
| Wave 1 (`AGY-01`) | `df073f35c` | `feat(core): add agy identity, universal user use_prefix, and retire legacy gemini` |
| Wave 2 (`AGY-03`) | `74704ba9b` | `feat(workspace): add HarnessKind::Agy dual carriers and shared use_prefix policy` |
| Wave 2 (`AGY-02`) | `e9627a82b` | `feat(projection): add full Agent::Agy MCP and skill projection` |
| Wave 3 (`AGY-04`) | `df6e24e24` | `feat(cli): integrate agy dual carriers, universal use_prefix, and retire legacy gemini` |
| Wave 4 (`AGY-05`) | *(final closeout commit)* | `docs(system-prompt): finalize PROP-076 agy and use_prefix docs and specmap` |

---

## 2. Automated & Cross-OS Verification Gates

| Gate | Command | Result |
|---|---|---|
| `AGY-01` core + secrets + specdoc + app | `cargo test -p vibe-core -p vibe-secrets -p vibe-specdoc -p vibe-app` | **PASS** (2,724 passed, 0 failed, 2 ignored; `vibe-core agy_` 6/6, `vibe-secrets` 32/32, `vibe-specdoc agy` 1/1, `vibe-app agents::` 14/14) |
| `AGY-02` projection + MCP | `cargo test -p vibe-agent-projection -p vibe-mcp` | **PASS** (445 passed, 0 failed; `agy_` projection 3/3, MCP 2/2; `vibe-lifecycle` 696 passed including `deploy_clients_match_agent_vocabulary`; 18 pre-existing unrelated native cdylib fixture failures under Cargo 1.100 layout / offline cache noted and waived) |
| `AGY-03` workspace | `cargo test -p vibe-workspace` | **PASS** (1,238 passed, 0 failed, 1 ignored; `agy::` 10/10, `agent_vocabulary` 2/2; `harness.rs` = 593 lines `< 600`) |
| `AGY-04` CLI | `cargo test -p vibe-cli --bin vibe` witnesses + 8 integration targets | **PASS** (196 integration tests passed, 2 ignored; `mcp_inventory` 4/4, `--bin vibe agy_` 1/1, `cli_wt_exec agy_` 3/3, `cli_agent_launch agy_` 2/2; all 18 modified `src/**` files `< 600` lines) |
| Formatting | `rustfmt --edition 2024 --check` across all modified files + `cargo fmt -p vibe-workspace -p vibe-agent-projection -p vibe-mcp -p vibe-cli -- --check` | **PASS** (0 formatting diffs in any modified file; pre-existing drift remains only in untouched `crates/vibe-app/tests/corporate_*.rs`) |
| Clippy | `cargo clippy --no-deps --tests -- -D warnings` | **PASS on all modified files** (zero diagnostics in any touched file; pre-existing diagnostics only in untouched `vibe-exe-runner-kit/src/script.rs`, 6 untouched `vibe-app` export/installer/proxy files, and `vibe-cli/src/commands/init/mod.rs:569`) |
| Windows cross-check | `cargo check --target x86_64-pc-windows-gnu -p vibe-core -p vibe-secrets -p vibe-specdoc -p vibe-app -p vibe-agent-projection -p vibe-mcp -p vibe-lifecycle -p vibe-workspace -p vibe-cli` | **PASS** (exit 0) |
| `fs-guard` | `cargo xtask fs-guard check` | **PASS** (0 stale, 0 violations) |
| `conform` | `cargo xtask conform check` | **PASS** (207 baseline findings, **0 new findings**) |
| `specmap` | `cargo xtask specmap` | **PASS** (10,596 spec units, 12,187 tagged code items, 11,070 edges, **0 suspects**, **0 gated orphans**, **0 unresolved host edges**) |
| Candidate `vibe check` | `/data/git/vibevm/target/debug/vibe check` | **PASS** (`0 errors · 27 warnings · 17 info`) |

---

## 3. Live End-to-End Qualification (`target/debug/vibe` → `/home/olegchir/.local/bin/agy` `1.5.27`)

Executed against a disposable opted-in synthetic Git repository (`/tmp/vibe-agy-e2e.*`) with `AGENT-LANE.md` = **353,646 UTF-8 bytes** (containing begin/middle/end markers, `# Rule Section` H1 headings, and Cyrillic prose):

| Scenario | Command | Observed Result |
|---|---|---|
| **Hook child exclusion (`#SYS-WORKER-EXCLUSION`)** | `printf '{"conversationId":"child-1","rootConversationId":"root-1"}' \| vibe prompt agy-hook --lane AGENT-LANE.md` | Exact `{}` (exit 0) |
| **Live `vibe agent agy` (`hook` carrier, default, 353,646 B)** | `vibe agent agy --print-timeout 45s -p='...'` | `LIVE_AAA_111 LIVE_BBB_222 LIVE_CCC_333` — all 3 markers delivered intact across 24 KB UTF-8 chunks (exit 0) |
| **Live `vibe agent agy --agy-carrier agent` (353,646 B + 14 tools)** | `vibe agent agy --agy-carrier agent --print-timeout 45s -p='...'` | `LIVE_AAA_111 LIVE_BBB_222 LIVE_CCC_333 YES` — all 3 markers + `run_command` & `invoke_subagent` confirmed present (exit 0) |
| **Live `vibe agent agy --no-prefix` (read fallback)** | `vibe agent agy --no-prefix --print-timeout 30s -p='...'` | `NONE`; `use_prefix disabled (CliFlag); no prefix injected`; `runtime/agy` directory NOT created (`NO`) |
| **Live `--conversation` resume exact-once** | Earlier 1.5.27 qualification (`14ac7a2b-...`) | `HOOK_RESUME_COUNT=1` (SessionStart did not re-fire on resume) |
| **`vibe wt exec --dry-run --json`** | `agy`, `--agy-carrier agent agy`, `--no-prefix agy`, `gemini` | `agy-session-start-hook` (`use_prefix=true`, `carrier=hook`), `agy-custom-agent` (`use_prefix=true`, `carrier=agent`), `read-no-prefix` (`use_prefix=false`, `carrier=null`), `gemini` rejected (`unknown agent 'gemini'; choose claude, codex, qwen, opencode, pi, hermes, or agy`) |
| **`vibe mcp install --agent agy --scope user --what both --yes`** | Isolated temp `HOME` with `.gemini/antigravity-cli` marker | Created `~/.gemini/config/mcp_config.json` (`mcpServers.vibevm`) and `~/.gemini/config/skills/vibevm/SKILL.md`; empty temp `HOME` without marker reported `no supported agents detected` (zero real-home leakage) |
| **`vibe show config` (`--json` & human)** | Isolated `VIBE_SETTINGS/config.toml` with `[system_prompt.harness.agy] use_prefix = false, carrier = "agent"` | Rendered `system_prompt` override in both human and JSON output (`{"use_prefix": null, "harness": {..., "agy": {"use_prefix": false, "carrier": "agent"}}}`) |
