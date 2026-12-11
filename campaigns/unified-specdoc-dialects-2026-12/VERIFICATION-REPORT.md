# Verification Report — `unified-specdoc-dialects-2026-12`

- **VibeSDD Change:** `chg-13ad0ce0c218103374dd575fdb939a00`
- **Governing Propositions:**
  - `PROP-081#UNIFIED-SPECDOC-IN-DIALECTS` (`impl/done`)
  - `PROP-081#SPEC-ANNOTATE-SKILL` (`impl/done`)
  - `PROP-082#OPENSPEC-VIBESPECDOC-ENRICHMENT` (`impl/done`)
  - `PROP-083#SPECKIT-VIBESPECDOC-ENRICHMENT` (`impl/done`)
- **Builder Pool Used:** Orca `vibevm-builder-6..9` (`claude` / `claude-fable-5-2[1m]`)
- **Empirical Agent Pool Used:** Live blind Antigravity subagents (`invoke_subagent`)

---

## 1. DeliveredCommits & Disjoint Wave History

| Entry | Commit on `main` | Scope | Result |
| --- | --- | --- | --- |
| Mode 2 & Gate F Rev 2 | `82f8c238c`, `75dd084a8` | Spec anchors (`PROP-081/082/083`), `CONTRACT.md`, `PLAN.md`, `entries/USD-01..05.md`, cold Gate F review (`8/8` blockers resolved) | PASS |
| `USD-05` (Wave 1b) | `b1ff16c71` | `org.vibevm.world/spec-annotate@1.0.15` (`vibe-annotate-specs` skill + 4 guides) + `cli_spec_annotate_skill.rs` | PASS |
| `USD-01` (Wave 1a) | `d4227e936` | `vibe-specdoc::dialect_fragment` + `vibe-dialect` carrier lowering, `DialectFactOrigin`, occurrence-aware structural-ID precedence (`436/436` crate tests) | PASS |
| `USD-02` (Wave 2a) | `3e238927f` | `openspec/2.2` rich SpecDoc enrichment, extra H2 `{#id}` attrs, owner preambles, `archive.rs` live-fact tombstone collision guard (`163/163` tests) | PASS |
| `USD-03` (Wave 2b) | `088f8cfa1` | `speckit/1.4` rich SpecDoc enrichment, non-structural `{#id}`, indented code-fence continuations inside `FR-NNN`/`SC-NNN`, structural ID precedence (`162/162` tests) | PASS |
| `USD-04` (Wave 2c) | `b810532a2` | Anchored `vibe-facts` scan & fail-closed sync, `FactsSyncCheck`, `vibe where` physical `authored_lines`, `TargetedHostTraceCoverage` (`97` facts + `86` trace + `10` where_ctx tests) | PASS |
| `USD-06` (Wave 3a) | `0d440d2fd` | Cross-edition subprocess E2E suite (`cli_unified_specdoc_e2e.rs`) across OpenSpec 2.2 Overlay Stealth worktrees + fold + SpecKit 1.4, plus CAS read-only slot tamper helpers (`40/40` tests) | PASS |
| `USD-07` (Wave 3b fix) | `c3ae3258c` | Inline `- **FR-001**: @status:...` rule in `references/speckit-1-4.md` (caught by live blind subagent `A2`) + executable zero-diagnostic parser tests for all 3 guide **After** snippets (`14/14` tests) | PASS |

---

## 2. Automated Test & Conformance Witnesses

- **`vibe-specdoc`:** `278/278` passed (including `dialect_fragment` unit & integration suites).
- **`vibe-dialect`:** `168/168` passed (`openspec_vibe_specdoc` 5/5, `speckit_vibe_specdoc` 4/4, 100% of existing vanilla OpenSpec 2.2 & SpecKit 1.4 conformance corpora byte-identical).
- **`vibe-facts`:** `97/97` passed; **`vibe-trace`:** `86/86` passed; **`vibe-workspace` (`where_ctx`):** `10/10` passed; **`vibe-check` (`facts_sync`):** `2/2` passed.
- **`vibe-cli` Coordinator Matrix (`52/52` passed, `0` failed):**
  - `cli_unified_specdoc_e2e` (`2/2`): exact physical body-fact `authored_lines` across two shifted linked Git worktrees in Overlay Stealth, `vibe facts sync --write`, `vibe coverage --prefix` on brace-authored `{#arch kind=req}` in target checkout, OpenSpec `change pin` → `apply` fold preserving rich `@fact:` markers, and full SpecKit 1.4 `spec.md` + `plan.md` consumer round-trip.
  - `cli_unified_specdoc_consumers` (`3/3`): fail-closed `facts sync` when target checkout or mount is missing, cross-worktree `where` line isolation & mirror-tamper rejection, and conservative `TargetedHostTraceCoverage` provenance.
  - `cli_spec_annotate_skill` (`3/3`): `vibe check` on `spec-annotate/v1.0.15`, offline `vibe skill install` projection + link integrity, and zero-diagnostic real-parser execution of all 3 guide **After** examples.
  - `cli_facts` (`7/7`), `cli_facts_declared` (`13/13`), `cli_facts_selected` (`13/13`), `trinity_w0b_packs` (`11/11`).

---

## 3. Live Empirical Blind Antigravity Subagent Verification (`Wave 3b`)

Four isolated real projects were provisioned under `/tmp/vibe-usd-e2e` with `/data/git/vibevm/target/debug/vibe` and tested on uncoached Antigravity subagents (`invoke_subagent`):

1. **Subagent `A1` (`7fd1801b`) — OpenSpec 2.2 Overlay Stealth + `vibe-annotate-specs`:**
   - Started inside `/tmp/vibe-usd-e2e/a1-openspec/checkout` with no knowledge of `vibe-host`.
   - Followed `checkout/AGENTS.md` → `/tmp/vibe-usd-e2e/a1-openspec/vibe-host` → `vibe.toml` (`anchor = "target"`) → `.agents/skills/vibe-annotate-specs/SKILL.md` + `references/{semantic-decomposition,openspec-2-2}.md`.
   - Preserved bare `### Requirement:` / `#### Scenario:` headers, annotated `## Architecture {#ARCHITECTURE kind=design label="area:payments"}`, split multi-claim prose into 9 atomic facts (`8` `@fact:` + `1` `@fact/code:CHARGE-IDEMPOTENCY-SCHEMA`) with `@spec/done`.
   - **Independent CLI Oracle:** `vibe dialect check` (`diagnostics=0 errors=0`), `vibe facts check` (`0 warnings`), `vibe facts sync --write` (reconciled `#CHARGE-IDEMPOTENCY-SCHEMA` at `payments/spec.md:28`), `vibe --json check` (`0 errors, 0 warnings`), `vibe where ...#CHARGE-IDEMPOTENCY-SCHEMA` (`authored_lines: [28, 36]`), `vibe where ...#WEBHOOK-TIMESTAMP-WINDOW` (`authored_lines: [49, 49]`). **FIRST-TRY PASS.**
2. **Subagent `A2` (`290eaed4`) → `USD-07` Fix → Clean Cold Subagent `A2-v2` (`f0295ee8`) — SpecKit 1.4 + `vibe-annotate-specs`:**
   - Initial blind run `A2` exposed a documentation defect in `references/speckit-1-4.md` where `- **FR-001**:` ended at the colon (`item-near-miss` in `PROP-083`). Fixed in `USD-07` (`c3ae3258c`) and locked down with `guide_after_examples_pass_real_parsers_with_zero_diagnostics`.
   - Clean cold re-run `A2-v2` annotated `specs/001-checkout/spec.md` and `plan.md` (assigning `@spec/work` matching `**Status**: Draft`, keeping `- **FR-001**: @status:spec/work`, adding `{#OPERATIONAL-FAILURE-MODES kind=req ...}`, `{#LATENCY-LEASE-INVARIANTS kind=design ...}`, 13 atomic `@fact:` items and indented `@fact/code:CHECKOUT-SNAPSHOTS-SCHEMA`).
   - **Independent CLI Oracle:** `vibe dialect check` (`diagnostics=0 errors=0`), `vibe facts check` (`0 warnings`), `vibe facts sync --write` (reconciled `#CHECKOUT-SNAPSHOTS-SCHEMA` at `spec.md:43`), `vibe --json check` (`0 errors, 0 warnings`), `vibe where ...#CHECKOUT-SNAPSHOTS-SCHEMA` (`authored_lines: [43, 50]`), `vibe where ...#SNAPSHOT-TX-NO-LOCKS-ACROSS-PSP` (`authored_lines: [15, 15]`). **PASS.**
3. **Subagent `A3` (`03a2bf8c`) — Native VibeVM Markdown + `vibe-annotate-specs`:**
   - Annotated `vibevm/vibespecs/common/CACHE.md` (`# Distributed Cache {#root}`, 2 `kind=req` sections, 5 `@fact:` claims + 1 `@fact/code:CACHE-LIMITS-CONFIG` TOML fence, all `@spec/done`).
   - **Independent CLI Oracle:** `vibe spec fmt --check common/CACHE.md` (clean), `vibe facts check` (`0 warnings`), `vibe facts sync --write` (clean), `vibe --json check` (`0 errors, 0 warnings`). **FIRST-TRY PASS.**
4. **Subagent `A4` (`165affac`) — Read-Only Overlay Stealth Discovery:**
   - Dropped blind into `/tmp/vibe-usd-e2e/a1-openspec/checkout`; followed `AGENTS.md` → `vibe-host` → `.vibe/mirrors/dc8813c68b50e8bd/openspec/{payments.xml, LOWERED.toml}` and `vibevm/vibefacts/spec.toml`, recovering exact `spec://` URIs and statuses. **FIRST-TRY PASS.**

---

## 4. Repository Hygiene & Cross-Platform Gates

- Every created/modified `.rs` file strictly `< 600` physical lines (max `587` in `crates/vibe-facts/src/scan.rs`).
- `cargo check --locked --workspace --all-targets`: **PASS**
- `cargo check --locked --target x86_64-pc-windows-gnu -p vibe-cli --bin vibe -p vibe-wt`: **PASS**
- `cargo run --locked -p xtask -- fs-guard check`: **PASS** (`372` calls, `256` entries, `0` stale, `0` violations)
- `cargo run --locked -p xtask -- conform check`: **PASS** (`0` new across `5,790` files)
- `cargo run --locked -p xtask -- specmap` + `--check` & `/data/git/vibevm/target/debug/vibe check`: executed at closeout.
