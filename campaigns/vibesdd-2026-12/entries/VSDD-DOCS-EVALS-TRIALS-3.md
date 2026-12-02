# VSDD-DOCS-EVALS-TRIALS-3

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** The complete ten-trial suite witnesses inspectors, Markdown folding, brownfield non-promotion and the executable lesson on fresh binaries.

**Write.** `crates/vibe-cli/tests/trial_vibesdd.rs`, `crates/vibe-cli/tests/trial_vibesdd/closure.rs`, `vibevm/vibespecs/common/PROP-092-vibesdd-lessons-evals-and-trials.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test trial_vibesdd trial_07_to_10_complete_real_binary_suite`

**Depends on.** `VSDD-DOCS-EVALS-TRIALS-2`, `VSDD-DOCS-EVALS-LESSON-2`, `VSDD-INSPECTORS-TOMBSTONE-CODE`, `VSDD-INSPECTORS-S1-WHERE`, `VSDD-INSPECTORS-S2-TREE`, `VSDD-INSPECTORS-S3-COMPAT`, `VSDD-INSPECTORS-HELP`, `VSDD-SPECDOC5-SLOTS-FOLD`, `VSDD-PACKAGE-SKILLS`, `VSDD-PACKAGE-CORE`

**Read first.**
- `vibevm/vibespecs/common/PROP-092-vibesdd-lessons-evals-and-trials.xml`: TRIALS-SUITE, TRIALS-LIST and TRIALS-ARE-DONE.
- `crates/vibe-cli/tests/trial_vibesdd/support.rs`: real scratch and report helpers.
- `crates/vibe-cli/tests/vibesdd_support/lesson.rs`: check_first_hour.
- `crates/vibe-cli/src/commands/specmap.rs`: package_dir and MAP_FILENAME.
- `crates/vibe-cli/src/commands/skill/mod.rs`: unresolved_references and result rows.
- `vibevm/vibespecs/common/PROP-089-system-inspectors-and-facade.xml`: WHERE-HIT-REPORT, tree v2, COMPAT-REPORT.
- `vibevm/vibespecs/common/PROP-090-specdoc5-reversible-markdown.xml`: grammar and digest equivalence.
- `crates/vibe-cli/tests/vibesdd_project_adopt.rs`: declared native work, note and no-promotion closure.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-092#TRIALS-SUITE`, `spec://org.vibevm.core/vibevm/common/PROP-092#TRIALS-LIST`, `spec://org.vibevm.core/vibevm/common/PROP-092#TRIALS-ARE-DONE`. Status: TRIALS-SUITE, TRIALS-LIST and TRIALS-ARE-DONE become impl/done in this entry.

**Decisions already made.**
- Baseline wc -l: suite and test modules 0 at planning commit, PROP-092 24. No existing src growth; keep total changed lines ≤500, per-module <600. Target budgets: support 90, first 300, coordination 300, closure 360. Ordinary Cargo-discovered vibe-cli integration test. First Rust item specmark::scope! at TRIALS-SUITE; annotate each test with #[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-092#TRIALS-LIST")]. No public library surface, production unwrap/expect, new Cargo dependencies or specmap regeneration. cargo fmt; clippy -D warnings. VSDD-PACKAGE-CORE supplies the locally aligned real 1.0.14 workspace/lock; verify the Cargo-built binary version in the shared helper before use. Lead owns the repository map; no publishing, host-home reads or stale PATH binary.
- Every trial builds scratch inputs, never the output under test. `run` returns real stdout bytes, `report` its parsed JSON; make each trial function `pub(super)` for the terminal aggregate. Compare durable fields, not time or incidental output order. No conditional passes.

**Tests and steps.**
1. Register `#[path = "trial_vibesdd/closure.rs"] mod closure;` and `#[path = "vibesdd_support/lesson.rs"] mod lesson;` in trial_vibesdd.rs. To ensure the terminal entry check fails even after the first two test modules exist, use one new acceptance aggregator test `trial_07_to_10_complete_real_binary_suite`: call ten distinct trial functions in numerical order (first/coordination functions remain separately runnable `#[test]`s with `pub(super)` visibility; add visibility at their definition in their original entries). Final four named private functions below; no mock output or shared mutable project. Failure identifies trial number; the aggregate gate cannot pass by filtering down to an earlier test. No #[ignore].
2. Trial 7 `trial_07_inspectors`: init_flow consumer creates real static contributions via git-practices. Add canonical native D.xml with live `New` containing `One orchard receipt.`, void Old spec/void ref full D#New. `--json where "orchard receipt"`: unique hit, expected URI/layer project/editable path vibevm/vibespecs/D.xml. `tree --json --schema-version 2`: nonempty static contributions, for at least one match actual segment bytes to full lowercase SHA256 and first 12 hex; assert renamed_anchors has exact `{old_uri,heir_uri,document}` for D. Run `--help` and `change --help`: the six-question guide points to `change review`; review is a change subcommand, not a new root command. Separate package scratch versions org.demo/eval v1.0.0 (live Lost + Old + New) and v1.0.1 (Lost gone, Old tombstone, New live), no tombstone for Lost. `registry check-compat --path NEW --against OLD --json` prints completed vibe-anchor-compat/1 and exits 1: locate Lost with classification removed-without-tombstone. In new package write specmap.toml and crates/x/src/lib.rs as package_dir precedent, namespace org.demo/eval, annotation `#[spec(implements = "spec://org.demo/eval/D#Old")]` on fn legacy(); generate installed authority with ordinary `install --offline`, ensure no pre-existing carried map, then `specmap --path NEW`. Read only its generated `package.specmap.json`: code-edge-to-tombstone warning has original Old edge_context.uri, symbol for legacy, heir D#New; no rerouting. No seeded map or warning; static text, historical package trees and annotation are only inputs.
3. Trial 8 `trial_08_markdown_fold`: two fresh projects both org.demo/eval, same canonical document address D (one XML, one MD, never collocated). Seed Markdown and XML independently: Markdown literal below, XML title Domain id=root, section Limit title/key Limit kind=req label=domain:cash with `<status stage="spec" state="done"/>`, then `<relates verb="references" ref="spec://org.demo/eval/D#Peer"/>`, then `<p>Maximum is ten.</p>`; sibling Peer title Peer containing `<p>A live peer.</p>`. Canonicalize setup via real `spec fmt D.md` and `spec fmt D.xml` in their respective projects. Assert parsed model metadata against these literals so a jointly broken reader/writer cannot pass. In each project query `units --address-prefix spec://org.demo/eval/D#Limit --json`, `requirements` with same prefix and `check`; assert one nontruncated Limit row in each query at `spec://org.demo/eval/D#Limit`; assert kind=req, key=Limit and label=domain:cash on the units row. On requirements assert authoring.presence=marked and authoring.status={stage:spec,state:done}; it has no unit-kind field. Add local pinned retext of Limit with body `Maximum is nine.`; digests from both real delta.toml pins must equal one another and the independent `vibe_specdoc::unit_digest` of each input section. Preview checked-ok, then apply, require original extension, updated text and metadata/ordered relations/status survive and both postfold digests equal. No XML shadow baseline in Markdown tree.
```markdown
# Domain {#root}

## Limit {#Limit kind=req key="Limit" label="domain:cash"}
@status:spec/done
@relates:references spec://org.demo/eval/D#Peer

Maximum is ten.

## Peer {#Peer}

A live peer.
```
4. Trial 9 `trial_09_brownfield`: init_flow; for names vibesdd-change, vibesdd-build, vibesdd-review-fold, vibesdd-inspect, vibesdd-adopt use real `--json skill install --agent claude --scope project --skill NAME --yes`; assert requested projected file `.claude/skills/NAME/SKILL.md` exists (including each linked references file) and each independent unresolved_references array empty. Seed legacy refund(n)=n+1 plus characterization refund(10)==11 and record unchanged baseline bytes and requirements rows (not time-stamped report bytes). Execute the isolated legacy characterization (call refund(10), assert 11, log the actual argument/result and require a passing, nonzero test count). Read the projected vibesdd-adopt/SKILL.md and its references/track-l.md; assert their full promotion guard matches PACKAGE-SKILLS-5: only recorded owner selection permits a pinned norm; absent selection records `no norm yet`, closes work and leaves baseline untouched. Refuse missing or reversed policy in a scratch negative control. Drive the no-selection branch with the observed result and an explicit empty owner-selection input, not a prewritten observation: open the local change, render the actual value and no-selection decision as TOML comments beside work-observe in schema-1 work.toml; declare role work, normative=false, input=true. This trial checks the installed policy and binary closure, not actual human/LLM behavior; EVAL-08 is the separate deterministic paired evidence. No delta/operation. Real check, close, then requirements: closure exists with zero operations, observed bug stays in work, no new requirement, zero baseline impl/done rows for host coordinate, all baseline bytes unchanged. Do not simply query an empty fixture and call that adoption.
5. Trial 10 `trial_10_executable_first_hour`: call suite lesson::check_first_hour() so this invocation reruns `doc check --examples` on the genuine docs page, not cached lesson-test output: per-page matched >=8, differ/failed/skipped all zero. Finish the aggregate check only after each preceding real trial has run successfully.
6. Change only `status="spec/done"` to `status="impl/done"` on TRIALS-SUITE, TRIALS-LIST and TRIALS-ARE-DONE in PROP-092 after the aggregate passes. Do not claim that other campaign gates passed.

**Not in this entry.** Product changes, mocked verdicts, network access or editing other milestones.

Entries that write crates/vibe-cli/tests/trial_vibesdd.rs run one after another. Entries that write vibevm/vibespecs/common/PROP-092-vibesdd-lessons-evals-and-trials.xml run one after another.
