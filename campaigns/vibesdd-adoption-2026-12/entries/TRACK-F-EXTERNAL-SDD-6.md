# TRACK-F-EXTERNAL-SDD-6

Planned at commit `04a7a88ee48c460d3547cbfea075ed0f06b4e653`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** A signed, root-confined promotion request names one current product selection independently of confirmation.

**Write.** `crates/vibe-workflow/src/tracks/import_dialect.rs`, `crates/vibe-workflow/src/tracks/selection.rs`, `crates/vibe-workflow/src/trust.rs`, `crates/vibe-cli/src/cli/workflow.rs`, `crates/vibe-cli/src/commands/workflow/mod.rs`, `crates/vibe-cli/src/commands/workflow/promotion.rs`, `crates/vibe-workflow/src/diagnose.rs`, `crates/vibe-cli/tests/promotion_request.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test promotion_request selection_is_bound_to_the_preview -- --exact`

**Depends on.** TRACK-F-EXTERNAL-SDD-1, WF-DIAGNOSE-CLI

**Read first.** `crates/vibe-dialect/src/registry.rs` (recipe, area); `crates/vibe-dialect/src/recipe.rs` (LoweringRecipe, Lowered, UnitOrigin, SourceTree); `crates/vibe-dialect/src/openspec/archive.rs` (archived_changes); `crates/vibe-dialect/src/speckit/mod.rs` (SpecKit14, AREA); `crates/vibe-dialect/tests/openspec_archive.rs` (SESSION, SHORTEN); `crates/vibe-dialect/tests/speckit_requirements.rs` (SPEC); `crates/vibe-workflow/src/diagnose.rs` (consumer domain report); `vibevm/vibespecs/common/PROP-096-mcp-prompts-and-external-migration.xml` (TRACK-F-DIALECT-BRIDGE).

**Spec.** spec://org.vibevm.core/vibevm/common/PROP-096#TRACK-F-DIALECT-BRIDGE.

**Decisions already made.** Up to 500 authored lines, 600 per Rust file; reuse M1 trust, no new signing authority, fail closed. Keep product confirmation and selection as separate frames. Use full-URI specmark scope/implements/verifies, fmt, clippy -D warnings, no new conform findings.

**Tests and steps.**
1. Selection ingress (also used by R-2 and MIG): first `vibe --json workflow --path . diagnose` consumes the F-1 mapping file or R-1 cohort observations read-only. Then `vibe --json workflow --path . start --track import --creation-key pilot --control-level yolo --request requests/import.json` (use `--track adopt` and `requests/adopt.json` for R). Unlike ACK this works without an existing session. Only this explicitly supplied file is read; held relative regular files, closed schema `schema=1, action=promote, domain, target, selection` (JSON keys; domain project-relative directory, target full native URI). `selection` null means unanswered; otherwise `{locator,origin_space,preview_sha256,subject_revision,answer,rationale,signer_id,signature_hex}`. Require an affirmative explicit product answer naming the exact live mapping or chosen behavior, authenticated **independently of gate confirmation**: Ed25519 over compact canonical UTF-8 JSON array `["vibe-workflow-selection-v1",project_binding,track,domain,target,locator,origin_space,preview_sha256,subject_revision,answer,rationale]` under M1 fixed TrustStore (reuse verified key lookup and signature primitive; no decision-frame substitution). `project_binding` is the local selection-specific checkout binding defined below; `subject_revision` null only for a no-commit preview. No agent-inferred answer, unsigned string, stored receipt or path-as-authority. Recompute preview and match bytes before any store allocation. Invalid/missing/stale/unselectable answer -> `WF-MISSING-SELECTION` first; valid answer but no setup -> `WF-PREREQUISITE-MISSING` next. Never initialize implicitly; after separate enrollment/target commit redo preview and obtain a fresh selection. Test missing, ambiguous and historical selection under yolo with all prerequisites and immutable snapshots, and selected-but-unenrolled separately.
2. Project binding in no-manifest/no-commit state: use a local, nonportable SHA-256 of the canonical held checkout root identity for selection (not a remote, display name or path from the request). Diagnose returns this hash, subject revision/null and canonical preview SHA-256; hash only the ordered candidate/evidence projection, not its containing envelope. Use that same root binding after enrollment; distinct workspaces require separately signed selections. Do not copy private absolute paths or signer secrets into the sidecar. In paired test roots sign each actual request independently. Minimal unanswered request (for a selected request replace null with the signed selection object specified in step 1):
```json
{"schema":1,"action":"promote","domain":"openspec","target":"spec://org.acme/demo/domain#Idle_timeout","selection":null}
```
3. Test unsigned/mismatched and verified-but-unenrolled branches through the real CLI; no allocation or changes on either refusal. Keep the fully configured supported-track success assertion in F-2/R-2; do not freeze an unsupported-track result into this selection-only test. Validate the F fixtures here; R-2 supplies the corresponding adopt projection. No fact flip.

**Not in this entry.** Activating Import or Adopt, staging changes, or issuing a gate receipt.

**Size budget (authored lines).** 165 binding/strict request, 75 trust adapter, 80 CLI routing, 150 tests; count tests, fixtures and host scaffold. Hard ceiling 500.

Entries that write crates/vibe-workflow/src/tracks/import_dialect.rs run one after another.
Entries that write crates/vibe-workflow/src/tracks/selection.rs run one after another.
Entries that write crates/vibe-workflow/src/trust.rs run one after another.
Entries that write crates/vibe-cli/src/cli/workflow.rs run one after another.
Entries that write crates/vibe-cli/src/commands/workflow/mod.rs run one after another.
Entries that write crates/vibe-cli/src/commands/workflow/promotion.rs run one after another.
Entries that write crates/vibe-workflow/src/diagnose.rs run one after another.
Entries that write crates/vibe-cli/tests/promotion_request.rs run one after another.
