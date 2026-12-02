# VSDD-PACKAGE-SKILLS-1

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** The projected change skill starts a local or cited change and checks each pin before handing off to build.

**Write.** `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.14/vibe.toml`, `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.14/vibevm/vibespecs/skills/vibesdd-change/SKILL.md`, `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.14/vibevm/vibespecs/skills/vibesdd-change/references/start.md`, `crates/vibe-cli/tests/vibesdd_project_change.rs`, `crates/vibe-cli/tests/vibesdd_package/projection.rs`, `vibevm/vibespecs/common/PROP-091-vibesdd-flow-package.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test vibesdd_project_change vibesdd_project_change_contract -- --exact`

**Depends on.** `VSDD-PACKAGE-CORE-3`, `VSDD-FOUNDATION-LOCAL-CHANGE`, `VSDD-FOUNDATION-CHANGE-OP`

**Read first.**
- `vibevm/vibespecs/common/PROP-091-vibesdd-flow-package.xml`: VIBESDD-SKILL-CHANGE and VIBESDD-SKILLS.
- `crates/vibe-cli/tests/vibesdd_package/support.rs`: `exercise_package` real consumer fixture.
- `crates/vibe-cli/tests/cli_skill.rs`: list/installation JSON and project-scope result.
- `crates/vibe-requirements/src/change/capture.rs`: `capture_origin`, lock/slot record digests.
- `crates/vibe-agent-projection/src/pkgskill/projection.rs`: `DeclaredSkillFilter::new`, `prepare_declared_skill_projection`.
- `crates/vibe-agent-projection/src/pkgskill/projection/closure.rs`: `unresolved_references`, including source skips and root fallback.
- `crates/vibe-core/src/manifest/package/skill.rs`: `SkillDecl::validate`.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-SKILL-CHANGE`. Status: VIBESDD-SKILL-CHANGE becomes impl/done in this entry.

**Decisions already made.**
- One skill, two files, one manifest table; target <250 changed lines including tests. Baseline wc: all Write files 0 except PROP-091 (33). Manifest starts at 0 at planning commit; extend predecessor text by six lines only. No Cargo dependency, command, package Rust code, error or public library item. Test modules start with specmark::scope!; test verifies the named fact. No src growth above 600, no production unwrap/expect, cargo fmt, clippy -D warnings, public doctests and implements coverage unchanged. Lead regenerates specmap.json.
- ID in recipes means the retained change id; REF is the actual merge target. Keep reference files in this skill directory. Product instructions stay in package data, executable checks only in the host test crate. No claims inferred from file presence or from test fixture text alone.

**Tests and steps.**
1. Append this table after prior skills in `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.14/vibe.toml` unless that exact row is already there. Do not deduplicate individual keys across different rows. Add each line unless that exact line is already there in the same row.
```toml
[[skill]]
name = "vibesdd-change"
path = "vibevm/vibespecs/skills/vibesdd-change"
description = "Start a local or bound change with intent, acceptance and pinned operations."
include = ["SKILL.md", "references/**"]
```
2. Write `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.14/vibevm/vibespecs/skills/vibesdd-change/SKILL.md` exactly (terminal LF):
````markdown
---
name: vibesdd-change
description: Start a local or bound change with intent, acceptance and pinned operations.
---

Start a local change with `vibe change new --title "Limit retries"`. For a bound change, cite each installed origin document separately. Never pass a bare package coordinate. Use the retained change id in subsequent commands.
Write intent and acceptance before the first operation. Ask only when an unknown changes the contract, never to confirm the stated intent. Use `vibe change op` with `--pin`, one operation at a time. End with `vibe change check ID` and inspect each operation for `fresh`; an exit code alone is not freshness. Report operations and hand off to build, not acceptance.

[Recipe](references/start.md)
````
3. Write `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.14/vibevm/vibespecs/skills/vibesdd-change/references/start.md` exactly (terminal LF):
````markdown
# Start and pin
For a bound change use this form; grouping by installed package and rejecting duplicate citations belong to the origin reader:
```
vibe change new --title "Limit retries" --from spec://org.acme/payments/common/limits#CAP --from spec://org.acme/audit/common/events#LOG
```
Intent: cap retries to avoid duplicate receipts. Acceptance: a fourth attempt is refused without writing a receipt. A material unknown is whether attempts reset on retry or on a new payment: `vibe change ask ID "When does the attempt count reset?"`. Record the answer before an operation that depends on it. For a known cap in a local project named org.fixture/demo:
```
vibe change op add --change ID --target spec://org.fixture/demo/principles#CAP --parent spec://org.fixture/demo/principles --title Cap --kind req --key Cap --body "Refuse a fourth attempt." --pin
vibe change check ID
```
Use retext for wording changes; never edit a baseline unit outside a fold.
````
4. Implement shared test-only `pub(super) fn project_skill(root: &std::path::Path, user: &vibe_test_support::UserScratch, name: &str, reference: &str) -> (String,String)`. Read the installed slot with Manifest::read; require exactly one row for that name, its path and nonempty description, run row.validate(). Read `--json skill list` in the consumer and find its actual owning package. Directly call `vibe_agent_projection::pkgskill::prepare_declared_skill_projection(root, &DeclaredSkillFilter::new(&[name.to_owned()], Some("claude")), vibe_agent_projection::agents::Scope::Project)`; require `unresolved_references().unwrap().is_empty()`. Run `--json skill install --agent claude --scope project --skill NAME --yes`; assert a result for NAME and empty unresolved_references, open both `.claude/skills/NAME/SKILL.md` and `.claude/skills/NAME/references/REF`, compare their bytes against the installed package tree and return UTF-8 strings. Assert exactly the intended relative Markdown link, no foreign link, and both files regular; projection can otherwise fall back to a consuming-project file or skip missing sources.
5. In `crates/vibe-cli/tests/vibesdd_project_change.rs` include `#[path = "vibesdd_package/support.rs"] mod support;` and `#[path = "vibesdd_package/projection.rs"] mod projection;`. Add `#[test]` and `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-SKILL-CHANGE")]` on `fn vibesdd_project_change_contract()`. Call `support::exercise_package()` (manifest parsing, boot budget, installed fold and `vibe check`), keep tempdir alive, then `projection::project_skill(&root,&user,"vibesdd-change","start.md")`. Verify the installed recipe retains both complete --from addresses on one command, intent and acceptance before op, conditional ask and the final check. Run the projected local `change new` argv verbatim (preserve the quoted title as one argument; never evaluate shell text); identify the single newly created change directory, parse `change.toml` and assert title `Limit retries` and zero origins. Fill the actual role files first, then execute the projected op/check argv with its real id and assert the fresh `#CAP` op has base absent. For the bound branch seed a second private offline registry with the flow's six-package required closure plus two new epoch-1, format-normal `kind=feat` packages `org.acme/payments@1.0.0` and `org.acme/audit@1.0.0`. Put a native spec under each package's `vibevm/vibespecs/common/`: `limits.xml` with `CAP` and `events.xml` with `LOG`, respectively (title root, one identified req section each). Init a scratch consumer from this registry, add both exact `feat:` requires and run the real offline install with this registry. Assert both locks and copied slots exist. Tokenize the single fenced bound command in the projected `references/start.md`, preserving the quoted title; run the extracted argv after `vibe` unchanged in this consumer. Require success, one new change with the same title, exactly two `[[origins]]` groups keyed by `feat:org.acme/payments@=1.0.0` and `feat:org.acme/audit@=1.0.0`, each with exactly its corresponding full fragment-bearing document address from step 3 and the manifest/document hashes from the installed slot record. A different flag, a missing capture or a repeated address must not pass.
6. In `vibevm/vibespecs/common/PROP-091-vibesdd-flow-package.xml` change only the opening tag of VIBESDD-SKILL-CHANGE from `status="spec/done"` to `status="impl/done"`.

**Not in this entry.** No new tool, kernel state machine, tracked projection, baseline authoring shortcut or acceptance verdict.

Entries that write `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.14/vibe.toml`, `vibevm/vibespecs/common/PROP-091-vibesdd-flow-package.xml` run one after another.
