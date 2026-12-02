# VSDD-PACKAGE-SKILLS-2

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** The projected build skill resumes the next unfinished task and distinguishes an observed test run from an edge alone.

**Write.** `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.14/vibe.toml`, `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.14/vibevm/vibespecs/skills/vibesdd-build/SKILL.md`, `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.14/vibevm/vibespecs/skills/vibesdd-build/references/evidence.md`, `crates/vibe-cli/tests/vibesdd_project_build.rs`, `vibevm/vibespecs/common/PROP-091-vibesdd-flow-package.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test vibesdd_project_build vibesdd_project_build_contract -- --exact`

**Depends on.** `VSDD-PACKAGE-SKILLS-1`, `VSDD-REVIEW-COVERAGE-S4`, `VSDD-PROCESS-GATES`

**Read first.**
- `vibevm/vibespecs/common/PROP-091-vibesdd-flow-package.xml`: VIBESDD-SKILL-BUILD and VIBESDD-SKILLS.
- `crates/vibe-cli/tests/vibesdd_package/support.rs`: `exercise_package` real consumer fixture.
- `crates/vibe-cli/tests/cli_skill.rs`: list/installation JSON and project-scope result.
- `crates/vibe-agent-projection/src/pkgskill/projection.rs`: `DeclaredSkillFilter::new`, `prepare_declared_skill_projection`.
- `crates/vibe-agent-projection/src/pkgskill/projection/closure.rs`: `unresolved_references`, including source skips and root fallback.
- `vibevm/vibespecs/common/PROP-087-change-review-replay-and-coverage.xml`: REVIEW-ADDRESSES, COVERAGE-EVIDENCE and COVERAGE-REPORT.
- `specmap.toml`: host mapper fields for crate discovery and specs roots.
- `crates/vibe-cli/tests/vibesdd_package/projection.rs`: `project_skill` fixture helper.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-SKILL-BUILD`. Status: VIBESDD-SKILL-BUILD becomes impl/done in this entry.

**Decisions already made.**
- One skill, two files, one manifest table; target <250 changed lines including tests. Baseline wc: all Write files 0 except PROP-091 (33). Manifest starts at 0 at planning commit; extend predecessor text by six lines only. No Cargo dependency, command, package Rust code, error or public library item. Test modules start with specmark::scope!; test verifies the named fact. No src growth above 600, no production unwrap/expect, cargo fmt, clippy -D warnings, public doctests and implements coverage unchanged. Lead regenerates specmap.json.
- ID in recipes means the retained change id; REF is the actual merge target. Keep reference files in this skill directory. Product instructions stay in package data, executable checks only in the host test crate. No claims inferred from file presence or from test fixture text alone.

**Tests and steps.**
1. Append this table after prior skills in `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.14/vibe.toml` unless that exact row is already there. Do not deduplicate individual keys across different rows. Add each line unless that exact line is already there in the same row.
```toml
[[skill]]
name = "vibesdd-build"
path = "vibevm/vibespecs/skills/vibesdd-build"
description = "Resume retained work and report observed test evidence."
include = ["SKILL.md", "references/**"]
```
2. Write `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.14/vibevm/vibespecs/skills/vibesdd-build/SKILL.md` exactly (terminal LF):
````markdown
---
name: vibesdd-build
description: Resume retained work and report observed test evidence.
---

## Resume
Read intent, acceptance, retained work and current diff. Run `vibe change check ID` and `vibe process status --change ID --with-gates`. Reconcile actual code, tests and outstanding tasks, name the next unfinished task and resume it even when every artifact exists. Neither file presence nor a satisfied gate proves implementation.
Make scoped code and test edits, including outside artifact paths. Never edit baseline units directly. Add a verifies edge on the test naming the exact requirement. Use `vibe coverage --change ID` to find missing edges or runs. Execute the identified tests and record observed output with the adapter below. End with commands and observed results, not acceptance.

[Recipe](references/evidence.md)
````
3. Write `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.14/vibevm/vibespecs/skills/vibesdd-build/references/evidence.md` exactly (terminal LF):
````markdown
# From observed test output to evidence
Use a test attribute such as `#[specmark::spec(verifies = "spec://org.fixture/demo/principles#CAP")]`. For one clean Git revision capture the full HEAD before running and confirm the same clean HEAD after; retain the run log and its unique run id. Use `cargo test -p receipts --lib tests::cap -- --exact` and require that the named libtest case actually ran. Map the exact Cargo target and module/item in its log to the unique mapped crate_name and fully qualified symbol; never infer identity from a bare test name. Use the named test result line: ok means pass, FAILED means fail. No matching observed case, ambiguous mapping or missing log supplies no record. Never convert a command exit alone into a passing observation.
Write a JSON array under the project root at the caller-provided evidence path, with string fields commit (captured full OID), run_id (observed run identifier), crate_name, symbol (both mapped exactly) and outcome (pass or fail). Use a JSON serializer; no template pass records. Keep evidence outside the tracked baseline and map inputs. Run `vibe coverage --change ID --evidence PATH` with that path. An edge without eligible evidence remains edge-present-run-not-observed; stale, dirty, failed or mismatched evidence cannot verify an address. Report each expected address and its actual state.
````
4. Use the prerequisite `project_skill` helper unchanged; it validates the installed manifest, calls the real projection library and CLI, and compares both projected files with the installed sources.
5. In `crates/vibe-cli/tests/vibesdd_project_build.rs` include `#[path = "vibesdd_package/support.rs"] mod support;` and `#[path = "vibesdd_package/projection.rs"] mod projection;`. Add `#[test]` and `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-SKILL-BUILD")]` on `fn vibesdd_project_build_contract()`. Call `support::exercise_package()` (manifest parsing, boot budget, installed fold and `vibe check`), keep tempdir alive, then `projection::project_skill(&root,&user,"vibesdd-build","evidence.md")`. Check the projected body has the ordered Resume instructions, scoped code/test edits and verdict boundary; check the adapter has the exact five evidence member names, separate observed ok/FAILED branches, identity and clean revision checks and the --evidence invocation. Use the folded live `#FIRST` as the verifying target, **not** the already-applied change. In the consumer create a new open change, write intent/acceptance and pin one unapplied retext to `spec://org.fixture/demo/principles#FIRST` with a different body. Configure the scratch host map to scan this native spec and an offline `receipts` library crate in the scratch workspace. Its unique `tests::cap` is a real test of a receipt cap (reject attempt four); attach a `#[specmark::spec(verifies = "spec://org.fixture/demo/principles#FIRST")]` attribute using the local specmark crate. Require the map reports exactly one verifying item for that address. Initialize scratch-only Git, ignore `/observations.json` and build output, generate the local Cargo.lock offline before committing all map/test/change inputs, and capture the full clean HEAD. Use the projected coverage argv with the **open** ID in JSON mode. With no evidence and then an ignored `observations.json` containing `[]`, require `snapshot.map_state=clean`, `evidence_policy=eligible`, **one** row for `#FIRST`, `coverage_state=edge-present-run-not-observed`, that verifying edge and `observations=[]`. Execute the projected exact `cargo test -p receipts --lib tests::cap -- --exact` offline in the scratch workspace with an external target dir; assign a unique run id, retain stdout/stderr with that id outside the project. Require exit 0, libtest result line naming exactly `tests::cap` and ending in `ok` and one passed case. Confirm unchanged clean HEAD; match the observed target and item to the single edge's exact `crate_name,symbol`, serialize the five evidence fields from that run, never from a canned pass. Execute projected `coverage --change ID --evidence PATH` with the same substitutions and JSON output; require the same single address and edge, same evaluation/map OIDs, `verified-observed` and exactly that run's observation. Repeat with `[{"outcome":"pass"}]`: exit 1 and no report.
6. In `vibevm/vibespecs/common/PROP-091-vibesdd-flow-package.xml` change only the opening tag of VIBESDD-SKILL-BUILD from `status="spec/done"` to `status="impl/done"`.

**Not in this entry.** No new tool, kernel state machine, tracked projection, baseline authoring shortcut or acceptance verdict.

Entries that write `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.14/vibe.toml`, `vibevm/vibespecs/common/PROP-091-vibesdd-flow-package.xml` run one after another.
