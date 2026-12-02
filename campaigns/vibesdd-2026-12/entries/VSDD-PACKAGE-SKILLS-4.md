# VSDD-PACKAGE-SKILLS-4

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** The projected inspect skill reports each health axis in order without mutating the change.

**Write.** `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.14/vibe.toml`, `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.14/vibevm/vibespecs/skills/vibesdd-inspect/SKILL.md`, `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.14/vibevm/vibespecs/skills/vibesdd-inspect/references/report.md`, `crates/vibe-cli/tests/vibesdd_project_inspect.rs`, `vibevm/vibespecs/common/PROP-091-vibesdd-flow-package.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test vibesdd_project_inspect vibesdd_project_inspect_contract -- --exact`

**Depends on.** `VSDD-PACKAGE-SKILLS-3`, `VSDD-INSPECTORS-S1-WHERE`, `VSDD-INSPECTORS-S2-TREE`, `VSDD-REVIEW-CLI-MCP`, `VSDD-REVIEW-COVERAGE-S4`

**Read first.**
- `vibevm/vibespecs/common/PROP-091-vibesdd-flow-package.xml`: VIBESDD-SKILL-INSPECT and VIBESDD-SKILLS.
- `crates/vibe-cli/tests/vibesdd_package/support.rs`: `exercise_package` real consumer fixture.
- `crates/vibe-cli/tests/cli_skill.rs`: list/installation JSON and project-scope result.
- `crates/vibe-agent-projection/src/pkgskill/projection.rs`: `DeclaredSkillFilter::new`, `prepare_declared_skill_projection`.
- `crates/vibe-agent-projection/src/pkgskill/projection/closure.rs`: `unresolved_references`, including source skips and root fallback.
- `crates/vibe-cli/src/commands/tree/mod.rs`: pure JSON and remembered-project human paths.
- `crates/vibe-test-support/src/lib.rs`: `UserScratch::settings` field.
- `crates/vibe-cli/tests/vibesdd_package/projection.rs`: `project_skill` fixture helper.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-SKILL-INSPECT`. Status: VIBESDD-SKILL-INSPECT becomes impl/done in this entry.

**Decisions already made.**
- One skill, two files, one manifest table; target <250 changed lines including tests. Baseline wc: all Write files 0 except PROP-091 (33). Manifest starts at 0 at planning commit; extend predecessor text by six lines only. No Cargo dependency, command, package Rust code, error or public library item. Test modules start with specmark::scope!; test verifies the named fact. No src growth above 600, no production unwrap/expect, cargo fmt, clippy -D warnings, public doctests and implements coverage unchanged. Lead regenerates specmap.json.
- ID in recipes means the retained change id; REF is the actual merge target. Keep reference files in this skill directory. Product instructions stay in package data, executable checks only in the host test crate. No claims inferred from file presence or from test fixture text alone.

**Tests and steps.**
1. Append this table after prior skills in `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.14/vibe.toml` unless that exact row is already there. Do not deduplicate individual keys across different rows. Add each line unless that exact line is already there in the same row.
```toml
[[skill]]
name = "vibesdd-inspect"
path = "vibevm/vibespecs/skills/vibesdd-inspect"
description = "Report five read-only health axes without a verdict."
include = ["SKILL.md", "references/**"]
```
2. Write `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.14/vibevm/vibespecs/skills/vibesdd-inspect/SKILL.md` exactly (terminal LF):
````markdown
---
name: vibesdd-inspect
description: Report five read-only health axes without a verdict.
---

Report five axes in order: change review; coverage of expected addresses; process status with gates; reverse context for touched files; project health. Use the commands in the recipe. Preserve the tool output, including missing targets, ambiguous matches and absent evidence. Name every unavailable axis and its diagnostic. Do not run repairs, regeneration, install, pin, apply or close. Never combine these observations into a verdict.

[Recipe](references/report.md)
````
3. Write `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.14/vibevm/vibespecs/skills/vibesdd-inspect/references/report.md` exactly (terminal LF):
````markdown
# Read-only report
```
vibe change review ID
vibe coverage --change ID
vibe process status --change ID --with-gates
vibe where FILE:LINE
vibe tree --json --schema-version 2
vibe check
```
Replace ID with the retained change id and FILE:LINE with each touched file and line taken from its diff. Keep tree and check together under project health. When a command cannot compute an axis, name the axis and its diagnostic and continue collecting the other axes. Report kernel words only; file existence and gate status do not prove a test ran.
````
4. Use the prerequisite `project_skill` helper unchanged; it validates the installed manifest, calls the real projection library and CLI, and compares both projected files with the installed sources.
5. In `crates/vibe-cli/tests/vibesdd_project_inspect.rs` include `#[path = "vibesdd_package/support.rs"] mod support;` and `#[path = "vibesdd_package/projection.rs"] mod projection;`. Add `#[test]` and `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-SKILL-INSPECT")]` on `fn vibesdd_project_inspect_contract()`. Call `support::exercise_package()` (manifest parsing, boot budget, installed fold and `vibe check`), keep tempdir alive, then `projection::project_skill(&root,&user,"vibesdd-inspect","report.md")`. Tokenize all commands in the projected reference; require exact ordered argv arrays (including `vibe`) from the independent literal in step 3, not just verbs or substrings. Reject extra commands; never pass text to a shell. After projection snapshot the entire consumer and `user.settings` recursively by relative path, type, link target and regular-file bytes (include hidden paths, manifest, lock, projections and installed slots; ignore access times). Use an open change with a uniquely mapped touched source line and a valid host specmap config so the first `where FILE:LINE` yields a `unique` hit. Execute the exact six argv with only ID and FILE:LINE substituted, and parse their actual outputs: review operation, coverage denominator, process gates, where hit, schema-2 tree, check summary. Record kernel observations by axis; require byte-identical snapshots after each command, including after `tree --json`. For the second pass keep the commands and snapshot boundary, but substitute a touched fixture file position outside any mapped code or lane span. Require the projected instructions explicitly name unavailable axes and continue; collect the actual where `not-found` (exit 0, no hit) under reverse context as unavailable **with that diagnostic**, then actual tree and check results under project health. Assert the ordered report includes all five axes in both cases; an exit code alone is not a computed axis.
6. In `vibevm/vibespecs/common/PROP-091-vibesdd-flow-package.xml` change only the opening tag of VIBESDD-SKILL-INSPECT from `status="spec/done"` to `status="impl/done"`.

**Not in this entry.** No new tool, kernel state machine, tracked projection, baseline authoring shortcut or acceptance verdict.

Entries that write `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.14/vibe.toml`, `vibevm/vibespecs/common/PROP-091-vibesdd-flow-package.xml` run one after another.
