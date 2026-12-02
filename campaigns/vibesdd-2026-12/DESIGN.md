# VIBESDD-PLATFORM: design decisions

Planned at commit `017ef2917e019173874339b512025eea01e443d2` (2026-12-02).
This file holds every decision the lead has already made. Spec authors,
decomposers, skeptics, and revisers read it together with `PROP-086`..`PROP-092`
and the updated `PROP-071`, `PROP-078`, `PROP-079`, `PROP-080`, `PROP-081`,
`PROP-084` under `vibevm/vibespecs/common/`. Executors never read this file:
every entry repeats every sentence it needs.

Authority order: **normative text (`PROP-*`) > `DESIGN.md` > `PLAN.md` >
`entries/*.md`**. Where a PROP is more precise than this file, the PROP wins.

---

## 1. Vocabulary

| Term | Exact Meaning |
|---|---|
| local change | A native `change.toml` with `origins = []` (zero external package origins) created via `vibe change new --title "..."` without `--from`. |
| bound change | A native `change.toml` with one or more captured external `[[origins]]` (via `--from`, now repeatable). |
| review view | The single read-only `vibe-change-review/1` evaluation rendered by `vibe change review` (`diff` alias) and MCP `change_review` from `plan_fold` (`FoldEvaluation`), supporting terminal, JSON, and Markdown PR comment output. |
| merge-target replay | Evaluating a change's `delta.toml` + original pins in memory against a specified Git ref (`--against <git-ref>`) without mutating the working tree or checking out branches. |
| coverage state | One of four exact states per expected requirement address (`S-4`): `target-missing-from-map`, `present-no-verifies-edge`, `edge-present-run-not-observed`, `verified-observed`. |
| authored process | A declarative TOML process definition (`process.toml`, schema 1) authored inside a flow package or project (`PROP-084#PROCESS-AUTHORED-FILES`), specifying ordered artifacts and optional read-only gates (`PROP-084#PROCESS-GATES`). |
| flow bootstrap | A declarative create-only `[bootstrap]` file list inside a `kind = "flow"` package instantiated via `vibe flow bootstrap <pkg> [--plan-only]` or `vibe init --from-flow <pkg>` with zero-overwrite collision refusal. |
| `specdoc/5` | Reversible native Markdown converter recipe in `vibe-specdoc` supporting `kind`, `key`, `label`, ordered `<relates>`, and existing `<status .../>`/`@status:stage/state` with exact `unit_digest` parity against XML. |
| reverse context (`S-1`) | Lookup from an arbitrary phrase or `file:line` (`vibe where` / MCP `where_context`) back to `spec://`, owning package, layer, and editable source path. |
| compat check (`S-3`) | Pre-publish comparison of public spec units against a previous release (`vibe registry check-compat` + `vibe-publish` pre-gate) flagging removed anchors without tombstones or changed unit kinds. |

Words NEVER used as data values inside entries: `blocked`, `deferred`,
`accepted`.

---

## 2. Foundation decisions (`VSDD-FOUNDATION` — `PROP-086`, `PROP-071`, `PROP-080`)

### F-1. Default `group` in every `vibe init`
- Precedence for project `group`:
  1. explicit `--group <GROUP>` CLI flag;
  2. interactive prompt when stdin/stdout is TTY and `--group` omitted (pre-filled with `[init].default_group` if set, else `local.<slug>`);
  3. `[init].default_group` in `~/.vibe/settings.toml` (`InitConfig` adds `#[serde(default)] pub default_group: Option<String>` while retaining `deny_unknown_fields`);
  4. deterministic fallback `local.<slug>` where `<slug>` is the lowercase `[a-z0-9-]` normalized directory/project name (leading non-alpha prefixed `p-`, empty fallback `local.project`).
- Every newly initialized project has `project.group = Some(...)` so `vibe units`, `vibe requirements`, `vibe change`, and `vibe check` work immediately at minute 0.
- Existing tests asserting `project.group.is_none()` (`crates/vibe-cli/tests/cli_lifecycle_presets.rs`, `crates/vibe-cli/tests/lifecycle_commissioning/world.rs`, etc.) are updated explicitly to assert the new default `group` contract; `vibe-core/src/manifest/project/tests.rs` continues testing that manually-parsed manifests without `group` still round-trip cleanly (backward compatibility for existing repos).
- Fix stale `--with-skill` prose in `crates/vibe-cli/src/cli.rs` and `crates/vibe-cli/src/commands/show/config.rs` to `--what both` (matching live `vibe mcp install --help`).

### F-2. `vibe spec new` and `vibe spec fmt`
- `vibe spec new <relative-path> --title <TITLE> [--format xml|md] [--kind req|principle|design|prop|guide] [--id <ID>] [--path <PROJECT>] [--json]`
  - Resolves `<relative-path>` under the project specs root (`vibevm/vibespecs/`), rejecting path traversal or absolute paths.
  - Create-only: if the target file already exists, refuse with exit code 1 and code `target-exists` without touching bytes.
  - Writes canonical `specdoc/4` XML (or `specdoc/5` Markdown when `--format md`) with root `<title id="root">...</title>` (and optional initial top-level section if `--id` is supplied).
- `vibe spec fmt [--check] [--allow-comment-loss] [--path <PROJECT>] [--json] <PATHS...>`
  - Parses each spec file (`xml` or `md`) and emits through the canonical writer (`to_xml` / `to_markdown`).
  - Before rewriting an XML file, runs `xml_annotations::observe_annotated_xml` to detect XML comments that would be dropped; if comments exist and `--allow-comment-loss` is not set, refuses with code `format-would-drop-comments` and lists comment locations.
  - With `--check`: writes nothing; exits 0 if all files are byte-identical to canonical output, exits 1 listing noncanonical files otherwise.

### F-3. Local changes in `PROP-071` (`origins = []` + repeatable `--from`)
- `ChangeManifest` (`crates/vibe-core/src/manifest/change/mod.rs` & `validation.rs`):
  - `Wire.origins` gains `#[serde(default)]` (omitted or `origins = []` parses cleanly as a local change with zero external origins).
  - `validation.rs` removes `"at least one captured origin required"` while preserving duplicate-origin refusal and full validation of every present origin.
  - Normative `intent` AND `acceptance` rows remain mandatory (`PROP-071#CHANGE-DOCUMENT-ROLES`); Track S / small changes simply write a concise 2-line `acceptance.md`.
  - Existing bound `change.toml` files (with `origins.len() >= 1`) produce **byte-identical** `ChangeManifest::identity` hashes to `1.0.13`.
  - `vibe change new --title <TITLE> [--from <PKG>]... [--slug <SLUG>] [--id <ID>] [--path <PROJECT>] [--json]`: `--from` changes from required `String` to `Vec<String>` (0, 1, or N). Creates `change.toml`, `intent.md`, `acceptance.md` ONLY (lazy `delta.toml` and `work.toml` — never pre-created empty).
  - Local changes (`origins.is_empty()`): `vibe change check` reports `origin_freshness = "none"` (not error); `vibe change rebase` without origins exits cleanly with diagnostic `no-origins-to-rebase`; `vibe change ask` without `--about` records an unbound local question cleanly.

### F-4. Universal `vibe change op` constructor (`PROP-086` + `PROP-080`)
- Command: `vibe change op <SUBCOMMAND> --change <ID> [--pin] [--path <PROJECT>] [--json]`
- Subcommands:
  - `add`: `--target <spec://...#ID>` `--parent <spec://...[#ID]>` (fragmentless for top-level document parent!) `--title <TITLE>` `[--kind req|scenario|principle|prop|design|guide]` `[--key <KEY>]` `[--label <LABEL>]...` `[--body <TEXT> | --body-file <PATH>]` `[--relates <VERB>=<URI>]...`
  - `retext`: `--target <spec://...#ID>` `[--body <TEXT> | --body-file <PATH>]` (safe default for wording edits; preserves children & metadata!)
  - `replace`: `--target <spec://...#ID>` (`--from-current` to pre-seed payload from live unit, or `--body`/`--body-file`/`--payload-file <PATH>`) `[--title <TITLE>]` `[--kind ...]` `[--key ...]` `[--label ...]`
  - `remove`: `--target <spec://...#ID>` `[--reason <TEXT>]` `[--heir <spec://...#ID>]`
  - `rename`: `--target <spec://...#ID>` `--to-key <KEY>` (preserves title per `PROP-080#OPERATION-RENAME`; NO `--to-title`!)
  - `move`: `--target <spec://...#ID>` `--parent <spec://...[#ID]>`
- Mechanics:
  - Writes canonical `payload/op-<id>.xml` via `vibe_specdoc::to_xml` using collision-free monotonic/unique op IDs (`op-001`, `op-002`, ... or `--op-id <ID>` validated against `op-[a-z0-9-]{1,40}`).
  - Updates `delta.toml` via compare-and-swap (reads pre-write SHA-256 of `delta.toml`, writes temp file + renames after verifying unchanged preimage; refuses with `concurrent-manifest-edit` on race; cleans orphan payload on failure).
  - With `--pin`: delegates strictly to `vibe_core::manifest::change::delta::pin::plan_delta_pins` (writes `absent` for `add`, live `unit_digest` for other ops); without `--pin`, leaves `base` omitted until explicit `vibe change pin`.

---

## 3. Review, Replay & Coverage decisions (`VSDD-REVIEW` — `PROP-087`)

### R-1. In-memory Step-7 preview in `plan_fold`
- `crates/vibe-requirements/src/change/fold/plan.rs` adds in-memory round-trip verification (`emit(&source.doc, source.form) == source.bytes` for every touched native source document) so `vibe change apply --plan-only` and `vibe change review` surface `fold-would-reformat` **before** attempting `apply`.
- `FoldPlan` / `vibe-fold-plan/1` keeps full backward compatibility; `fold-would-reformat` appears in operation outcome/diagnostics during dry-run just as during apply.

### R-2. Unified Review Engine (`vibe-change-review/1`)
- New module `crates/vibe-requirements/src/change/review/` producing `ChangeReviewReport` (`protocol = "vibe-change-review/1"`):
  - `change`, `target_ref` (`"working-tree"` or `<git-ref>`), `aggregate_freshness`, `writable_preview` (bool from in-memory step-7 check),
  - `operations`: per-op `{ id, class, target, parent, freshness, outcome, code, base_pin, current_digest, planned_digest, diff_mode ("two-way"|"three-way"|"absent"), pinned_base_status ("resolved-git"|"unavailable"), before_text, after_text, pinned_base_text, unified_diff }`,
  - `affected_addresses` and `new_addresses` (explicit list for `S-4`),
  - `would_drop`, `open_questions` (all unanswered questions in `change.toml`), `coverage` (optional `S-4` rows), `diagnostics`.
- **Honest 3-way resolution:** When an op has `base = "sha256:..."`, attempt read-only lookup of a matching Git blob for the target document in repo history (bounded search over `HEAD` + merge-base + recent commits; if found and `unit_digest` equals `base_pin`, emit `diff_mode = "three-way"` with `pinned_base_text`; otherwise emit `diff_mode = "two-way"` and `pinned_base_status = "unavailable"` — NEVER fabricate historical text from a digest!).
- CLI: `vibe change review <ID> [--against <GIT-REF>] [--with-coverage] [--format text|json|markdown] [--path <PROJECT>]` (`vibe change diff` registered as `visible_alias = "diff"` on `review`).
- MCP: `change_review` (`{ id: string, against?: string, with_coverage?: bool, format?: "json"|"markdown" }`).

### R-3. Merge-Target Integration Replay (`--against <git-ref>`)
- New module `crates/vibe-requirements/src/change/replay.rs`:
  - Uses read-only `git rev-parse --verify <ref>` + `git ls-tree` + `git cat-file blob` (zero working-tree mutation, zero checkout, zero index touch!) to load the baseline specs tree of `<git-ref>` into an in-memory `DocumentSet`.
  - Runs `plan_fold` of the change's `delta.toml` (with its original pins!) against that in-memory target `DocumentSet`.
  - Works on BOTH open AND already-locally-closed changes (`--against <git-ref>` reads `delta.toml` even if `closure.toml` exists!) so CI can validate a branch PR after local fold.
  - Also exposed on `vibe change check --against <git-ref>` and `vibe change review --against <git-ref>`.

### R-4. Projected + Post-Fold `S-4` Coverage (`vibe coverage` + MCP `coverage_query`)
- New module `crates/vibe-requirements/src/coverage.rs`:
  - Accepts either `--change <ID>` (enumerating `affected_addresses ∪ new_addresses` from `FoldEvaluation` so pre-fold targets are ALWAYS in the denominator!) OR `--prefix <spec://...>` (from baseline `vibe units`).
  - Joins each expected address against `specmap.json` (`implements` and `verifies` edges via `vibe-trace`) AND optional observed test-run evidence file (nextest/cargo test evidence record if present, else `not-observed`).
  - Every expected address gets one exact `coverage_state`:
    1. `target-missing-from-map` (address absent from current `specmap.json` — e.g. pre-fold or unindexed);
    2. `present-no-verifies-edge` (in `specmap.json`, zero incoming `verifies` edges);
    3. `edge-present-run-not-observed` (has `verifies` edge(s), no current test-run observation for HEAD);
    4. `verified-observed` (has `verifies` edge(s) + matching passing run observation with commit/run ID).
  - Never uses bare `lacks:verifies` without an explicit expected-address denominator!
  - Protocol: `vibe-coverage-report/1`.
  - CLI: `vibe coverage [--change <ID> | --prefix <URI>] [--evidence <PATH>] [--json] [--path <PROJECT>]`.
  - MCP: `coverage_query` (`{ change?: string, prefix?: string, evidence?: string }`).

---

## 4. Process, Gates & Flow Bootstrap decisions (`VSDD-PROCESS` — `PROP-088`, `PROP-084`)

### P-1. Authored Processes (`PROP-084#PROCESS-AUTHORED-FILES`)
- File: `process.toml` (`schema = 1`), discovered in this precedence order:
  1. explicit `process = "<name>"` in project `vibe.toml` or change `[metadata].process` resolved against project `vibevm/vibespecs/processes/<name>.toml` then installed `kind = "flow"` packages declaring `[[process]]` (`name`, `path`);
  2. default built-in `native` / `spec-driven` / `core` (100% backward compatible when no authored process is declared).
- Schema validates unique artifact IDs, cycle-free `needs`, valid literal/tree `patterns` (reusing `PROP-084#PATTERN-FORMS`), and optional `[[gate]]` rules.

### P-2. Read-Only Gates (`PROP-084#PROCESS-GATES`)
- Gates NEVER alter `artifact.state` (`done`/`ready`/`waiting` remains strictly file presence per `PROP-084#ARTIFACT-STATES`).
- Instead, `ProcessStatus` adds optional `gates: Vec<GateObservation>` (`{ id, kind, status: "satisfied"|"unsatisfied"|"not-applicable", detail }`), supporting 4 deterministic read-only gate kinds:
  - `no-open-questions` (checks `change.toml` questions have answers);
  - `non-empty-artifact` (checks named artifact's matched file has non-whitespace body beyond title/boilerplate);
  - `pins-fresh` (checks `delta.toml` operations are all `fresh`);
  - `review-recorded` (checks a review/approval note file matches a literal pattern).
- Protocol: `vibe-process-status/1` when no gates exist (100% backward compatible!), `vibe-process-status/2` (adding `gates` array) when `--with-gates` is passed or authored process declares gates.

### P-3. MCP `process_status`
- `crates/vibe-mcp/src/tools/process_status.rs` (`{ change: string, with_gates?: bool }`) calling `vibe_requirements::process::process_status` directly. Registered in `default_tools()`, `skill_template.md`, and `tools_oracle.rs`.

### P-4. Generic Flow Bootstrap (`[bootstrap]` + `vibe flow bootstrap` + `vibe init --from-flow`)
- In `vibe.toml` of any `kind = "flow"` package (`crates/vibe-core/src/manifest/package/`):
  ```toml
  [bootstrap]
  files = [
    { source = "bootstrap/principles.xml", target = "vibevm/vibespecs/principles.xml" },
  ]
  ```
- Validator checks `PackageKind::Flow`, no path traversal in `source` or `target`, every `source` exists inside the package, unique `target` paths.
- `vibe flow bootstrap <pkg> [--plan-only] [--path <PROJECT>] [--json]`:
  - Reads installed package's `[bootstrap]` entries;
  - Previews exact files to create (`--plan-only` writes nothing);
  - Create-only: refuses with `target-exists` if ANY target path already exists in the consumer project (never overwrites user files; atomic all-or-nothing check before writing).
- `vibe init [NAME] --from-flow <PKG> [--group <G>] [--offline] [--registry <PATH>]`: runs `init` (with default `group` per F-1), declares `<PKG>` in `vibe.toml`, installs it, and runs its `[bootstrap]` create-only copy.

---

## 5. System Inspectors & Facade decisions (`VSDD-INSPECTORS` — `PROP-089`, `PROP-079`)

### I-1. Code-Edge Tombstone Diagnostics (`PROP-079#TOMBSTONE-IS-REPORTED-NOT-FOLLOWED`)
- Extend `core-ai-native-specmap` (`SpecUnit` gains optional `tombstone_heir: Option<String>` populated from `status="spec/void" ref="..."` / `status="impl/void" ref="..."` in `xmlspec/doc.rs` + `specmap.jtd.json` → regenerate via `xtask codegen`) and `index.rs::build_with_scanner` emits a structured warning/diagnostic `code-edge-to-tombstone` naming `(file, line, symbol, uri, heir)` whenever a `#[spec(...)]` edge points at a `void` unit — NEVER silently redirecting the edge to `heir`.
- `vibe-check` surfaces `code-edge-to-tombstone` in its trace/unit check output with fix hint naming the `heir`.

### I-2. `S-2` Completion in `vibe tree --json`
- Extend `crates/vibe-workspace/src/tree/model.rs` (`StaticContribution` gains `content_sha256: String` and `hash12: String` computed from exact segment bytes; `BootTree` gains `renamed_anchors: Vec<RenamedAnchor>` collected from tombstones with `heir` across scanned specs). Additive JSON fields preserve `package-tree.schema.v1` compatibility.

### I-3. `S-1` Reverse Context Inspector (`vibe where` + MCP `where_context`)
- New module `crates/vibe-workspace/src/where_ctx.rs`:
  - Two query modes:
    1. `vibe where "<phrase>"` — searches compiled static boot lane (`decompile_static`) + INDEX sources + project spec units for exact/case-insensitive phrase matches, returning all matching owners `{ spec_uri, package, version, layer ("project"|"dependency"|"personal"|"override"), editable_source_path, lane_offset, snippet }` (explicitly reporting multiple hits when ambiguous, and `not-found` when absent).
    2. `vibe where <path>:<line>` — resolves either a compiled lane file (`STATIC.xml`/`STATIC.md`) via `EmbedSpan`/`StaticContribution` OR a source code file via `specmap.json` `CodeItem`/`Edge` spans back to governing `spec://` addresses and editable sources.
  - Protocol: `vibe-where-report/1`.
  - MCP tool: `where_context` (`{ query: string, limit?: integer }`).

### I-4. `S-3` Pre-Publish Anchor Compatibility (`vibe registry check-compat` + `vibe-publish`)
- New module `crates/vibe-publish/src/compat.rs`:
  - Compares current package's public units (`vibe_facts::units::collect_units`) against a previous baseline version (`--against <version|path>` or latest installed/registry version).
  - Classifies every public anchor delta:
    - `removed-without-tombstone` (**Error**): anchor existed in previous release, missing in candidate, no `void` tombstone present;
    - `kind-changed` (**Error**): anchor's `UnitKind` changed between releases;
    - `removed-with-tombstone` (**Info**): properly tombstoned with `heir`;
    - `added` (**Info**): new public anchor.
  - CLI: `vibe registry check-compat --against <PREV> [--path <PKG>] [--json]` (exit 1 on any Error).
  - Wired as a pre-publish check in `crates/vibe-publish/src/orchestrator.rs` (bypassable only via explicit `--allow-breaking-anchors`).

### I-5. Categorized 6-Question `vibe --help`
- Use Clap `help_heading` on `Command` variants in `crates/vibe-cli/src/cli/command.rs` to organize the 81+ commands into clear groups, placing **"Everyday SDD & Inspection (6 Questions)"** at the very top (`where`, `change`, `review`/`diff`, `coverage`, `process`, `units`, `explain`, `select`, `tree`, `why`, `check`), followed by `Project & Spec Authoring`, `Packages & Registry`, `Agents & MCP`, `Workspaces & Boot`, and `Advanced / Plumbing`. Zero existing command names or aliases break!

---

## 6. Reversible `specdoc/5` Native Markdown (`VSDD-SPECDOC5` — `PROP-090`, `PROP-078`, `PROP-081`)

### M-1. Grammar (`CONVERTER_RECIPE = "specdoc/5"`)
- Heading metadata attributes on Markdown headings use a single unambiguous brace block extending existing `{#ID}` syntax:
  ```markdown
  ## Payout Idempotency {#PAYOUT-IDEMPOTENCY kind=req key="Payout idempotency" label="domain:payments"}
  @status:spec/done
  @relates:refines spec://org.acme/ledger/principles#NO-DOUBLE-CHARGE
  @relates:references spec://org.acme/ledger/specs/ledger#BALANCE-LEDGER
  ```
- Rules:
  - Existing `{#ID}` headings without extra attributes remain 100% unchanged and byte-compatible!
  - `key="..."` supports internal spaces and escaped quotes (`\"`, `\\`); `label="..."` may repeat (`label="a:b" label="c:d"`).
  - `@status:stage/state` (and optional `ref="spec://..."` on void tombstones: `@status:spec/void ref="spec://...#HEIR"`) reuses the existing `vibe-specdoc` Markdown status convention (NO HTML comments!).
  - `@relates:<verb> <spec://uri#frag>` lines appear immediately after optional `@status:...` in exact preserved order; closed verbs `references|refines|supersedes|serves`.
  - `unit_digest` of a parsed `specdoc/5` Markdown section is **bit-for-bit identical** to the `unit_digest` of the equivalent `specdoc/4` XML section (`vibe-unit-digest-v1`).
- `convert_xml` / `classify_projection` now converts XML with model attributes + `<relates>` to `specdoc/5` Markdown losslessly!

### M-2. Readers, Slots & Fold Parity
- `vibe-facts` (`crates/vibe-facts/src/units.rs` & `report.rs`) reads kinded units and requirement rows from BOTH XML and `specdoc/5` Markdown sources (amending `PROP-078#KINDED-SECTIONS-READ-XML-DIRECTLY` in place).
- `vibe-check` (`unit_model`, `unit_links`) validates kinded units and relations in BOTH XML and `specdoc/5` Markdown.
- `vibe-workspace` (`vibedeps/derived/dialect.rs`) lifts `MARKDOWN-TARGET-REFUSES` for lossless `specdoc/5` lowering (amending `PROP-081#MARKDOWN-TARGET-REFUSES` in place), keeping strict refusal only if an unsupported construct cannot round-trip.
- `vibe-requirements` native `fold` supports `specdoc/5` Markdown baseline targets cleanly (applying XML payload operations into the `Section` pivot and emitting canonical `specdoc/5` Markdown with byte-stability verification!).

---

## 7. Canonical Package & Docs/Evals decisions (`VSDD-PACKAGE` — `PROP-091`; `VSDD-DOCS-EVALS` — `PROP-092`)

### K-1. `org.vibevm.world/vibesdd/v1.0.14`
- Manifest (`kind = "flow"`, `min_vibe_version = "1.0.14"`):
  - `[requires.packages]`: `org.vibevm.world/git-practices` (exact pin)
  - `[recommends]`: `packages = ["org.vibevm.world/multi-user-planning@1.0.13"]`
  - `[boot_snippet]`: compact `≤ 500` tokens (core 5 axes, zero-bypass baseline rule, skill router pointing to exact 5 skill names & MCP tools)
  - `[bootstrap]`: create-only starter assets (`principles.xml` empty with XML comment guidance; sample norms live separately under `examples/`, never active baseline!)
  - `[[process]]`: `name = "vibesdd"`, `path = "vibevm/vibespecs/processes/vibesdd.toml"` (artifacts `intent`, `acceptance`, `delta`, `work` + gates `no-open-questions`, `non-empty-artifact`, `pins-fresh`)
  - 5 `[[skill]]` declarations (all self-contained with any referenced templates under each skill's own `references/` tree so `vibe-agent-projection` closure passes with 0 unresolved refs!):
    1. `vibesdd-change` — start local/bound change, conditional clarification (only on material unknowns), author ops via `vibe change op` + `--pin`;
    2. `vibesdd-build` — implement code + tests + `#[spec(...)]`, check `vibe coverage`, explicit interrupted-session **Resume** recipe;
    3. `vibesdd-review-fold` — `vibe change review --format markdown`, `--against main` integration replay, two-step stale/child reconciliation, explicit `apply` & `close`;
    4. `vibesdd-inspect` — unified 5-axis change + project health report (`review`, `coverage`, `process status`, `where`, `tree`, `check`);
    5. `vibesdd-adopt` — safe brownfield (**observe → domain-owner promote → `vibe spec new` + delta**, valid outcome: *no norm yet*) + **Process Neon Mode 1/2** optional planning guide for large/Track L campaigns (referencing outward from private `steward/plan.toml` to repo `chg-*`).

### K-2. Executable Lessons & Evals (`PROP-092`)
- Executable tutorial page `vibevm/vibepacks/org.vibevm.core/vibevm-docs/v1.0.13/vibevm/vibespecs/start/vibesdd-first-hour.xml` with `>= 8` isolated `<example id="..." fixture="...">` blocks + `examples/<fixture>/example.toml` fixtures, verified by `vibe doc check --examples` asserting **nonzero matched count (`>= 8`)** and `0` skipped/failed/differ.
- 12-case deterministic eval corpus under `fixtures/vibesdd-evals/` (including `B vs C` identical-binary ablation fixtures, blind-reviewer XML vs `vibe change review --format markdown` fixtures, 50k-style brownfield bug-vs-promise fixture, and 2-branch Git merge-replay fixture).
- 10 end-to-end Rust acceptance trials in `crates/vibe-cli/tests/trial_vibesdd.rs`.

---

## 8. Closed list of new diagnostic / refusal codes

Additive to `POLYGLOT-PLATFORM`'s existing list (`DESIGN.md §12` of `polyglot-platform-2026-11`):

`code-edge-to-tombstone`, `concurrent-manifest-edit`, `format-would-drop-comments`,
`kind-changed`, `no-origins-to-rebase`, `process-cycle`, `process-unknown`,
`removed-without-tombstone`, `replay-target-not-found`.

All thiserror enums in gated crates cite `violates REQ spec://… ; fix: …`.

---

## 9. Canonical sources vs projections

| Canonical Source | Projection / Generated Artifact | Who updates projection |
|---|---|---|
| `vibevm/vibespecs/common/PROP-*.xml` | `specmap.json` | Lead only (`xtask specmap`) |
| `schemas/*.jtd.json` + `core-ai-native-specmap/schemas/specmap.jtd.json` | `crates/vibe-wire/src/generated/**`, `core-ai-native-specmap/src/generated/**` | Entry runs `xtask codegen` (needs `tools/jtd-codegen/jtd-codegen`) |
| `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.14/**` | consumer `vibedeps/` & `.vibe/skills/` | `vibe install` / `vibe skill install` |
| `CLAUDE.md` | `AGENTS.md`, `GEMINI.md` | Lead sync (never parallel entries) |

---

## 10. Rules every entry must respect

- Every check runs through `bash tools/cargo-test-ran.sh` (fails before work, passes after).
- Every Rust source file under `src/` stays `< 600` lines (`conform.toml`, `max_file_lines`).
- In gated crates (35 gated crates per `conform.toml`): zero `unwrap`/`expect` in production code; compiled doctest on every public item in `src/lib.rs` and every public trait; every new file starts with `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-0NN#<FACT>")`; public functions carry `#[spec(implements = "...")]`; thiserror messages cite `spec://`.
- A fact changes `spec/done` → `impl/done` ONLY in the entry that makes ALL of it true (and that entry includes the PROP file in `Write`).
- `specmap.json` is NEVER regenerated by an executor (lead-only step on `main`).
- Adding a new top-level CLI command updates `Command` (`crates/vibe-cli/src/cli/command.rs`), `TOP_LEVEL_COMMANDS`, `crates/vibe-cli/src/command_progress.rs`, and `composition.rs` (entries writing shared CLI files declare `"Entries that write <file> run one after another."`).
- Adding a new MCP tool updates `crates/vibe-mcp/src/tools.rs`, `crates/vibe-mcp/src/skill_template.md`, and `crates/vibe-mcp/tests/tools_oracle.rs`.
- CLI integration tests use `vibe_test_support::UserScratch`.
- Shared `CARGO_TARGET_DIR` is used during builds; never rely on stale binaries.

---

## 11. Code layout of new modules

Parallel decomposers MUST use these exact paths (child modules may be added below a listed file for the 600-line budget; never relocate a listed item):

### 11.1 Preparatory 600-line budget splits & shared-file serialization (`F0-026`, `F0-017`)
Before adding new commands/tools/fields to near-full files (`command_progress.rs` 600 lines, `vibe-mcp/src/tools.rs` 600 lines, `vibe-specdoc/src/md_in.rs` 592 lines, `vibe-specdoc/src/doc.rs` 586 lines, `vibe-core/src/manifest/package.rs` 584 lines, `vibe-cli/src/main.rs` 542 lines):
- First entry of `VSDD-FOUNDATION` (`VSDD-FOUNDATION-PREP-1`) performs behavior-preserving splits of `command_progress.rs`, `main.rs` dispatch, and `vibe-mcp/src/tools.rs` so all downstream CLI/MCP registrations stay well under 600 lines.
- `VSDD-SPECDOC5-GRAMMAR-1` owns `vibe-specdoc/src/doc.rs` (`Section.label: Vec<String>`) and splits `md_in.rs` cleanly into `md_attrs.rs` + `md_in/` children.
- `VSDD-PROCESS-BOOTSTRAP-1` owns `vibe-core/src/manifest/package.rs` (`[bootstrap]` & `[[process]]` wire/validation in child modules).
- All entries touching `command.rs`, `main.rs`, `command_progress.rs`, `composition.rs`, `vibe-mcp/src/tools.rs`, `skill_template.md`, `tools_oracle.rs`, or `vibe-dialect/src/diagnostic.rs` MUST declare `"Entries that write <file> run one after another."`

### 11.2 Critical F0-reconciled architectural contracts (bind ALL decomposers)
- **Multi-label XML (`F0-001`):** `Section.label` is `Vec<String>`. XML emits ONE `label="..."` attribute with space-separated tokens (order & duplicates preserved; 0/1-label bytes & `unit_digest` identical to today). Markdown `specdoc/5` and CLI `--label` remain repeatable.
- **Acyclic Provider Inversion (`F0-002`):** `vibe-requirements` defines `TraceCoverageProvider` trait (`crates/vibe-requirements/src/coverage/provider.rs`) and `vibe-workspace` defines `CodePositionProvider` trait (`crates/vibe-workspace/src/where_ctx/provider.rs`); `vibe-trace` implements both (`crates/vibe-trace/src/providers.rs`); `vibe-cli` and `vibe-mcp` inject them. `vibe-requirements` and `vibe-workspace` NEVER depend on `vibe-trace`.
- **Per-Change Exclusive Delta Lock (`F0-003`):** `crates/vibe-core/src/manifest/change/delta/lock.rs` provides an RAII exclusive lock (`delta.lock` via `OpenOptions::create_new(true)`) shared by `change op` AND `change pin`; op IDs are allocated under the lock, payloads use `payload/<op-id>.xml` (refusing pre-existing payload files, `F0-039`), pin edits happen in memory before one atomic write, and failure cleans ONLY temp files created by that invocation.
- **Specmap Tombstone Wire + Vendor Sync + `/5` MD Scanner (`F0-004`, `F0-012`):** `core-ai-native/v1.0.13/schemas/specmap.jtd.json` adds optional `tombstone: { heir?: string }` on `SpecUnit` (present even for void-without-heir) and optional `edge_context: { symbol, uri, heir? }` on `Warning`; regenerate canonical generated code AND mirror/sync into `rust-ai-native-lang/v1.0.13/crates/vendor/core-ai-native-specmap` (which host `Cargo.toml` compiles), AND update its `mdspec/lines.rs::parse_heading` to parse `specdoc/5` `{#ID ...}` headings so XML and MD produce identical URIs in host `specmap`.
- **Foldable Starter `principles.xml` & Sample Norms (`F0-005`, `F0-031`):** Starter `principles.xml` is pure canonical title-only XML with ZERO XML comments (passes `vibe spec fmt --check` and folds cleanly on first pinned `add`). Sample norms live in package-root `examples/` outside the scanned specs root.
- **Tree `v2` Schema (`F0-006`, `F0-034`):** `package-tree.schema.v1.json` (`additionalProperties: false`) stays 100% unchanged; `vibe tree --json --schema-version 2` emits `v2` (`Boot` with `renamed_anchors` storing full `{ old_uri, heir_uri, document }` successor rows, and `StaticContribution` with `content_sha256` + `hash12`).
- **Shared Pure Step-7 Preflight (`F0-008`):** `crates/vibe-requirements/src/change/fold/preflight.rs` runs same-form byte-stability checks on retained source bytes for every document a plan would write, returning `writable_preview: "checked-ok" | "checked-refused" | "unchecked-refused-plan"`; shared by `apply`, `--plan-only`, `review`, and `replay`.
- **Replay Snapshot & Closed Changes (`F0-007`, `F0-032`, `F0-033`):** `replay.rs` resolves `<git-ref>` ONCE to a pinned commit OID, loads that OID's baseline layout via `git ls-tree`/`git cat-file` only, and keeps the current branch's open or closed `delta.toml` + payloads separate; `check --against <ref> <id>` requires an explicit native change ID and places `target_ref` + `target_oid` on the row.
- **Authored Process & Native Role Selector (`F0-014`, `F0-015`, `F0-016`, `F0-027`):** `vibe-dialect/src/process.rs` keeps its module path with child modules (`authored.rs`, `gates.rs`) and uses `Cow<'static, str>`. Authored `process.toml` supports `role = "intent"|"acceptance"|"work"` (exclusive with `patterns`) for native changes; implicit selection uses built-ins without file lookup, explicit selection resolves `project > installed flow > built-in`; `[bootstrap]` adds optional `default_process = "<name>"` written by `init --from-flow` into `[project].process`.
- **`specdoc/5` Reserved-Prefix Escaping (`F0-020`):** Ordinary body lines starting with `@status:`, `@relates:`, or `\@` are escaped with a leading backslash `\` in `specdoc/5` Markdown emission and unescaped on parse (fenced code blocks untouched), ensuring truly lossless `XML → MD → XML` round-trip.
- **Filesystem Containment (`F0-019`):** `spec new`, `spec fmt`, `flow bootstrap`, authored `process.toml`, and MCP `coverage_query` `--evidence` enforce canonical root containment (no symlinks escaping root, normalized ancestor/duplicate collision checks, rollback only this invocation's newly created files). `spec new` reuses `canonical_doc_path` to catch logical `.xml`/`.md` and slug collisions (`F0-018`).
- **6-Question `vibe --help` (`F0-024`):** Keep one nested `vibe change review` (`diff` alias); put a crisp 6-question quick-guide header block at the top of `vibe --help` (`after_help`/`before_help`), and group all actual top-level `Command` variants under clean Clap `help_heading` categories.
- **Comment Line Spans (`F0-040`):** `vibe spec fmt` uses `xml_annotations/comments.rs::xml_comment_spans` for exact `(file, line)` reporting of repeated comments, and `observe_annotated_xml` for loss classification.

### 11.3 Module path table

| Item | Exact File Path |
|---|---|
| `InitConfig::default_group` | `crates/vibe-core/src/user_config/init.rs` |
| Project default group resolution | `crates/vibe-cli/src/commands/init/root_role.rs` |
| `vibe spec new`, `vibe spec fmt` | `crates/vibe-cli/src/cli/spec.rs`, `crates/vibe-cli/src/commands/spec/{mod.rs,new.rs,fmt.rs}` |
| Local `origins = []` in `ChangeManifest` | `crates/vibe-core/src/manifest/change/{mod.rs,validation.rs}` |
| `vibe change op` builder & CAS writer | `crates/vibe-core/src/manifest/change/delta/author.rs`, `crates/vibe-requirements/src/change/op.rs`, `crates/vibe-cli/src/commands/change/op.rs` |
| In-memory step-7 preview | `crates/vibe-requirements/src/change/fold/plan.rs` |
| Unified review engine (`vibe-change-review/1`) | `crates/vibe-requirements/src/change/review/{mod.rs,diff.rs,git_base.rs,render.rs}` |
| Merge-target replay (`--against <git-ref>`) | `crates/vibe-requirements/src/change/replay.rs` |
| `S-4` projected + post-fold coverage | `crates/vibe-requirements/src/coverage.rs`, `crates/vibe-cli/src/commands/coverage.rs`, `crates/vibe-mcp/src/tools/coverage_query.rs` |
| `vibe change review` (`diff` alias) & MCP `change_review` | `crates/vibe-cli/src/commands/change/review.rs`, `crates/vibe-mcp/src/tools/change_review.rs` |
| Authored `process.toml` & read-only gates (`PROP-084`) | `crates/vibe-dialect/src/process/{mod.rs,authored.rs,gates.rs}`, `crates/vibe-requirements/src/process.rs` |
| MCP `process_status` | `crates/vibe-mcp/src/tools/process_status.rs` |
| `[bootstrap]` manifest & `vibe flow bootstrap` | `crates/vibe-core/src/manifest/package/bootstrap.rs`, `crates/vibe-workspace/src/bootstrap.rs`, `crates/vibe-cli/src/commands/flow.rs` |
| Code-edge tombstone diagnostics (`PROP-079`) | `vibevm/vibepacks/org.vibevm.ai-native/core-ai-native/v1.0.13/schemas/specmap.jtd.json`, `.../crates/core-ai-native-specmap/src/{xmlspec/doc.rs,index.rs}`, `crates/vibe-check/src/checks/unit_links.rs` |
| `S-2` segment hashes & renamed anchors | `crates/vibe-workspace/src/tree/{model.rs,artifacts.rs}` |
| `S-1` reverse context (`vibe where` + MCP `where_context`) | `crates/vibe-workspace/src/where_ctx.rs`, `crates/vibe-cli/src/commands/where_cmd.rs`, `crates/vibe-mcp/src/tools/where_context.rs` |
| `S-3` pre-publish anchor compat (`vibe registry check-compat`) | `crates/vibe-publish/src/compat.rs`, `crates/vibe-publish/src/orchestrator.rs`, `crates/vibe-cli/src/commands/registry/compat.rs` |
| Categorized 6-question `vibe --help` | `crates/vibe-cli/src/cli/command.rs` |
| `specdoc/5` Markdown grammar & conversion | `crates/vibe-specdoc/src/{lib.rs,md_in.rs,md_out.rs,md_attrs.rs,convert.rs}` |
| `specdoc/5` readers, slots & fold | `crates/vibe-facts/src/{units.rs,report.rs}`, `crates/vibe-check/src/checks/unit_model.rs`, `crates/vibe-workspace/src/vibedeps/derived/dialect.rs`, `crates/vibe-requirements/src/change/fold/apply.rs` |
| Canonical `vibesdd` flow package | `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.14/**` |
| Executable lesson & evals | `vibevm/vibepacks/org.vibevm.core/vibevm-docs/v1.0.13/vibevm/vibespecs/start/vibesdd-first-hour.xml`, `fixtures/vibesdd-evals/**`, `crates/vibe-cli/tests/trial_vibesdd.rs` |
