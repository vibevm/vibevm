# Mode 2 Plan (Revised Post-Gate F) — `agy-prefix-2026-12`

Campaign: `agy-prefix-2026-12`
VibeSDD Change: `chg-8d40db27b527ece0cab5bc9735265092`
Contract: [CONTRACT.md](CONTRACT.md)
Gate F Review: [audit/raw/gate-f-review.md](audit/raw/gate-f-review.md) (all 7 blockers resolved in this revision)

## Execution DAG (100% Compilable at Every Commit, Disjoint Write Areas per Wave)

```text
Wave 0 (Coordinator): AGY-00 (PROP-076 spec/plan anchors #SYS-AGY & #SYS-USER-USE-PREFIX)
    │
    ▼
Wave 1:  AGY-01 (vibe-core, vibe-secrets, vibe-specdoc, vibe-app)
            │
            ├──▶ Wave 2a: AGY-02 (vibe-agent-projection, vibe-mcp, vibe-lifecycle)
            └──▶ Wave 2b: AGY-03 (vibe-workspace)
                    │
                    ▼
Wave 3:  AGY-04 (unified vibe-cli: prompt, agent, show/config, mcp, ai, wt_exec, cli/wt, wt/mod & all CLI tests)
                    │
                    ▼
Wave 4 (Coordinator): AGY-05 (promote PROP-076 facts to impl/done, docs/system-prompt/README.md, specmap.json, full workspace gates, live agy 1.5.27 e2e, VERIFICATION-REPORT.md)
```

*(Why Wave 3 is unified in `AGY-04`: per Gate F finding #1, `crates/vibe-cli` builds a single `vibe` binary where `wt_exec.rs`, `harness_version.rs`, `supplied_base.rs`, and `flags.rs` must all handle `HarnessKind::Agy` and `LaunchInputs.agy` simultaneously for `--bin vibe` to type-check without wildcard stubs.)*

## Entry Registry (Authoritative Write Areas Match Each Entry Verbatim)

| Entry | Wave | Depends On | Write Area | Bounded Witness + Regression Check | State |
|---|---|---|---|---|---|
| `AGY-00` | 0 | — | `vibevm/vibespecs/common/PROP-076-system-prompt-prefix.xml` | `/data/git/vibevm/target/debug/vibe check` | `accepted 051a9460a` |
| [AGY-01](entries/AGY-01.md) | 1 | `AGY-00` | `crates/vibe-core/src/agent_ids.rs`, `crates/vibe-core/src/user_config.rs`, `crates/vibe-core/src/user_config/**`, `crates/vibe-core/src/manifest/mod.rs`, `crates/vibe-core/src/manifest/package.rs`, `crates/vibe-core/src/manifest/package/system_prompt.rs`, `crates/vibe-core/src/manifest/package/system_prompt/**`, `crates/vibe-secrets/src/references.rs`, `crates/vibe-secrets/src/references/**`, `crates/vibe-specdoc/src/doc.rs`, `crates/vibe-specdoc/src/xml_doc_tests.rs`, `crates/vibe-app/src/agents/**` | `bash tools/cargo-test-ran.sh -p vibe-core --lib agy_ && bash tools/cargo-test-ran.sh -p vibe-secrets --lib && bash tools/cargo-test-ran.sh -p vibe-specdoc --lib agy && cargo test -p vibe-core -p vibe-secrets -p vibe-specdoc -p vibe-app` | `accepted df073f35c` |
| [AGY-02](entries/AGY-02.md) | 2 | `AGY-01` | `crates/vibe-agent-projection/**`, `crates/vibe-mcp/**`, `crates/vibe-lifecycle/**` | `bash tools/cargo-test-ran.sh -p vibe-agent-projection --lib agy_ && bash tools/cargo-test-ran.sh -p vibe-mcp --lib agy_ && cargo test -p vibe-agent-projection -p vibe-mcp -p vibe-lifecycle` | `accepted e9627a82b` |
| [AGY-03](entries/AGY-03.md) | 2 | `AGY-01` | `crates/vibe-workspace/src/system_prompt.rs`, `crates/vibe-workspace/src/system_prompt/**`, `crates/vibe-workspace/tests/agent_vocabulary.rs` | `bash tools/cargo-test-ran.sh -p vibe-workspace --lib agy:: && bash tools/cargo-test-ran.sh -p vibe-workspace --test agent_vocabulary && cargo test -p vibe-workspace` | `accepted 74704ba9b` |
| [AGY-04](entries/AGY-04.md) | 3 | `AGY-02`, `AGY-03` | `crates/vibe-cli/src/cli/{prompt.rs,agent.rs,mcp.rs,wt.rs}`, `crates/vibe-cli/src/commands/{prompt.rs,agent.rs,wt_exec.rs}`, `crates/vibe-cli/src/commands/{prompt,agent,show,mcp,ai,wt}/**`, `crates/vibe-cli/tests/{cli_agent_*.rs,cli_app_agents.rs,cli_prompt*.rs,cli_mcp*.rs,cli_registry_mgmt.rs,cli_ai_connections.rs,cli_wt_exec.rs}` | `bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe mcp_inventory && bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe agy_ && bash tools/cargo-test-ran.sh -p vibe-cli --test cli_wt_exec agy_ && cargo test -p vibe-cli --test cli_agent_launch --test cli_agent_preset_identity --test cli_app_agents --test cli_prompt --test cli_prompt_matrix --test cli_wt_exec --test cli_registry_mgmt --test cli_ai_connections` | `accepted df6e24e24` |
| [AGY-05](entries/AGY-05.md) | 4 | `AGY-04` | `vibevm/vibespecs/common/PROP-076-system-prompt-prefix.xml`, `docs/system-prompt/README.md`, `specmap.json`, `campaigns/agy-prefix-2026-12/VERIFICATION-REPORT.md` | Candidate `target/debug/vibe check`, `cargo fmt --check`, `cargo clippy`, `cargo check --target x86_64-pc-windows-gnu`, `cargo xtask fs-guard check`, `cargo xtask conform check`, `cargo xtask specmap`, `vibe change check` & `review`, live `/home/olegchir/.local/bin/agy` (`1.5.27`) e2e | `accepted` |
