##subagent-quiet-clause

ROLE: specification author (Stage D — `S1: VSDD-FOUNDATION`).

Your instruction is the brief file `/data/git/vibevm/campaigns/vibesdd-2026-12/research/SPEC-AUTHOR-BRIEF.md`; read it first and follow every rule literally.

Read:
- `/data/git/vibevm/campaigns/vibesdd-2026-12/research/SPEC-AUTHOR-BRIEF.md`
- `/data/git/vibevm/campaigns/vibesdd-2026-12/CONTRACT-01.md`
- `/data/git/vibevm/campaigns/vibesdd-2026-12/DESIGN.md` (§1, §2, §8, §10, §11)
- `/data/git/vibevm/campaigns/vibesdd-2026-12/PLAN.md` (`VSDD-FOUNDATION`)
- `/data/git/vibevm/vibevm/vibespecs/common/PROP-084-process-status.xml` (style model)
- `/data/git/vibevm/vibevm/vibespecs/common/PROP-071-change-bindings-and-closure.xml`
- `/data/git/vibevm/vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml`
- `/home/olegchir/vibevm-sdd-plan/vibesdd/audit/scout-core.json` (verified code facts at `017ef2917`)

Write (ONLY these three files under `/data/git/vibevm`, NEVER in your older worktree):
1. `/data/git/vibevm/vibevm/vibespecs/common/PROP-086-native-sdd-foundation.xml` (NEW) — normative facts for:
   - Default `group` in every `vibe init` (`--group` → interactive → `[init].default_group` → `local.<slug>`) + fixing stale `--with-skill` CLI prose;
   - `vibe spec new` (create-only canonical spec bootstrap, XML & Markdown, `target-exists` refusal, no path traversal);
   - `vibe spec fmt [--check] [--allow-comment-loss]` (canonical formatting + XML comment-loss detection `format-would-drop-comments`);
   - Universal `vibe change op <add|replace|retext|remove|rename|move>` (all 6 `UnitKind`s + plain, `key`/`label`, safe `retext` default, `replace --from-current`, atomic CAS `concurrent-manifest-edit`, collision-free payload IDs, explicit `--pin` delegating to `plan_delta_pins`, NO `--to-title`).
2. `/data/git/vibevm/vibevm/vibespecs/common/PROP-071-change-bindings-and-closure.xml` (IN-PLACE AMENDMENT) — allow `origins = []` (0, 1, or N `--from`), preserve mandatory normative `intent` + `acceptance`, preserve byte-identical identity for bound changes, define local `check` (`origin_freshness = "none"`), `rebase` (`no-origins-to-rebase`), and subject-less `ask`. Preserve all untouched `impl/done` facts verbatim; set modified/new facts to `status="spec/done"`.
3. `/data/git/vibevm/vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml` (IN-PLACE AMENDMENT) — update `#FOLD-COMMAND` / `#FOLD-WRITE-NATIVE` so `--plan-only` also simulates step-7 byte-stability in memory (`fold-would-reformat` surfaced during dry-run) and note `vibe change op` delegation to `#PIN-COMMAND`. Preserve all untouched `impl/done` facts verbatim.

Validate all three files with `python3` (`xml.etree.ElementTree.parse` + unique fact IDs across each file). Do NOT run git write commands or cargo builds.
Finish with `worker_done` (at most 12 lines): paths; fact counts and IDs per file; any decisions added beyond `DESIGN.md`; any new error codes.
Placement: this machine (local), the user named it.
