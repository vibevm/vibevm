# Worker Packet — Wave 3a (`USD-06`: Cross-Edition CLI Witnesses & Slot Tamper Hygiene)

`##subagent-quiet-clause` — Do NOT run the full 145k session boot lane. Read ONLY this packet and the exact files named below.

## Pinned Baseline & Branch
- Worktree: `/data/orca/workspaces/vibevm/vibevm-builder-6`
- Branch: `usd/USD-06` checked out from `b810532a2` (`main` with `USD-01..05` merged).
- Verify `git rev-parse --short HEAD` equals `b810532a2` before editing.

## Exact Files Authorized to Read
1. `campaigns/unified-specdoc-dialects-2026-12/CONTRACT.md`
2. `campaigns/unified-specdoc-dialects-2026-12/PLAN.md`
3. `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml`
4. `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml`
5. `vibevm/vibespecs/common/PROP-083-speckit-dialect.xml`
6. `crates/vibe-cli/tests/common/mod.rs`
7. `crates/vibe-cli/tests/cli_unified_specdoc_consumers.rs`
8. `crates/vibe-cli/tests/cli_facts_declared.rs`
9. `crates/vibe-cli/tests/cli_facts_selected.rs`
10. `crates/vibe-dialect/tests/openspec_vibe_specdoc.rs`
11. `crates/vibe-dialect/tests/speckit_vibe_specdoc.rs`
12. `crates/vibe-workspace/src/where_ctx/dialect.rs`
13. `crates/vibe-facts/src/located.rs`
14. `crates/vibe-facts/src/sync/dialect_sync.rs`

## Authorized Write Area
- `crates/vibe-cli/tests/cli_unified_specdoc_e2e.rs` (NEW, `< 600` physical lines)
- `crates/vibe-cli/tests/cli_facts_declared.rs` (`< 600` physical lines)
- `crates/vibe-cli/tests/cli_facts_selected.rs` (`< 600` physical lines)

*(If any E2E witness exposes a genuine product defect outside these 3 test files, pause and use `orca orchestration ask` with the exact reproduction and proposed minimal fix rather than editing outside scope unannounced.)*

## Required Deliverables

### 1. Cross-Edition Subprocess E2E Witness Suite (`crates/vibe-cli/tests/cli_unified_specdoc_e2e.rs`)
Attach `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#UNIFIED-SPECDOC-IN-DIALECTS");` at module top and test real `vibe` subprocess invocations (`common::UserScratch`) across:

1. **`openspec_rich_facts_where_sync_coverage_and_fold_across_overlay_worktrees`**:
   - Set up an Overlay Stealth (`--process-mode openspec --stealth --stealth-specs overlay`) target Git repo + separate Vibe host dir, plus a second linked Git worktree (`git worktree add --detach`).
   - Author `openspec/specs/session/spec.md` with:
     - Extra H2 `## Architecture {#arch kind=contract key="session.arch"}` containing `@fact:ARCH_TOKEN Session tokens are opaque 256-bit values. @impl/done`
     - `### Requirement: Idle timeout` with leading preamble `@status:spec/done` and `@relates:depends spec://org.acme/demo/openspec/session#arch`, modal normative sentence, `@fact:IDLE_CLOCK Idle timers use monotonic clocks. @impl/done`, and `@fact/code:IDLE_SCHEMA` bound to a fenced SQL block, followed by `#### Scenario: Idle expiry`.
   - Give the second linked worktree extra leading blank/comment lines so its physical line numbers differ by a known delta (e.g., +3 lines).
   - Run `vibe dialect check` and `vibe dialect sync` on both checkouts:
     - Assert `vibe where spec://org.acme/demo/openspec/session#IDLE_CLOCK --json` and `#IDLE_SCHEMA --json` on EACH checkout resolve `state == "unique"`, `editable_source_path` pointing to THAT checkout's `openspec/specs/session/spec.md`, and `authored_lines` matching the **exact physical body fact lines** (strictly greater than the `### Requirement: Idle timeout` heading line, and shifted by the exact delta in worktree 2!).
   - Run `vibe facts sync --write` on the primary checkout:
     - Assert `spec.toml` records `#ARCH_TOKEN = "impl/done"`, `#Idle_timeout = "spec/done"`, and `#IDLE_CLOCK = "impl/done"`.
     - Run `vibe check` (`--vibe-dir` / `--source-dir`) and assert exit 0 (`0` errors).
   - Write a Rust file in the target checkout with `#[spec(verifies = "spec://org.acme/demo/openspec/session#IDLE_CLOCK")]` and assert `vibe coverage --prefix spec://org.acme/demo/openspec/session#IDLE_CLOCK --json` reports `edge-present-run-not-observed` on `#IDLE_CLOCK`.
   - Author an OpenSpec change `openspec/changes/tighten-idle/` (`proposal.md` + `specs/session/spec.md` with `## MODIFIED Requirements` updating `### Requirement: Idle timeout` to keep `@fact:IDLE_CLOCK ... @impl/done` and add `@fact:IDLE_AUDIT Audit events record session expiry reason. @spec/done`):
     - Run `vibe change pin tighten-idle`, `vibe change apply tighten-idle`, `vibe dialect sync`, `vibe facts sync --write`, and `vibe check` — assert every step exits 0, the folded `openspec/specs/session/spec.md` preserves `@fact:IDLE_CLOCK` and `@fact:IDLE_AUDIT`, and `spec.toml` now includes `#IDLE_AUDIT = "spec/done"`.

2. **`speckit_rich_facts_where_sync_and_check_end_to_end`**:
   - Set up a SpecKit 1.4 project (`--process-mode speckit`, either Normal or Overlay Stealth) with `specs/001-checkout/spec.md` and `specs/001-checkout/plan.md`:
     - Non-structural heading `### Operational Risks {#op-risks kind=risk}` with `@fact:RISK_RETRY Idempotent retries never double-charge. @spec/done`.
     - Structural `### User Story 1 - Fast Checkout (Priority: P1)` (untouched upstream heading!).
     - Structural `- **FR-001**: System MUST persist payment intents atomically. @status:impl/done` with an indented continuation `@fact/code:FR001_DDL` + indented fenced SQL block.
     - `plan.md` heading `## Latency Budget {#latency kind=invariant}` with `@fact:P99_BUDGET Checkout P99 stays under 150ms. @impl/done`.
   - Run `vibe dialect check`, `vibe dialect sync`, `vibe facts sync --write`, and `vibe check` — assert all exit 0.
   - Assert `vibe where` (`--json`) on `#RISK_RETRY`, `#FR001_DDL`, and `#P99_BUDGET` returns `state == "unique"` with exact physical authored file paths (`spec.md` vs `plan.md`) and exact physical body line spans (`authored_lines[0] >=` actual body line, never 1).
   - Assert `spec.toml` contains `#RISK_RETRY`, `#FR-001`, and `#P99_BUDGET` with their authored statuses.

### 2. Read-Only CAS Hardlink Tamper Helper (`cli_facts_declared.rs` & `cli_facts_selected.rs`)
- `vibe install` materializes `vibedeps/` slot files as read-only (`0444`) CAS hardlinks, so direct `fs::write(slot_file, ...)` in tamper-refusal tests panics with `PermissionDenied` before reaching the refusal assertion (and would corrupt shared CAS blobs if writable).
- Add a tiny helper in `cli_facts_declared.rs` and `cli_facts_selected.rs` (e.g. `fn tamper_slot_file(path: impl AsRef<std::path::Path>, bytes: impl AsRef<[u8]>)`) that calls `let _ = fs::remove_file(path.as_ref()); fs::write(path, bytes).unwrap();` and use it for the in-slot tamper writes (`cli_facts_declared.rs` lines ~210, 219, 243, 302, 326; `cli_facts_selected.rs` line ~250 when `path` may already exist as a read-only link). Do NOT weaken any assertion.

## Mandatory Gates Before `worker_done`
1. `cargo fmt --all -- --check`
2. Every touched `.rs` file strictly `< 600` physical lines (`wc -l`).
3. `TMPDIR=/tmp cargo test --locked -p vibe-cli --test cli_unified_specdoc_e2e --test cli_unified_specdoc_consumers --test cli_spec_annotate_skill --test cli_facts --test cli_facts_declared --test cli_facts_selected` (ALL 6 test binaries 100% PASS, 0 failures!).
4. `TMPDIR=/tmp cargo run --locked -p xtask -- fs-guard check` (0 stale, 0 violations) and `TMPDIR=/tmp cargo run --locked -p xtask -- conform check` (0 new).
5. Commit cleanly on `usd/USD-06` with a Conventional Commit message (`test(cli): verify cross-edition SpecDoc consumers and CAS slot tamper hygiene`), ZERO AI attribution (`Co-authored-by` forbidden), and NO `git push`. Then call `orca orchestration worker_done`.
