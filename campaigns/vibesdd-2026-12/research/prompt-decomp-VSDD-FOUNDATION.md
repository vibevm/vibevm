##subagent-quiet-clause

ROLE: decomposer (Stage E — Milestone `VSDD-FOUNDATION`).

Your instruction is the brief file `/data/git/vibevm/campaigns/vibesdd-2026-12/research/DECOMPOSER-BRIEF.md`; read it first and follow every rule literally.

STRICT LOCKS:
- Write ONLY `/data/git/vibevm/campaigns/vibesdd-2026-12/entries/VSDD-FOUNDATION-*.md` and `/data/git/vibevm/campaigns/vibesdd-2026-12/research/VSDD-FOUNDATION.entries.json`.
- Read code and specs EXCLUSIVELY from `/data/git/vibevm` (`017ef2917` + reconciled `PROP-*`), NEVER from your older worktree.
- Do NOT edit Rust code, Cargo files, PROPs, or `plan.toml`. Do NOT run cargo or git write commands. Do NOT spawn subagents. Do NOT read `PROP-055`.

Milestone: `VSDD-FOUNDATION`
Capabilities (size your entries so each is <= 500 changed lines, 1 observable behaviour, 2-4 entries per capability as needed):
- `VSDD-FOUNDATION-PREP`: Behavior-preserving splits of near-600-line shared files (`crates/vibe-cli/src/command_progress.rs`, `crates/vibe-cli/src/main.rs` dispatch, `crates/vibe-mcp/src/tools.rs`) so downstream command/tool registrations fit well under the 600-line `conform.toml` budget (`F0-026`).
- `VSDD-FOUNDATION-INIT`: Default `group` in every `vibe init` (`--group` → interactive → `[init].default_group` → `local.<slug>`), update legacy `project.group.is_none()` tests, fix stale `--with-skill` prose in `vibe-cli`.
- `VSDD-FOUNDATION-SPEC-NEW`: `vibe spec new` (create-only canonical spec bootstrap, `canonical_doc_path` logical collision check, extension/format check, root-relative no-symlink containment, XML first; Markdown parity entry may depend on capability `VSDD-SPECDOC5-GRAMMAR`).
- `VSDD-FOUNDATION-SPEC-FMT`: `vibe spec fmt [--check] [--allow-comment-loss]` (canonical formatting, `xml_comment_spans` exact `(file, line)` reporting + `observe_annotated_xml` loss classification, multi-file preflight atomicity, editable-sources containment).
- `VSDD-FOUNDATION-LOCAL-CHANGE`: `PROP-071` `origins = []` + repeatable `--from <origin-spec-address>` in `vibe change new`, local `check`/`rebase`/`ask`, golden corpora & tests.
- `VSDD-FOUNDATION-CHANGE-OP`: Shared per-change exclusive `delta.lock` (`O_CREAT|O_EXCL`) for BOTH `change op` & `change pin` (`F0-003`), universal `vibe change op <add|replace|retext|remove|rename|move>` with `payload/<op-id>.xml`, one space-separated XML `label="..."` attribute (`F0-001`, multi-label entry may depend on `VSDD-SPECDOC5-GRAMMAR`), explicit `--pin` delegating to `plan_delta_pins`, `vibe-change-op/1` report.

Normative text (read all of it; PROP wins over DESIGN where more precise):
- `/data/git/vibevm/vibevm/vibespecs/common/PROP-086-native-sdd-foundation.xml`
- `/data/git/vibevm/vibevm/vibespecs/common/PROP-071-change-bindings-and-closure.xml`
- `/data/git/vibevm/vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml` (delta/pin/fold-write sections)
- `/data/git/vibevm/vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml` (`#DIAGNOSTIC-CODES-ARE-A-CLOSED-LIST` for any new foundation codes)

Read also:
- `/data/git/vibevm/campaigns/vibesdd-2026-12/CONTRACT-01.md`
- `/data/git/vibevm/campaigns/vibesdd-2026-12/DESIGN.md` (especially §2, §8, §10, §11)
- `/data/git/vibevm/campaigns/vibesdd-2026-12/PLAN.md` (`VSDD-FOUNDATION`)
- `/data/git/vibevm/campaigns/vibesdd-2026-12/research/DECISIONS.md`
- Two format models: `/data/git/vibevm/campaigns/polyglot-platform-2026-11/entries/POLY-COEXIST-LOST-BLOCK-1.md` and `/data/git/vibevm/campaigns/advanced-architecture-2026-11/entries/ADV-SDD-CHANGE-READ-1.md`
- The exact Rust files under `/data/git/vibevm/crates/` your entries touch (verify signatures, `wc -l`, struct literals, exhaustive matches!).

Save as you go: write each `VSDD-FOUNDATION-*.md` file immediately and rewrite `research/VSDD-FOUNDATION.entries.json` after every entry!
Finish with `worker_done` (at most 20 lines): entries per capability; every decision added; questions for lead with default used; any code fact contradicting DESIGN/PROP.
Placement: this machine (local), the user named it.
