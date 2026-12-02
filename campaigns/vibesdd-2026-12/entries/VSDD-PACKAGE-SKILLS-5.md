# VSDD-PACKAGE-SKILLS-5

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** The projected adopt skill closes a brownfield observation without adding any baseline norm when the owner promotes nothing.

**Write.** `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.14/vibe.toml`, `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.14/vibevm/vibespecs/skills/vibesdd-adopt/SKILL.md`, `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.14/vibevm/vibespecs/skills/vibesdd-adopt/references/track-l.md`, `crates/vibe-cli/tests/vibesdd_project_adopt.rs`, `vibevm/vibespecs/common/PROP-091-vibesdd-flow-package.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test vibesdd_project_adopt vibesdd_project_adopt_contract -- --exact`

**Depends on.** `VSDD-PACKAGE-SKILLS-4`, `VSDD-FOUNDATION-SPEC-NEW`

**Read first.**
- `vibevm/vibespecs/common/PROP-091-vibesdd-flow-package.xml`: VIBESDD-SKILL-ADOPT and VIBESDD-SKILLS.
- `crates/vibe-cli/tests/vibesdd_package/support.rs`: `exercise_package` real consumer fixture.
- `crates/vibe-cli/tests/cli_skill.rs`: list/installation JSON and project-scope result.
- `crates/vibe-cli/tests/vibesdd_package/reduced.rs`: `reduced_registry` (private registry without planning).
- `crates/vibe-agent-projection/src/pkgskill/projection/closure.rs`: `unresolved_references`, including source skips and root fallback.
- `crates/vibe-core/src/manifest/package/skill.rs`: `SkillDecl::validate`.
- `crates/vibe-cli/tests/vibesdd_package/projection.rs`: `project_skill` fixture helper.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-SKILL-ADOPT`, `spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-DEPENDENCIES`. Status: VIBESDD-SKILL-ADOPT and VIBESDD-DEPENDENCIES become impl/done in this entry.

**Decisions already made.**
- One skill, two files, one manifest table; target <250 changed lines including tests. Baseline wc: all Write files 0 except PROP-091 (33). Manifest starts at 0 at planning commit; extend predecessor text by six lines only. No Cargo dependency, command, package Rust code, error or public library item. Test modules start with specmark::scope!; test verifies the named fact. No src growth above 600, no production unwrap/expect, cargo fmt, clippy -D warnings, public doctests and implements coverage unchanged. Lead regenerates specmap.json.
- ID in recipes means the retained change id; REF is the actual merge target. Keep reference files in this skill directory. Product instructions stay in package data, executable checks only in the host test crate. No claims inferred from file presence or from test fixture text alone.

**Tests and steps.**
1. Append this table after prior skills in `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.14/vibe.toml` unless that exact row is already there. Do not deduplicate individual keys across different rows. Add each line unless that exact line is already there in the same row.
```toml
[[skill]]
name = "vibesdd-adopt"
path = "vibevm/vibespecs/skills/vibesdd-adopt"
description = "Observe brownfield behavior and promote only owner-selected norms."
include = ["SKILL.md", "references/**"]
```
2. Write `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.14/vibevm/vibespecs/skills/vibesdd-adopt/SKILL.md` exactly (terminal LF):
````markdown
---
name: vibesdd-adopt
description: Observe brownfield behavior and promote only owner-selected norms.
---

## Observe
Read existing code, tests and documents. In the change work document record observed behavior, evidence locations and suspected bugs as observations only. Do not write baseline norms or mark an observed bug impl/done.
## Promote
Ask the domain owner which observations become contract. Record the selection in the change. Create a separate domain document with `vibe spec new` and author each selected fact with `vibe change op add --pin`, then review and fold. With no selection record `no norm yet`, close the observation change and leave the baseline untouched. Do not auto-promote. For an optional large campaign follow the Track L reference; ordinary adoption does not require the stewardship package.

[Recipe](references/track-l.md)
````
3. Write `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.14/vibevm/vibespecs/skills/vibesdd-adopt/references/track-l.md` exactly (terminal LF):
````markdown
# Observation record and optional Track L
In the change directory declare work.toml as role work, normative=false, input=true. Use schema=1 with work items; write observations, evidence locations and the owner selection as TOML comments beside their items, not invented work keys. Example: a retry issued two receipts; the existing test confirms duplication. This is a suspected bug, not a promise. Only a recorded domain-owner selection authorizes a fact; a refusal or no selection records no norm yet. For selected behavior create a title-only domain document and add the norm by pinned operation; never copy observed code into a baseline as impl/done.
Track L is optional for large campaigns. Only with multi-user-planning installed, keep the Process Neon plan in the current bound user-local steward/plan.toml. Mode 1 audits observations and alternatives and freezes owner-selected contract; Mode 2 derives normative specs, runs system skepticism, decomposes entries, reviews and revises them, then validates the plan before execution. Plan nodes point outward to committed chg-* ids. No committed change, work record or public note points back to a private path. Without the flow, skip stewardship entirely: do not discover, read or create a private plan.
````
4. Use the prerequisite `project_skill` helper unchanged; it validates the installed manifest, calls the real projection library and CLI, and compares both projected files with the installed sources.
5. In `crates/vibe-cli/tests/vibesdd_project_adopt.rs` include `#[path = "vibesdd_package/support.rs"] mod support;` and `#[path = "vibesdd_package/projection.rs"] mod projection;`. Add `#[test]` and `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-SKILL-ADOPT")]` on `fn vibesdd_project_adopt_contract()`. Call `support::exercise_package()` for the required smoke; keep that separate from the absent-flow test. Include `#[path = "vibesdd_package/reduced.rs"] mod reduced;`, hold `reduced_registry()`, initialize a fresh consumer with `support::init_package(reg.path())` and retain its isolated user. Verify no installed planning flow and no steward directory in `user.settings`. Project and read `vibesdd-adopt` and `track-l.md` in **that consumer**. Verify the installed text makes the planning path conditional on installed multi-user-planning, explicitly forbids discovering, reading or creating a private plan otherwise, and has no unconditional private step in the whole projected recipe. Exercise the no-promotion branch there with local change `chg-22222222222222222222222222222222`, no private path supplied. Write intent and acceptance; append a work role path work.toml, normative=false and input=true to change.toml. Seed `schema=1\n[[items]]\nid="work-observe"\n# Observed: retry issued two receipts.\n# Owner selection: no norm yet\n`. Write no operations. Close with the real CLI and verify closure.toml exists with no operation rows, bytes of all pre-existing baseline docs identical, no new domain document and no new requirement compared with the pre-adoption baseline address set. Verify no private path in change records. Assert no steward directory was created; that observation checks writes, not reads. The package is data: inspect the actual projected absent-flow instructions for the no-read requirement. Add a verifies edge to VIBESDD-DEPENDENCIES. Check projected Track L text contains both modes, optional flow guard and one-way reference rule.
6. In `vibevm/vibespecs/common/PROP-091-vibesdd-flow-package.xml` change only the opening tags of VIBESDD-SKILL-ADOPT and VIBESDD-DEPENDENCIES from `status="spec/done"` to `status="impl/done"`.

**Not in this entry.** No new tool, kernel state machine, tracked projection, baseline authoring shortcut or acceptance verdict.

Entries that write `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.14/vibe.toml`, `vibevm/vibespecs/common/PROP-091-vibesdd-flow-package.xml` run one after another.
