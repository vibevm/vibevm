##subagent-quiet-clause

ROLE: decomposer (Stage E — Milestone `VSDD-REVIEW`).

Your instruction is the brief file `/data/git/vibevm/campaigns/vibesdd-2026-12/research/DECOMPOSER-BRIEF.md`; read it first and follow every rule literally.

STRICT LOCKS:
- Write ONLY `/data/git/vibevm/campaigns/vibesdd-2026-12/entries/VSDD-REVIEW-*.md` and `/data/git/vibevm/campaigns/vibesdd-2026-12/research/VSDD-REVIEW.entries.json`.
- Read code and specs EXCLUSIVELY from `/data/git/vibevm` (`017ef2917` + reconciled `PROP-*`), NEVER from your older worktree.
- Do NOT edit Rust code, Cargo files, PROPs, or `plan.toml`. Do NOT run cargo or git write commands. Do NOT spawn subagents. Do NOT read `PROP-055`.

Milestone: `VSDD-REVIEW`
Cross-milestone capability deps (use capability IDs, NEVER guessed entry IDs of other milestones): `VSDD-FOUNDATION-PREP` (for CLI/MCP shared files), `VSDD-FOUNDATION-LOCAL-CHANGE`, `VSDD-FOUNDATION-CHANGE-OP`, `VSDD-SPECDOC5-READERS` (if XML+MD host-map parity tested).

Capabilities (size entries <= 500 changed lines, 1 observable behaviour):
- `VSDD-REVIEW-STEP7-PREVIEW`: Shared pure step-7 preflight module (`crates/vibe-requirements/src/change/fold/preflight.rs`) running same-form byte-stability checks on retained source bytes for every document a plan would write (`writable_preview: "checked-ok" | "checked-refused" | "unchecked-refused-plan"`), preserving earlier refusal precedence & `already-applied` non-refusal (`F0-008`), wired into `apply`, `--plan-only`, and `review`.
- `VSDD-REVIEW-DIFF-ENGINE`: `crates/vibe-requirements/src/change/review/{mod.rs,diff.rs,git_base.rs,render.rs}` producing `vibe-change-review/1` over `FoldEvaluation` (honest 2-way `current → proposed`, bounded read-only Git-blob 3-way verifying `unit_digest == base_pin` else `base text unavailable`, exact truth table for missing/refused/already-applied/resolved-base, canonical section rendering with metadata + move parent + rename target, dialect support per `F0-009`/`F0-033`, exact expected-address set per `F0-010`).
- `VSDD-REVIEW-REPLAY`: `crates/vibe-requirements/src/change/replay.rs` freezing ONE resolved commit OID per `--against <git-ref>` (`replay-target-not-found` on missing ref), loading baseline layout read-only via `git ls-tree`/`git cat-file`, keeping current branch's open or closed `delta.toml` + payloads separate (`F0-007`/`F0-032`), wiring `vibe change check --against <ref> <id>` (explicit native ID, `target_ref` + `target_oid` on row).
- `VSDD-REVIEW-COVERAGE-S4`: Acyclic `TraceCoverageProvider` trait (`crates/vibe-requirements/src/coverage/provider.rs`) implemented by `vibe-trace` over in-memory `host_map` (`F0-002`/`F0-011`), `crates/vibe-requirements/src/coverage.rs` (`vibe-coverage-report/1`, 4 states over explicit expected-address denominator, qualified symbol+crate+revision evidence matching, fail-closed on ambiguous/dirty/replay trees, root-contained `--evidence` path per `F0-019`), CLI `vibe coverage` + MCP `coverage_query`.
- `VSDD-REVIEW-CLI-MCP`: `vibe change review <id>` (`visible_alias = "diff"`) with `--against <ref>`, `--with-coverage`, `--format text|json|markdown` (PR view), plus MCP `change_review` (`crates/vibe-mcp/src/tools/change_review.rs`, `default_tools`, `skill_template.md`, `tools_oracle.rs`).

Normative text (read all of it; PROP wins over DESIGN):
- `/data/git/vibevm/vibevm/vibespecs/common/PROP-087-change-review-replay-and-coverage.xml`
- `/data/git/vibevm/vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml` (`#FOLD-COMMAND`, `#FOLD-WRITE-NATIVE`)

Read also:
- `/data/git/vibevm/campaigns/vibesdd-2026-12/CONTRACT-01.md`
- `/data/git/vibevm/campaigns/vibesdd-2026-12/DESIGN.md` (especially §3, §8, §10, §11)
- `/data/git/vibevm/campaigns/vibesdd-2026-12/PLAN.md` (`VSDD-REVIEW`)
- `/data/git/vibevm/campaigns/vibesdd-2026-12/research/DECISIONS.md`
- Two format models: `/data/git/vibevm/campaigns/polyglot-platform-2026-11/entries/POLY-COEXIST-LOST-BLOCK-1.md` and `/data/git/vibevm/campaigns/advanced-architecture-2026-11/entries/ADV-SDD-CHANGE-READ-1.md`
- The exact Rust files under `/data/git/vibevm/crates/` your entries touch (verify `wc -l`, signatures, struct literals, exhaustive matches!).

Save as you go: write each `VSDD-REVIEW-*.md` file immediately and rewrite `research/VSDD-REVIEW.entries.json` after every entry!
Finish with `worker_done` (at most 20 lines): entries per capability; every decision added; questions for lead with default used; any code fact contradicting DESIGN/PROP.
Placement: this machine (local), the user named it.
