# Entry WDP-05b — CLI `vibe workflow diagnose --domain` + CLI↔MCP Parity + `PROP-093`

- **Planning baseline SHA:** `399df2babfabc586bfb1070aa972a7d6d78b81a6`
- **Prerequisites:** `WDP-05a`
- **Write area:**
  - `crates/vibe-cli/src/cli/workflow.rs`
  - `crates/vibe-cli/src/commands/workflow/mod.rs`
  - `crates/vibe-cli/tests/workflow_mcp_parity.rs`
  - `vibevm/vibespecs/common/PROP-093-workflow-driver-and-control-levels.xml`
- **Read files:**
  - `crates/vibe-cli/src/cli/workflow.rs`
  - `crates/vibe-cli/src/commands/workflow/mod.rs`
  - `crates/vibe-cli/tests/workflow_mcp_parity.rs`
  - `vibevm/vibespecs/common/PROP-093-workflow-driver-and-control-levels.xml`
- **Check:** `bash tools/cargo-test-ran.sh -p vibe-cli --test workflow_mcp_parity workflow_diagnose_domain_cli_mcp_parity_and_escape_refusal`
- **Lead post-step:** Run `cargo xtask specmap` on `main` and amend `specmap.json` into the same commit, then run `bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe mcp_inventory_tests` and `bash tools/cargo-test-ran.sh -p vibe-cli --test workflow_cli`.

## Pre-Made Decisions

1. **Conform rules:** ZERO `.unwrap()` / `.expect()` in `src/`.
2. **CLI definition (`crates/vibe-cli/src/cli/workflow.rs`):**
   - Replace unit variant `Diagnose,` with:
     ```rust
     /// Inspect domain evidence without creating a session.
     Diagnose {
         /// Limit diagnosis to one project-relative domain (e.g. `.` or `sub/pkg`).
         #[arg(long)]
         domain: Option<String>,
     },
     ```
3. **CLI dispatch (`crates/vibe-cli/src/commands/workflow/mod.rs`):**
   - Update BOTH `WorkflowVerb::Diagnose` match arms in `execute`:
     - First match (`dest`):
       ```rust
       Diagnose { domain } => {
           return serde_json::to_value(vibe_workflow::diagnose::diagnose_held_domain(
               &project,
               domain.as_deref(),
           )?)
           .map_err(|_| InvalidState.into());
       }
       ```
     - Second match (`match verb` tail):
       ```rust
       Diagnose { .. } | Slop { .. } => Err(InvalidState.into()),
       ```
4. **CLI↔MCP Parity Test (`crates/vibe-cli/tests/workflow_mcp_parity.rs`):**
   - Add `workflow_diagnose_domain_cli_mcp_parity_and_escape_refusal` (NOT gated to `#[cfg(target_os = "linux")]`!), annotated with both:
     - `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-096#MCP-WORKFLOW-TOOLS")]`
     - `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-CLI-SURFACE")]`
   - Using `Fixture`:
     - Create nested `external/openspec/` inside the fixture consumer root so multiple domains exist.
     - Verify `f.paired(&["diagnose", "--domain", "."], json!({"domain": "."}), None)` returns byte-for-byte identical CLI and MCP JSON with `domains.len() == 1` and `domains[0]["domain"] == "."`.
     - Verify `f.paired(&["diagnose", "--domain", "external"], json!({"domain": "external"}), None)` returns only `"external"` (`L4a`).
     - Verify `f.paired(&["diagnose", "--domain", "../escape"], json!({"domain": "../escape"}), Some("WF-UNSAFE-PATH"))` refuses identically.
     - Verify `f.malformed("diagnose", json!({"domain": null}), "domain")` rejects null cleanly.
5. **Spec update (`vibevm/vibespecs/common/PROP-093-workflow-driver-and-control-levels.xml`):**
   - In `#WF-CLI-SURFACE`, note that `vibe workflow diagnose` accepts optional `--domain <rel>` to inspect a single project-relative domain without escaping the consumer root.

## Tempting Overreach (Not in this entry)

- Do NOT modify `crates/vibe-mcp` or `crates/vibe-workflow`.
- Do NOT add `--no-slop`.
