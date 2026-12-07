# Entry WDP-05a — MCP `workflow_diagnose.domain` + `skill_template.md` + `PROP-096`

- **Planning baseline SHA:** `399df2babfabc586bfb1070aa972a7d6d78b81a6`
- **Prerequisites:** `WDP-04`
- **Write area:**
  - `crates/vibe-mcp/src/tools/workflow.rs`
  - `crates/vibe-mcp/src/tools/workflow/read.rs`
  - `crates/vibe-mcp/src/skill_template.md`
  - `crates/vibe-mcp/tests/strict_arguments_sweep.rs`
  - `vibevm/vibespecs/common/PROP-096-mcp-prompts-and-external-migration.xml`
- **Read files:**
  - `crates/vibe-mcp/src/tools/workflow.rs`
  - `crates/vibe-mcp/src/tools/workflow/read.rs`
  - `crates/vibe-mcp/src/skill_template.md`
  - `crates/vibe-mcp/tests/strict_arguments_sweep.rs`
  - `vibevm/vibespecs/common/PROP-096-mcp-prompts-and-external-migration.xml`
- **Check:** `bash tools/cargo-test-ran.sh -p vibe-mcp --test strict_arguments_sweep workflow_diagnose_accepts_domain_and_refuses_escape`
- **Lead post-step:** Run `cargo xtask specmap` on `main` and amend `specmap.json` into the same commit, then verify `cargo test -p vibe-mcp`.

## Pre-Made Decisions

1. **Conform rules:** ZERO `.unwrap()` / `.expect()` in `src/`; keep modified `src/` files well under 600 lines.
2. **MCP schema (`crates/vibe-mcp/src/tools/workflow.rs`):**
   - In `ReadTool::descriptor` for `Self::Diagnose`, change `properties` from `json!({})` to `json!({"domain": string})` (keeping `required: json!([])` and `additionalProperties: false`).
3. **MCP handler (`crates/vibe-mcp/src/tools/workflow/read.rs`):**
   - Update `struct Diagnose`:
     ```rust
     #[derive(Deserialize)]
     #[serde(deny_unknown_fields)]
     struct Diagnose {
         #[serde(default, deserialize_with = "present")]
         domain: Option<PathBuf>,
     }
     ```
   - In `run` for `ReadTool::Diagnose`:
     - Decode `Diagnose { domain }`.
     - If `let Some(path) = &domain`, run `check_path(grant, path)?`, then `let domain_str = path.to_str().ok_or(UnsafePath)?;`.
     - Call `vibe_workflow::diagnose::diagnose_held_domain(root, domain_str)` and serialize with `serde_json::to_value`.
4. **MCP skill template (`crates/vibe-mcp/src/skill_template.md`):**
   - Update `- **`workflow_diagnose()`**` to `- **`workflow_diagnose(domain?)`**`.
5. **Strict sweep & new test (`crates/vibe-mcp/tests/strict_arguments_sweep.rs`):**
   - In `strict_arguments_sweep`'s `match name` for `workflow_*` tools, add `"workflow_diagnose" => "domain",`.
   - Add test `workflow_diagnose_accepts_domain_and_refuses_escape` (with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-096#MCP-WORKFLOW-TOOLS")]`): verify `workflow_diagnose({"domain": "."})` succeeds returning 1 domain (`"."`), `workflow_diagnose({"domain": "../escape"})` returns `WF-UNSAFE-PATH`, and `workflow_diagnose({"domain": null})` returns invalid arguments naming `"domain"`.
6. **Spec update (`vibevm/vibespecs/common/PROP-096-mcp-prompts-and-external-migration.xml`):**
   - In `#MCP-WORKFLOW-TOOLS`, document that `workflow_diagnose` accepts optional `domain` (mirroring `vibe workflow diagnose --domain`) and rejects workspace escapes with `WF-UNSAFE-PATH`.

## Tempting Overreach (Not in this entry)

- Do NOT modify `crates/vibe-cli` or `crates/vibe-workflow` (CLI parity belongs to `WDP-05b`).
