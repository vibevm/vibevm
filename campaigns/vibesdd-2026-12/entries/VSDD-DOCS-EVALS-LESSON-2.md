# VSDD-DOCS-EVALS-LESSON-2

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** The isolated First Hour page teaches a pinned local change from offline init to coverage and passes its nonvacuous golden gate.

**Write.** `vibevm/vibepacks/org.vibevm.core/vibevm-docs/v1.0.13/vibe.toml`, `vibevm/vibepacks/org.vibevm.core/vibevm-docs/v1.0.13/vibevm/vibespecs/start/vibesdd-first-hour.xml`, `vibevm/vibepacks/org.vibevm.core/vibevm-docs/v1.0.13/examples/hour-init/example.toml`, `vibevm/vibepacks/org.vibevm.core/vibevm-docs/v1.0.13/examples/hour-domain/example.toml`, `vibevm/vibepacks/org.vibevm.core/vibevm-docs/v1.0.13/examples/hour-local/example.toml`, `vibevm/vibepacks/org.vibevm.core/vibevm-docs/v1.0.13/examples/hour-add/example.toml`, `vibevm/vibepacks/org.vibevm.core/vibevm-docs/v1.0.13/examples/hour-review/example.toml`, `vibevm/vibepacks/org.vibevm.core/vibevm-docs/v1.0.13/examples/hour-preview/example.toml`, `vibevm/vibepacks/org.vibevm.core/vibevm-docs/v1.0.13/examples/hour-apply/example.toml`, `vibevm/vibepacks/org.vibevm.core/vibevm-docs/v1.0.13/examples/hour-close/example.toml`, `vibevm/vibepacks/org.vibevm.core/vibevm-docs/v1.0.13/examples/hour-coverage/example.toml`, `vibevm/vibepacks/org.vibevm.core/vibevm-docs/v1.0.13/examples/hour-coverage/tree/work/myproj/specmap.toml`, `vibevm/vibepacks/org.vibevm.core/vibevm-docs/v1.0.13/examples/hour-coverage/tree/work/myproj/crates/demo/src/lib.rs`, `crates/vibe-cli/tests/vibesdd_lesson.rs`, `crates/vibe-cli/tests/vibesdd_support/lesson.rs`, `vibevm/vibespecs/common/PROP-092-vibesdd-lessons-evals-and-trials.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test vibesdd_lesson first_hour_matches_only_its_documented_examples`

**Depends on.** `VSDD-DOCS-EVALS-LESSON-1`, `VSDD-FOUNDATION-INIT`, `VSDD-FOUNDATION-SPEC-NEW`, `VSDD-FOUNDATION-LOCAL-CHANGE`, `VSDD-FOUNDATION-CHANGE-OP`, `VSDD-REVIEW-CLI-MCP`, `VSDD-REVIEW-COVERAGE-S4`, `VSDD-PROCESS-BOOTSTRAP`, `VSDD-PACKAGE-CORE`, `VSDD-PACKAGE-SKILLS`

**Read first.**
- `vibevm/vibespecs/common/PROP-092-vibesdd-lessons-evals-and-trials.xml`: lesson facts.
- `vibevm/vibepacks/org.vibevm.core/vibevm-docs/v1.0.13/vibevm/vibespecs/start/first-project.xml`: run and expect.
- `vibevm/vibepacks/org.vibevm.core/vibevm-docs/v1.0.13/examples/empty/example.toml`: schema and ancestry.
- `crates/vibe-doc/src/examples/fixture.rs`: FixtureDecl, StepDecl.
- `crates/vibe-doc/src/examples/report.rs`: Report::render summary.
- `crates/vibe-cli/tests/cli_doc_examples_env.rs`: UserScratch and sandbox arguments.
- `crates/vibe-doc/src/examples/accept.rs`: format of expect, stderr and exit.
- `crates/vibe-cli/src/cli/doc.rs`: DocCheckArgs.only.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-092#FIRST-HOUR-PAGE`, `spec://org.vibevm.core/vibevm/common/PROP-092#FIRST-HOUR-FIXTURES`, `spec://org.vibevm.core/vibevm/common/PROP-092#FIRST-HOUR-GATE`. Status: FIRST-HOUR-PAGE, FIRST-HOUR-FIXTURES and FIRST-HOUR-GATE become impl/done in this entry.

**Decisions already made.**
- No installed PATH binary. VSDD-PACKAGE-CORE owns the local workspace/lock alignment from 1.0.13 to 1.0.14; assert the freshly built executable reports 1.0.14 before running examples; `UserScratch::vibe()` and examples using the same running executable must both meet the 1.0.14 floor. Incompatible binary fails, never skip. No version override, fixture floor edit or publish. Only standard sandbox normalization; no blanket replacement of digests, diagnostics or diffs.
- UTF-8 LF. Eight required subject steps plus preview = nine examples. Every id below has the distinct fixture `hour-` + id. Use `schema = 1`, `[fixture]`, optional `from`, `cwd` and `[[fixture.step]]` with `run` and optionally `cwd`; template parent states are built fresh, not carried across examples. Root fixture hour-init declares exactly these registry_packages (no `from`):
```toml
schema = 1
[fixture]
registry_packages = ["org.vibevm.world/vibesdd@1.0.14", "org.vibevm.world/git-practices@1.0.13", "org.vibevm.world/git-atomic-commits@1.0.13", "org.vibevm.world/git-conventional-commits@1.0.13", "org.vibevm.world/git-attribution-policy@1.0.13", "org.vibevm.world/git-autonomy@1.0.13", "org.vibevm.world/multi-user-planning@1.0.13"]
```
- New paths 0 lines; PROP-092 24 lines, status only. Keep diff ≤500 lines, no src files or public API. Scope both Rust files with FIRST-HOUR-GATE; verifies edges on test for the three exact facts above. No production unwrap/expect, no lib.rs doctests or implements annotations needed. cargo fmt, clippy -D warnings; lead owns specmap.json.

**Tests and steps.**
1. Insert `start/vibesdd-first-hour` exactly once after `start/first-project` in the introductory chapter of the docs slot manifest. Create the page with `spec` namespace `https://vibevm.org/spec/1`, title id `root` text `First hour on VibeSDD`, `status stage="doc" state="work" audience="user"`. Create nine titled sections in this order; each explains the command, expected result and what is not proved. Include one parsed example block per section, id = left field, run = right field, no pipes. Expand `ID` to `chg-0123456789abcdef0123456789abcdef` and `DOC` to `spec://local.myproj/myproj/domain` everywhere before writing. Each line is a separate command, not shell interpolation:
```text
init | vibe --offline init myproj --from-flow org.vibevm.world/vibesdd --registry ../registry
domain | vibe spec new domain.xml --title Domain
local | vibe change new --id ID --title "Return a receipt"
add | vibe --json change op add --change ID --op-id op-receipt --parent DOC --target DOC#RECEIPT --kind req --key Receipt --title Receipt --body "Return one receipt." --pin
review | vibe change review ID --format markdown
preview | vibe change apply ID --plan-only
apply | vibe change apply ID
close | vibe change close ID
coverage | vibe coverage --prefix DOC#RECEIPT
```
2. Recipes after init use cwd `work/myproj`. hour-domain derives hour-init and runs init above in `work`; hour-local derives hour-domain and runs domain; hour-add derives hour-local and runs local then uses append steps on `work/myproj/vibevm/vibespecs/changes/ID/intent.md` and `acceptance.md` respectively with `Return one receipt per request.\n` and `A request returns exactly one receipt.\n` (actual LF). Tell the reader to add those lines before the operation. hour-review derives hour-add and runs the same JSON add command verbatim; hour-preview and hour-apply each derive hour-review without steps. hour-close derives hour-apply and runs apply; hour-coverage derives hour-close and runs close. Every command uses its local fixture, including when filtered by a single example id. For the coverage fixture only, overlay `tree/work/myproj/specmap.toml` containing `namespace = "local.myproj/myproj"`, `scan_roots = ["crates/*"]` and `spec_roots = ["vibevm/vibespecs"]` on separate lines; include empty text `tree/work/myproj/crates/demo/src/lib.rs`. This is a declared map input, not a prebuilt map. No git checkout assumed.
3. For each command capture the actual normalized success streams once in a disposable copy using the freshly built compatible binary and the real offline inputs, inspect them, then hand-author the exact escaped XML goldens into the page. Captures must show the expected artifacts/states: local id, JSON add report with `operation.id == "op-receipt"` and `operation.base == "absent"` (parse the golden stdout to assert both), proposed receipt with checked-ok, applied and closed paths, one expected address without positive evidence. Reject refusals, omitted commands, and silently weakened goldens; use literal `expect` even for empty stdout. Empty stderr / exit 0 are asserted by omission, not ignored. Only named, meaningful stderr belongs in a golden. Do not use accept or force on the canonical page or in any gate.
4. Add reusable `pub(super) fn check_first_hour()` to `vibesdd_support/lesson.rs`. With a fresh UserScratch, temp sandbox and workspace-root cwd, run the real `vibe check --path DOCS_ROOT` on the docs package and require success, then run `doc check --examples --only start/vibesdd-first-hour.xml# --path` plus absolute docs root and `--sandbox` plus private temp subdir. Assert success and locate exactly one `examples:` line. Parse its comma-separated integer counts by label; matched >= 8; differ, failed, skipped, captured, re-blessed, unreadable page(s) all 0. Check distinct `ok` rows refer only to this page, with unique fixture per id, include the nine above and count equals matched. Unit-test the assertion helper against an all-zero summary and a skipped case in the same new test, both rejected. Positive check also snapshots page bytes before and after to prove read-only. Import helper using `#[path = "vibesdd_support/lesson.rs"] mod lesson;` and implement `first_hour_matches_only_its_documented_examples` calling it. This helper also supplies Trial 10 without copying the oracle.
5. After the check passes change only `status="spec/done"` to `status="impl/done"` in the three fact opening tags named above.

**Not in this entry.** A synthetic flow package, a network install, package-wide example totals or a gate that re-blesses output.

Entries that write vibevm/vibepacks/org.vibevm.core/vibevm-docs/v1.0.13/vibe.toml run one after another. Entries that write vibevm/vibespecs/common/PROP-092-vibesdd-lessons-evals-and-trials.xml run one after another.
