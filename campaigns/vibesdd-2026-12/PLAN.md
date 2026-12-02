# VIBESDD-PLATFORM: maximal native Spec-Driven Development on VibeVM

Planned 2026-12-02 at `017ef2917e019173874339b512025eea01e443d2`. This is the
planner's map. Executors never read it; they receive self-contained entries in
`entries/*.md` linked from `plan.toml`. The contract is `CONTRACT-01.md`, the
decisions are in `DESIGN.md`, and the normative text is in
`vibevm/vibespecs/common/PROP-086`..`PROP-092` (plus in-place amendments to
`PROP-071`, `PROP-078`, `PROP-079`, `PROP-080`, `PROP-081`, `PROP-084`).

## Where it stands in the roadmap

```
VIBEVM-ROADMAP
  NST                     accepted
  ADVANCED-ARCHITECTURE   accepted (base package control, change read/write, trace)
  POLYGLOT-PLATFORM       accepted (universal model, codec, fold, dialects, process status)
  VIBESDD-PLATFORM        this campaign: maximal native SDD, review/replay, specdoc/5,
                          authored processes, S-1..S-4 inspectors, org.vibevm.world/vibesdd
  VIBEVM-IDE-MVP          terminal IDE on the base
  VIBEVM-PLATFORM         targets, images, cluster, the AI OS
```

## Milestones (7 phases, clean dependency DAG)

Sizes: `S` < 150 changed lines, `M` < 500, `L` < 1500. Group/phase nodes carry
**no** plan-level dependencies; execution order is carried exclusively by entry
dependencies (`Process Neon §7 Rule 3`).

### 1. `VSDD-FOUNDATION`: identity, local changes, spec creation/formatting & universal `change op`

Normative text: `PROP-086`, plus in-place amendments to `PROP-071` and `PROP-080`.
Entry-level cross-milestone seams (`F0-017`, `F0-026`): `VSDD-FOUNDATION-PREP` splits near-600-line shared CLI/MCP files first; `VSDD-FOUNDATION-SPEC-NEW` and `VSDD-FOUNDATION-SPEC-FMT` Markdown parity entries depend on `VSDD-SPECDOC5-GRAMMAR`, and multi-label XML payload entries of `VSDD-FOUNDATION-CHANGE-OP` depend on `VSDD-SPECDOC5-GRAMMAR` (`Section.label: Vec<String>`).

| Capability | Size | Core | Owner |
|---|---|---|---|
| VSDD-FOUNDATION-PREP | M | Behavior-preserving splits of near-600-line shared dispatch/registry files (`command_progress.rs`, `main.rs`, `vibe-mcp/src/tools.rs`) before parallel command/tool registrations (`F0-026`). | `crates/vibe-cli`, `crates/vibe-mcp` |
| VSDD-FOUNDATION-INIT | M | Every `vibe init` gets a valid default `group` (`--group` → `[init].default_group` → `local.<slug>`) and legacy `group.is_none()` tests are updated; stale `--with-skill` CLI prose fixed. | `crates/vibe-core`, `crates/vibe-cli` |
| VSDD-FOUNDATION-SPEC-NEW | M | `vibe spec new <path> --title "..." [--format xml\|md]` creates an addressable canonical baseline spec document (create-only, refuses overwrite on collision). | `crates/vibe-specdoc`, `crates/vibe-cli` |
| VSDD-FOUNDATION-SPEC-FMT | M | `vibe spec fmt [--check] <paths...>` formats specs through the canonical writer (`to_xml` / same-form writer), reports comment-loss warnings before rewriting, and checks byte-stability. | `crates/vibe-specdoc`, `crates/vibe-cli` |
| VSDD-FOUNDATION-LOCAL-CHANGE | M | `PROP-071` allows `origins = []` (0, 1, or N `--from`), `vibe change new --title "..."` works without `--from` while keeping normative `intent` + `acceptance`, and golden corpora + tests pass. | `crates/vibe-core`, `crates/vibe-requirements`, `crates/vibe-cli`, `formats/` |
| VSDD-FOUNDATION-CHANGE-OP | L | Universal `vibe change op <add\|replace\|retext\|remove\|rename\|move>` constructs `delta.toml` + canonical `payload/*.xml` for all 6 kinds + plain, `key`/`label`, safe `retext` default, `replace --from-current`, atomic CAS + collision-free payload IDs, explicit `--pin` delegating to `plan_delta_pins`. | `crates/vibe-core`, `crates/vibe-requirements`, `crates/vibe-cli` |

### 2. `VSDD-REVIEW`: unified review view, step-7 dry-run, Git merge-target replay & `S-4` projected coverage

Normative text: `PROP-087`. Uses capabilities `VSDD-FOUNDATION-LOCAL-CHANGE` and `VSDD-FOUNDATION-CHANGE-OP`.

| Capability | Size | Core | Owner |
|---|---|---|---|
| VSDD-REVIEW-STEP7-PREVIEW | M | `plan_fold` / `vibe change apply --plan-only` simulates step-7 byte-stability (`fold-would-reformat`) in memory so a green preview guarantees a writable baseline unless concurrent drift occurs. | `crates/vibe-requirements` |
| VSDD-REVIEW-DIFF-ENGINE | L | `vibe-requirements::change::review` computes `vibe-change-review/1` over `FoldEvaluation`: 2-way `current → proposed`, Git-blob 3-way `pinned-base → current → proposed` (when digest matches, else `base text unavailable`), affected/new addresses, refusals, `would_drop`, open questions. | `crates/vibe-requirements` |
| VSDD-REVIEW-REPLAY | L | `--against <git-ref>` loads the target Git revision's baseline tree read-only (via `git show`/`git ls-tree` in isolation, zero checkout mutation) and replays `delta.toml` + original pins against that merge target to detect semantic lost updates across branches. | `crates/vibe-requirements`, `crates/vibe-cli` |
| VSDD-REVIEW-COVERAGE-S4 | L | `S-4` projected + post-fold coverage evaluator (`vibe coverage` + MCP `coverage_query`) joins expected addresses (from `FoldEvaluation` or baseline query) against `specmap` edges and observed test runs, returning 4 explicit states over an explicit denominator. | `crates/vibe-requirements`, `crates/vibe-trace`, `crates/vibe-cli`, `crates/vibe-mcp` |
| VSDD-REVIEW-CLI-MCP | M | `vibe change review <id>` (`vibe change diff` alias) with `--json`, `--format markdown` (PR view), `--against <ref>`, plus MCP `change_review` sharing the exact `vibe-change-review/1` model. | `crates/vibe-cli`, `crates/vibe-mcp` |

### 3. `VSDD-PROCESS`: declarative authored processes, gates, MCP `process_status` & generic flow bootstrap

Normative text: `PROP-088`, plus in-place amendment to `PROP-084`.

| Capability | Size | Core | Owner |
|---|---|---|---|
| VSDD-PROCESS-AUTHORED | L | `PROP-084#PROCESS-AUTHORED-FILES`: declarative process TOML schema (`process.toml` in flow packages or project), validated cycle-free artifact graphs, discovery & resolution alongside built-in `native`/`spec-driven`/`core`. | `crates/vibe-dialect`, `crates/vibe-requirements` |
| VSDD-PROCESS-GATES | M | `PROP-084#PROCESS-GATES`: declarative read-only gate observations (open questions, non-empty artifact content check, pinned freshness, explicit review record) reported separately from `done/ready/waiting` file presence in `vibe-process-status/2` (preserving `v1` compat when no gates declared). | `crates/vibe-dialect`, `crates/vibe-requirements`, `crates/vibe-cli` |
| VSDD-PROCESS-MCP | S | MCP tool `process_status` wrapping `vibe_requirements::process::process_status` with strict CLI/MCP JSON parity and oracle coverage. | `crates/vibe-mcp` |
| VSDD-PROCESS-BOOTSTRAP | L | Generic flow starter bootstrap: `[bootstrap]` declarative create-only asset list in `kind = "flow"` manifests + `vibe flow bootstrap <pkg> [--plan-only]` + `vibe init --from-flow <pkg>` with preview and zero-overwrite collision refusal. | `crates/vibe-core`, `crates/vibe-workspace`, `crates/vibe-cli` |

### 4. `VSDD-INSPECTORS`: code-edge tombstones, `S-2`, `S-1`, `S-3` & categorized 6-question `--help`

Normative text: `PROP-089`, plus in-place completion of `PROP-079#TOMBSTONE-IS-REPORTED-NOT-FOLLOWED`. No dependency on other milestones.

| Capability | Size | Core | Owner |
|---|---|---|---|
| VSDD-INSPECTORS-TOMBSTONE-CODE | M | `core-ai-native-specmap` + `vibe check` report code edges (`#[spec(...)]`) targeting a `void` tombstone unit along with its `heir` without silently following (`PROP-079#TOMBSTONE-IS-REPORTED-NOT-FOLLOWED`). | `vibepacks/org.vibevm.ai-native/core-ai-native`, `crates/vibe-check` |
| VSDD-INSPECTORS-S2-TREE | M | Complete `S-2` in `vibe tree --json`: add per-segment hashes (`sha256` / `hash12`) and renamed-anchor table to `StaticContribution` / tree artifact model while keeping `package-tree.schema.v1` backward compatible. | `crates/vibe-workspace`, `crates/vibe-cli` |
| VSDD-INSPECTORS-S1-WHERE | L | `S-1` reverse context inspector (`vibe where "<phrase>"` / `vibe where <file:line>` + MCP `where_context`) over `tree::artifacts` + `specmap`, returning `spec://`, package, layer, editable source path, and explicit ambiguity/unknown diagnostics. | `crates/vibe-workspace`, `crates/vibe-trace`, `crates/vibe-cli`, `crates/vibe-mcp` |
| VSDD-INSPECTORS-S3-COMPAT | L | `S-3` pre-publish anchor compatibility check (`vibe registry check-compat` + pre-publish gate in `vibe-publish`) comparing public units against previous published version, flagging removed anchors without tombstones or changed unit kinds. | `crates/vibe-facts`, `crates/vibe-publish`, `crates/vibe-cli` |
| VSDD-INSPECTORS-HELP | M | Categorized `vibe --help` surfacing the 6 human questions first and grouping all 81+ commands cleanly by domain without breaking existing command names or aliases. | `crates/vibe-cli` |

### 5. `VSDD-SPECDOC5`: full reversible `specdoc/5` native Markdown

Normative text: `PROP-090`, plus in-place amendments to `PROP-078` and `PROP-081`. No dependency on other milestones.

| Capability | Size | Core | Owner |
|---|---|---|---|
| VSDD-SPECDOC5-GRAMMAR | L | `CONVERTER_RECIPE = "specdoc/5"` in `vibe-specdoc`: parse and emit `kind`, `key` (spaces/quotes escaped cleanly), `label`, ordered `<relates verb="..." ref="..."/>`, and existing `<status .../>`/`@status:stage/state` in native Markdown with exact `unit_digest` parity against XML. | `crates/vibe-specdoc` |
| VSDD-SPECDOC5-CONVERSION | M | Update `convert_xml` / `classify_projection` so `XML ↔ Markdown` with model attributes and relations round-trips losslessly (`ByteStable` / `IrStableLoss`-free on supported constructs) and preserves existing Markdown files unchanged. | `crates/vibe-specdoc` |
| VSDD-SPECDOC5-READERS | L | Extend `vibe-facts` and `vibe-check` (`unit_model`, `unit_links`) so native `specdoc/5` Markdown files contribute `req`/`scenario`/`principle` rows and units identically to XML (`PROP-078`). | `crates/vibe-facts`, `crates/vibe-check` |
| VSDD-SPECDOC5-SLOTS-FOLD | L | Lift `MARKDOWN-TARGET-REFUSES` where `specdoc/5` is lossless in `vibe-workspace` slot materialization and update native `fold` (`vibe-requirements`) so Markdown baselines fold, pin, format, and round-trip identically to XML. | `crates/vibe-workspace`, `crates/vibe-requirements` |

### 6. `VSDD-PACKAGE`: canonical `org.vibevm.world/vibesdd` `v1.0.14` flow package

Normative text: `PROP-091`. Entry-level capability seams: `VSDD-FOUNDATION-LOCAL-CHANGE`, `VSDD-FOUNDATION-CHANGE-OP`, `VSDD-REVIEW-CLI-MCP`, `VSDD-REVIEW-COVERAGE-S4`, `VSDD-PROCESS-AUTHORED`, `VSDD-PROCESS-GATES`, `VSDD-PROCESS-BOOTSTRAP`, `VSDD-INSPECTORS-S1-WHERE`, `VSDD-INSPECTORS-S2-TREE`.

| Capability | Size | Core | Owner |
|---|---|---|---|
| VSDD-PACKAGE-CORE | M | `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.14/` manifest (`kind = "flow"`, `requires` `git-practices`, `recommends` `multi-user-planning`, `[bootstrap]` with canonical title-only comment-free `principles.xml` + `default_process = "vibesdd"`; sample norms in package-root `examples/` outside scanned specs root), compact boot snippet (`≤500` tokens), `PROTOCOL.xml`, `AUTHORING-GUIDE.xml`, declarative `process.toml`. | `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.14/` |
| VSDD-PACKAGE-SKILLS | L | Five surgical projected skills inside `org.vibevm.world/vibesdd/v1.0.14/vibevm/vibespecs/skills/`: `vibesdd-change`, `vibesdd-build` (with Resume protocol + `--evidence`), `vibesdd-review-fold` (with integration replay + real child-accounting), `vibesdd-inspect`, `vibesdd-adopt` (strict observe → owner-promote brownfield + Process Neon Mode 1/2 Track L), all passing `vibe-agent-projection` closure and `vibe check`. | `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.14/` |

### 7. `VSDD-DOCS-EVALS`: executable lessons, 12-case + blind-reviewer evals & 10 acceptance trials

Normative text: `PROP-092`. Needs prior milestones (entry-level deps on capability IDs).

| Capability | Size | Core | Owner |
|---|---|---|---|
| VSDD-DOCS-LESSON | M | Executable "First Hour on VibeSDD" tutorial page in `vibevm/vibepacks/org.vibevm.core/vibevm-docs/v1.0.13/vibevm/vibespecs/start/vibesdd-first-hour.xml` with isolated `<example id="..." fixture="...">` blocks + `examples/<fixture>/example.toml`, verified by `vibe doc check --examples` asserting nonzero matched count (`>= 8`, 0 skipped). | `vibevm/vibepacks/org.vibevm.core/vibevm-docs/v1.0.13/` |
| VSDD-DOCS-EVALS | M | Deterministic 12-case + blind-reviewer eval corpus & runner contract (`B vs C` identical-binary ablation, XML vs Review View blind reviewer fixture, 50k-style brownfield bug-vs-promise fixture, two-branch merge-replay fixture). | `crates/vibe-cli/tests/`, `fixtures/vibesdd-evals/` |
| VSDD-DOCS-TRIALS | L | End-to-end Rust acceptance trial suite `crates/vibe-cli/tests/trial_vibesdd.rs` running all 10 campaign acceptance trials against the real `vibe` binary. | `crates/vibe-cli/tests/` |

## Ten Acceptance Trials (Done Criteria)

| # | Trial | Expected Observable Result |
|---|---|---|
| 1 | `vibe init myproj --from-flow org.vibevm.world/vibesdd` (offline local registry) | Working `group` set automatically, empty `principles.xml`, starter domain doc via `vibe spec new`, `vibe units` & `vibe check` pass on minute 0 without manual TOML edits |
| 2 | Full local change lifecycle (`change new` with 0 origins → `change op add` + `--pin` → `change review --format markdown` → `apply` → `close`) | Deterministic canonical XML, review view shows before/after + step-7 pass, fold & closure succeed |
| 3 | Pre-fold & post-fold `S-4` coverage (`vibe coverage` + MCP `coverage_query`) | Distinctly reports `target-missing-from-map`, `present-no-verifies-edge`, `edge-present-run-not-observed`, and `verified-observed` on seeded fixtures; never false-green |
| 4 | Two-branch parallel Git merge replay (`vibe change review --against main`) | Branch A and Branch B both fold locally; replaying B's delta against post-A `main` detects `stale-base` even when Git would cleanly merge unrelated paragraphs |
| 5 | Two-step stale + child-unaccounted recovery | First preview reports `stale-base`; after targeted reconciliation & refresh, second preview reports `child-unaccounted` + structured `would_drop`; nothing written on refusal |
| 6 | Declarative process & gates (`PROP-084` + MCP `process_status`) | `vibe process status` and MCP `process_status` return byte-identical JSON observing `vibesdd`'s authored `process.toml` and open-question gate separately from file presence |
| 7 | `S-1` / `S-2` / `S-3` / code-edge tombstones | `vibe where` locates source + layer; `vibe tree --json` includes segment hashes & renamed anchors; `vibe registry check-compat` refuses removed anchor without tombstone; `specmap` reports code edge to `void` tombstone with `heir` |
| 8 | Full reversible `specdoc/5` native Markdown parity | Markdown spec with `kind`/`key`/`label`/`<relates>`/`@status` yields identical `unit_digest` to XML, appears in `vibe units`/`requirements`, passes `vibe check`, and folds cleanly |
| 9 | `org.vibevm.world/vibesdd` package closure & brownfield non-adoption | `vibe skill` projection passes closure with 0 unresolved refs; brownfield observation without owner promotion writes 0 baseline `impl/done` requirements |
| 10 | Executable First Hour lesson (`vibe doc check --examples`) | Nonzero matched examples (`>= 8`), 0 differ, 0 failed, 0 skipped |

## Lead-only steps (never inside executor entries)

- Regenerating `specmap.json` on `main` (`CARGO_MANIFEST_DIR=xtask xtask specmap`).
- Syncing mirrored root instruction files if touched.
- Publishing packages or pushing git commits (owner gates).
