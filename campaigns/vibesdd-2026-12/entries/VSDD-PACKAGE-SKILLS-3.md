# VSDD-PACKAGE-SKILLS-3

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** The projected review-fold skill reconciles every stale operation against the merge target before whole-delta refresh.

**Write.** `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.14/vibe.toml`, `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.14/vibevm/vibespecs/skills/vibesdd-review-fold/SKILL.md`, `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.14/vibevm/vibespecs/skills/vibesdd-review-fold/references/reconcile.md`, `crates/vibe-cli/tests/vibesdd_project_review_fold.rs`, `vibevm/vibespecs/common/PROP-091-vibesdd-flow-package.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test vibesdd_project_review_fold vibesdd_project_review_fold_contract -- --exact`

**Depends on.** `VSDD-PACKAGE-SKILLS-2`, `VSDD-REVIEW-CLI-MCP`

**Read first.**
- `vibevm/vibespecs/common/PROP-091-vibesdd-flow-package.xml`: VIBESDD-SKILL-REVIEW and VIBESDD-SKILLS.
- `crates/vibe-cli/tests/vibesdd_package/support.rs`: `exercise_package` real consumer fixture.
- `crates/vibe-cli/tests/cli_skill.rs`: list/installation JSON and project-scope result.
- `crates/vibe-agent-projection/src/pkgskill/projection.rs`: `DeclaredSkillFilter::new`, `prepare_declared_skill_projection`.
- `crates/vibe-agent-projection/src/pkgskill/projection/closure.rs`: `unresolved_references`, including source skips and root fallback.
- `vibevm/vibespecs/common/PROP-087-change-review-replay-and-coverage.xml`: REVIEW-REPORT, REPLAY-CHECK and REPLAY-MISSING-REF.
- `crates/vibe-requirements/src/change/fold/plan.rs`: `plan_input`, per-operation refusal and would_drop.
- `crates/vibe-cli/tests/vibesdd_package/projection.rs`: `project_skill` fixture helper.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-SKILL-REVIEW`. Status: VIBESDD-SKILL-REVIEW becomes impl/done in this entry.

**Decisions already made.**
- One skill, two files, one manifest table; target <250 changed lines including tests. Baseline wc: all Write files 0 except PROP-091 (33). Manifest starts at 0 at planning commit; extend predecessor text by six lines only. No Cargo dependency, command, package Rust code, error or public library item. Test modules start with specmark::scope!; test verifies the named fact. No src growth above 600, no production unwrap/expect, cargo fmt, clippy -D warnings, public doctests and implements coverage unchanged. Lead regenerates specmap.json.
- ID in recipes means the retained change id; REF is the actual merge target. Keep reference files in this skill directory. Product instructions stay in package data, executable checks only in the host test crate. No claims inferred from file presence or from test fixture text alone.

**Tests and steps.**
1. Append this table after prior skills in `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.14/vibe.toml` unless that exact row is already there. Do not deduplicate individual keys across different rows. Add each line unless that exact line is already there in the same row.
```toml
[[skill]]
name = "vibesdd-review-fold"
path = "vibevm/vibespecs/skills/vibesdd-review-fold"
description = "Replay the merge target and account for every replaced child before folding."
include = ["SKILL.md", "references/**"]
```
2. Write `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.14/vibevm/vibespecs/skills/vibesdd-review-fold/SKILL.md` exactly (terminal LF):
````markdown
---
name: vibesdd-review-fold
description: Replay the merge target and account for every replaced child before folding.
---

Run `vibe change review ID --format markdown` for the PR. Obtain the actual merge-target ref from the PR and run `vibe change review ID --against REF --format markdown`; never assume main. Replay observes the target without checkout or writes; report target_ref and target_oid.
Before refresh use the reconciliation recipe. Stop without refresh on any unresolved stale operation. Only after renewed check, review, integration replay and plan-only show all rows applicable without refusals or dropped children, explicitly apply, then close after every operation is applied. Report the commands, operation outcomes and remaining diagnostics, not a merge verdict.

[Recipe](references/reconcile.md)
````
3. Write `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.14/vibevm/vibespecs/skills/vibesdd-review-fold/references/reconcile.md` exactly (terminal LF):
````markdown
# Reconcile before whole-file refresh
For EACH stale operation, compare original intent, current target, proposed payload and target replay. Merge the proposal with the intended baseline or re-author it, then inspect its diff. For a replace inspect each old live direct child: retain a direct payload child with matching key (id when key absent) and recurse on every matched pair, or explicitly target that old child with a same-change remove. An optional heir on that remove documents succession; an heir alone never accounts for a missing child. Inspect would_drop and child-unaccounted.
Reconcile every stale row, including unrelated siblings: refresh rewrites all pins in delta.toml. If any row remains unresolved, stop without refresh. After inspecting the entire proposal on the intended baseline:
```
vibe change pin ID --refresh
vibe change check ID
vibe change review ID --format markdown
vibe change check --against REF ID
vibe change review ID --against REF --format markdown
vibe change apply ID --plan-only
```
Inspect every operation and would_drop, not just exit status: a review report exits zero even with refused operations. On any refusal or unexpected diff stop and report it, never use allow-unpinned. After explicit apply authorization run `vibe change apply ID`; once all rows are applied or already-applied run `vibe change close ID`. Report refresh, check, review, replay, preflight, apply and closure separately.
````
4. Use the prerequisite `project_skill` helper unchanged; it validates the installed manifest, calls the real projection library and CLI, and compares both projected files with the installed sources.
5. In `crates/vibe-cli/tests/vibesdd_project_review_fold.rs` include `#[path = "vibesdd_package/support.rs"] mod support;` and `#[path = "vibesdd_package/projection.rs"] mod projection;`. Add `#[test]` and `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-SKILL-REVIEW")]` on `fn vibesdd_project_review_fold_contract()`. Call `support::exercise_package()` (manifest parsing, boot budget, installed fold and `vibe check`), keep tempdir alive, then `projection::project_skill(&root,&user,"vibesdd-review-fold","reconcile.md")`. Assert projected recipe orders whole-file reconciliation before refresh, recursive key/id matching or same-change remove, heir limitation, stop for unresolved siblings, then check/review/replay/plan-only/apply/close. Use a *new open change* in scratch-only Git with a test identity. Seed a canonical baseline with independent leaf reqs A and B plus a separate subtree P/C/G (all live and keyed by ID). Pin retexts for A and B and a replace for P whose payload retains C but omits G; record all three op ids. On `refs/heads/integration` change A and B independently, leaving P untouched; keep the topic working baseline at the original commit and hold its change inputs. Record `git rev-parse --verify refs/heads/integration^{commit}`. Extract and execute the projected working-tree review, replay check and markdown replay review argv substituting the open ID and integration ref; also query their JSON reports. Working review must show the two applicable leaf edits, replace `child-unaccounted` and its `would_drop` naming G. Against the actual ref require the captured OID, two distinct refused `stale-base` leaf rows and the refused replace with the nested omission; the markdown must report these outcomes even with review exit 0. Check the replay check row's target ref/OID and failing result. Compare baseline, payloads, delta pins, HEAD/index and absence of closure before/after these read-only commands. Under the projected stop rule do not invoke refresh/apply/close while either sibling or child remains unresolved; verify delta and closure remain untouched. As a separate diagnostic control substitute `refs/heads/not-present`: exit 1, exact `replay-target-not-found`, no report. For the reconciled run advance the scratch topic baseline to the recorded integration tree while preserving the open change inputs. Re-author both payloads to preserve their integration text plus the intended edits; retain G under its matched C, inspect each payload diff, then run the projected whole-delta refresh. Execute the projected check, review, integration check/review and plan-only: same target OID on replay, fresh/applicable rows for all three ops, empty `would_drop`, no refusal and `checked-ok` preview on review. Verify plan-only does not write. Under explicit fixture authorization run the projected apply and close, checking all three applied rows, merged baseline content and closure for this change. Never touch host Git.
6. In `vibevm/vibespecs/common/PROP-091-vibesdd-flow-package.xml` change only the opening tag of VIBESDD-SKILL-REVIEW from `status="spec/done"` to `status="impl/done"`.

**Not in this entry.** No new tool, kernel state machine, tracked projection, baseline authoring shortcut or acceptance verdict.

Entries that write `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.14/vibe.toml`, `vibevm/vibespecs/common/PROP-091-vibesdd-flow-package.xml` run one after another.
