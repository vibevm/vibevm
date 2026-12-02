# VIBESDD-PLATFORM: campaign contract

`VIBEVM-ROADMAP` holds this campaign as the successor to `POLYGLOT-PLATFORM`
(accepted at `017ef2917`) and `ADVANCED-ARCHITECTURE`. `ADVANCED-ARCHITECTURE`
and `POLYGLOT-PLATFORM` built the spec VM (universal unit model, reversible
address codec, tombstones, transactional overlay fold, OpenSpec/Spec Kit
dialects, read-only process status, coexistence). This campaign builds the
**maximal native Spec-Driven Development platform (`VibeSDD`)** on top of that
VM — designed to author `vibevm` itself and Google's Antigravity harness.

- **Owner direction (2026-12-02 — Product Freeze, maximal strategy).**
  1. Choose the coolest, cleanest, strongest engineering option across all ten
     audit forks (`D-1`..`D-10`), even when it requires substantial work such
     as updating legacy tests or extending core formats.
  2. Ship the full maximal version — do not cut corners or defer high-value
     capabilities that make daily development and review dramatically stronger.
  3. Decompose cleanly through Process Neon v1.3 Mode 2 (normative specs →
     Stage F0 System Skeptic → Decompose → Entry Skeptic → Entry Reviser →
     mechanical validation → `plan.toml`), then execute via external
     `vibevm-builder[-N]` peers (`claude/fable`, profile `cc2`, `--keep-open`).
  4. Never invoke native subagents.

- **Frozen Decisions (`D-1`..`D-10`, verbatim authority from Mode 1 Audit):**
  1. **`D-1` Identity & `vibe init`:** Package coordinate is
     `org.vibevm.world/vibesdd` (`kind = "flow"`). Every `vibe init` receives a
     valid reverse-DNS `group` by default (`--group` → `[init].default_group`
     in `~/.vibe/settings.toml` → deterministic `local.<slug>`), updating
     legacy `project.group.is_none()` tests so every newly initialized project
     immediately supports `vibe units`, `vibe requirements`, `vibe change`, and
     `vibe check`.
  2. **`D-2` Generic bootstrapping (zero double-shipping):** Methodology and
     starter assets live in packages (`org.vibevm.world/vibesdd`), never
     duplicated in Rust. The kernel provides two generic primitives:
     `vibe spec new <path> --title "..."` (create-only canonical spec document,
     XML & Markdown) and `vibe flow bootstrap <pkg> [--plan-only]` (plus
     `vibe init --from-flow <pkg>`) reading a declarative create-only starter
     manifest from any `kind = "flow"` package with preview and collision
     refusal.
  3. **`D-3` Adaptive change + declarative processes & gates:** One adaptive
     `change` in the kernel (no hardcoded Rust track enum), keeping mandatory
     normative `intent` + `acceptance` (`PROP-071`) with lazy `delta.toml` and
     `work.toml`, PLUS full `PROP-084#PROCESS-AUTHORED-FILES` and
     `PROCESS-GATES` so flow packages declare adaptive processes and optional
     gates observed identically by `vibe process status` and MCP
     `process_status`.
  4. **`D-4` Honest projected `S-4` coverage:** Pre-fold and post-fold coverage
     evaluator (`vibe coverage` + MCP `coverage_query`) combining
     `FoldEvaluation` planned addresses, `specmap` edges, and observed test
     runs over an explicit expected-address denominator with four distinct
     states (`target-missing-from-map`, `present-no-verifies-edge`,
     `edge-present-run-not-observed`, `verified-observed`).
  5. **`D-5` True Git merge-target integration replay:** `vibe change check
     --against <git-ref>` and `vibe change review --against <git-ref>` replay
     `delta.toml` + original pins in memory against any target Git revision in
     isolation, catching semantic lost updates across branches that folded
     locally and would merge textually in Git.
  6. **`D-6` Unified Review View over `plan_fold`:** `vibe change review <id>`
     (`vibe change diff` alias) + MCP `change_review` (`vibe-change-review/1`)
     rendering one canonical read-only report across terminal, `--json` (CI),
     MCP, and `--format markdown` (GitHub PR): in-memory step-7 byte-stability
     check, honest 2-way `current → proposed` + Git-blob 3-way when
     recoverable (else `base text unavailable`), `would_drop`, open questions,
     projected `S-4` coverage, and `--against <ref>` integration status.
  7. **`D-7` Explicit norm promotion:** Starter `principles.xml` is empty
     (examples live outside active baseline); brownfield `vibesdd-adopt`
     separates observed behavior from owner-promoted contract (never
     auto-promoting legacy bugs to `impl/done`).
  8. **`D-8` Both Review View AND full reversible `specdoc/5` native Markdown:**
     Ship canonical XML (`specdoc/4`) + `vibe spec fmt [--check]` (with
     comment-loss detection) + `vibe change review --format markdown`, AND
     implement full reversible `specdoc/5` native Markdown (`kind`, `key`,
     `label`, ordered `<relates>`, `<status .../>`/`@status:stage/state`, exact
     `unit_digest` parity) across `vibe-specdoc`, `vibe-facts`, `vibe-check`,
     `vibe-workspace`, and native `fold` (`PROP-078`, `PROP-081`).
  9. **`D-9` Local `PROP-071` (`origins = []`) + universal `vibe change op`:**
     Allow 0, 1, or N `--from` origins in `PROP-071` (keeping bound files 100%
     byte-compatible, `vibe >= 1.0.14` local contract + golden corpora); build
     universal `vibe change op <add|replace|retext|remove|rename|move>`
     supporting all 6 `UnitKind`s + plain, `key`/`label`, safe `retext`
     default, `replace --from-current`, collision-free payload IDs + atomic CAS
     manifest writes, explicit `--pin` delegating to `plan_delta_pins`, no
     `--to-title`.
  10. **`D-10` Compact `vibesdd` package + System Inspectors (`S-1..S-4`,
      code-edge tombstones, categorized `--help`) + Real Evals:** Ship
      `org.vibevm.world/vibesdd` `v1.0.14` (5 surgical skills: `vibesdd-change`,
      `vibesdd-build`, `vibesdd-review-fold`, `vibesdd-inspect`,
      `vibesdd-adopt`, compact boot snippet `≤500` tokens, Process Neon Track L
      + Resume protocol, `requires` `git-practices`, `recommends`
      `multi-user-planning`); ship `S-1` (`vibe where` + MCP `where_context`),
      `S-2` (`vibe tree --json` segment hashes & renamed-anchor table), `S-3`
      (`vibe registry check-compat` + publish pre-gate), `PROP-079` code-edge
      tombstone diagnostics in `core-ai-native-specmap`, categorized 6-question
      `vibe --help`, stale `--with-skill` prose fix; ship executable lessons
      (`vibe doc check --examples` nonzero denominator), 12-case +
      blind-reviewer eval corpus, and 10 end-to-end Rust acceptance trials.

- **Invariants inherited from `POLYGLOT-PLATFORM`:**
  - **No verdicts.** Form, freshness, applicability, coverage, and observed run
    evidence stay separate axes; no field claims "ready to merge" or "verified".
  - **The determinism boundary.** The kernel verifies artifacts, pins, edges,
    and recorded run evidence — never what an agent claimed in chat.
  - **No parallel engines.** Extend existing owners (`vibe-specdoc`,
    `vibe-core`, `vibe-facts`, `vibe-requirements`, `vibe-trace`,
    `vibe-workspace`, `vibe-check`, `vibe-publish`, `vibe-cli`, `vibe-mcp`,
    `core-ai-native-specmap`).
  - **Human-only attribution.** Never mark repository files, specs, docs, or
    commits as AI-authored.
  - **No `git push` or package publish** without explicit owner authorization.

- **Normative text:** `vibevm/vibespecs/common/PROP-086` to `PROP-092`, plus
  in-place reconciled updates to `PROP-071`, `PROP-078`, `PROP-079`,
  `PROP-080`, `PROP-081`, and `PROP-084`.

- **Not in this campaign (explicit Non-Goals):**
  - Spec-as-Source (code remains first-class);
  - Custom GUI IDE or full LSP server (`S-6` remains post-campaign);
  - Delivered-context witness (`S-5`, harness-dependent);
  - Cross-document `move` (`PROP-031`) or automatic rewriting of code edges to
    tombstone heirs (heirs are reported, never silently followed);
  - Publishing `vibe 1.0.14` or pushing commits to remote (owner gates).

- **Done:** All 7 milestones closed cleanly in `plan.toml`, all 10 acceptance
  trials in `PLAN.md` pass on the real `vibe` binary, and all 4 central gates
  (`xtask check-codegen`, `xtask conform check`, `xtask specmap --check`,
  `vibe doc check --examples` with nonzero matched denominator) are GREEN.
