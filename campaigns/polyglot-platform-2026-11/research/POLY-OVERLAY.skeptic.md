# POLY-OVERLAY skeptic list

Skeptic pass over the 21 entries `entries/POLY-OVERLAY-*.md` and
`research/POLY-OVERLAY.entries.json`. One line per problem: entry, kind, fix,
done or not. Planner decisions applied: D1 fold byte-stability is a round trip
in the document's own form (FOLD-WRITE-NATIVE amended, no entry edits it); D2
unit rules are `vibe_specdoc::unit_rule_violations` (POLY-MODEL-CHECK), no
private copy; D3 one diagnostic envelope `vibe_dialect::Diagnostic`
(POLY-DIALECT-CRATE), no local `ChangeDiagnostic`; D4 `vibe change` base
contract `run(...) -> anyhow::Result<Option<u8>>`, exit 1 without error is
`Ok(Some(crate::exit_code::GENERAL))`.

Status: complete (see the end of the list). Entries verified without change are listed first.

Verified without change so far: DELTA-1 (every row of its refusal table traced
by hand; `declarant_path`, `ChangeManifest::coordinate`, the doctest setup,
`mod.rs` 391 lines), DELTA-2 (the three fixed vectors recomputed in Python from
the PROP-080 framing: all equal), DELTA-3 (registry blocks, codegen path,
`format_id_completeness`, corpus kinds), WORK-1 (no `WorkItem {` literal, every
refusal row), MODEL-2 (named-section writer form of `SESSION`, `Unit.fact`,
`Fact.id`, `State::Void`, `vibevm/vibespecs` root).

## Problems

- MODEL-1, decision 3: defines its own `Severity`, `ChangeDiagnostic` and `pub mod code`; replace with `vibe_dialect::Diagnostic` / `Severity` / code constants, add `vibe-dialect.workspace = true` to `crates/vibe-requirements/Cargo.toml`, depend on POLY-DIALECT-CRATE. Done (model.rs imports only `vibe_dialect::Diagnostic`, the crate-root re-export PROP-081 guarantees; index updated).
- PINS-1, decision 3: `PinReport.diagnostics: Vec<ChangeDiagnostic>` and `Severity::Warning`, `code::*`; switch to the dialect envelope, depend on POLY-DIALECT-CRATE. Done (import rule by `grep "pub mod diagnostic"`; index updated).
- PINS-1, hidden prerequisite (minor): test 6 calls the `pub(crate)` helpers `replaced`/`retexted`, which `use super::*` does not bring in; name the import `use super::freshness::{replaced, retexted};`. Done (plus `find_section`, tied to its uses).
- PINS-2, hidden prerequisite: Read first names `rebase.rs` of ADV-SDD-CHANGE-WRITE-2, which is not under Depends on; the algorithm needs nothing from it. Point to `plan_change_migration` in `change/migration.rs` (exists today) instead. Done.
- PINS-3, decision 4: states the old `-> anyhow::Result<()>` dispatcher; arm must be `pin::run(ctx, args).map(|()| None)`. Done.
- PINS-3, contradicts PROP-080 REPORTS-PRINTED-EXACTLY: `ctx.emit_json` stamps `invoked_by`/`unattended` members onto the document when `VIBE_INVOKED_BY`/`VIBE_UNATTENDED` are set; print `println!("{}", serde_json::to_string_pretty(&report)?)` like the base `check`. Done.
- PINS-3, hidden prerequisite: Read first names `commands/change/rebase.rs` of ADV-SDD-CHANGE-WRITE-4, not under Depends on. Done (dropped; the exact `write_atomic(..).map_err(PublishError::into_report)` call is in the decisions; Read first back to 8 files).
- PINS-5, decision 4 / wrong code fact: the check renderer is the private `fn check` in `commands/change/mod.rs` (fixed READ-3), not a file "moved by WRITE-3"; narrow Write from `commands/change/*.rs` to `mod.rs`, state `Ok(Some(crate::exit_code::GENERAL))`. Done (index write list updated).
- MODEL-2, wrong cross-reference: says LIVE-UNIT becomes impl/done in PLAN-2; PLAN-1 flips it (target-state check). Done.
- PINS-1, wrong cross-reference: says ALREADY-APPLIED becomes impl/done in PLAN-2; PLAN-1 flips it. Done.
- PLAN-1, check that cannot pass: test 4 asserts `diagnostics[0]` is the stale-base diagnostic of op-1, but diagnostics are in fold order and the `remove` op-2 (unpinned-base) comes first; assert `[0]` unpinned-base of op-2 and `[1]` the stale-base literal, find rows by id. Done.
- PLAN-1, trap for a later entry: test 3 moves the scenario `#SESSION-ENDS-WHEN-IDLE` under `#REQUIREMENTS` (not a `req`); PLAN-4 then refuses it (`scenario-parent`) and a `diagnostics.len() == 1` assertion would break PLAN-4's run of the fold tests. Move it under `#LEGACY-GRACE` (a `req`) and pin the diagnostics exactly. Done (traced through PLAN-2..4: no conflict, child accounting passes, no new unit-rule violation, ids unique).
- PLAN-1/2/3, decision 3: `ChangeDiagnostic`, `Severity`, `code::*` in reports and steps; switch to the dialect envelope and constants, PLAN-1 depends on POLY-DIALECT-CRATE. PLAN-1 done (index updated); PLAN-2 and PLAN-3 done (constants via the `plan.rs` import; both depend on PLAN-1, so on the crate).
- PLAN-4, decision 2: private `fold/rules.rs` re-implements the four structural rules and an id rule; call `vibe_specdoc::unit_rule_violations`, check ids by writing and reading back each result document, keep only child accounting local (`fold/invariants.rs`), depend on POLY-MODEL-CHECK. Done (new violations = messages absent before; read-back in the document's own form gives `ids-unique`; all five test rows re-traced; index write list and depends updated).
- PLAN-5, decision 4: `apply::run -> anyhow::Result<()>` with `bail!` after printing the plan; must return `Ok(Some(crate::exit_code::GENERAL))`, arm `=> apply::run(ctx, args),`; print with `println!`. Done (stale `composition/outcome.rs` envelope pointer removed).
- APPLY-1, decision 1: step 6 amends FOLD-WRITE-NATIVE and the decisions/Read first argue for it; remove the amendment, cite the amended fact. Done (tests already used the own-form round trip; step 6 now only flips statuses).
- APPLY-1, write area too small: tells the executor to extend `wording`, a private fn of `fold/plan.rs`, which is not in Write; give `apply.rs` its own wording for the codes it adds. Done (input drift gets its own message `the file changed after the fold read it`).
- APPLY-1, decision 3: `FoldResult.diagnostics: Vec<ChangeDiagnostic>`, `code::*`; depend on POLY-DIALECT-CRATE. Done (index updated).
- APPLY-2, decision 4: `bail!` after printing the result; `Ok(Some(crate::exit_code::GENERAL))`, `println!`. Done.
- CLOSE-1, wording invites an edit outside Write: "the digest-form check shared with `validation.rs`" (private, and neither file is in Write); say closure.rs writes its own private `fn digest`. Done.
- CLOSE-2, decision 3: `CloseReport.diagnostics`, `Severity`, `code::NOT_APPLIED`; depend on POLY-DIALECT-CRATE. Done (index updated).
- CLOSE-3, decision 4: `close::run -> Result<()>` with `bail!` after printing; `Ok(Some(GENERAL))`, arm `=> close::run(ctx, args),`, `println!`; Read first still describes `ctx.emit_json` and the `bail!`. Done.
- MODEL-1, hidden prerequisite (minor): tests use `ChangeDelta`, `DeltaPayload`, `DeltaErrorKind` unqualified, which `use super::*` does not bring in; name the import. Done.
- Index check (script over the 21 files and the JSON): ids, Write, Check and Depends on match line by line, every dependency resolves (entry, capability or base entry), no cycle. Done, no problem left.
- Read first over 8 files (packet limit): APPLY-1 10, CLOSE-3 10 (both before this pass), MODEL-1 9, CLOSE-2 9 (one added by the decision-3 pointer). Done (inlined the signatures the executor needs: `read_source_bytes`, the `project`/`load` fixtures, `write_atomic`, `ClosureRecord::parse_str`; dropped `report_cases.rs`, `pin.rs`; every list now names at most 8 files to read).
- CLOSE-3, dangling pointer after the trim: "resolve the node as `pin.rs` does" with `pin.rs` no longer in Read first; now `apply.rs`. Done.
- Trap 21 check (clap tree walkers): only `top_level_policy_inventory_matches_clap` enumerates subcommands, and only top-level ones; the new `change` verbs need no other edit. Checked, no problem.
- Coverage gap, planner decision of 07:33 (after this pass started): PROP-080 FOLD-NATIVE-CHANGE-TARGETS-NATIVE-DOCUMENTS (a native change whose target, parent or added address lies in a lowered tree is refused in step 5 with `unsupported-target-format`, naming the dialect source) has no entry; every other behavioural fact maps to exactly one entry (script check). New entry POLY-OVERLAY-PLAN-6 (next free number of the fold-plan capability), depends on POLY-OVERLAY-PLAN-1 and POLY-DIALECT-ROW. Done (DocumentSet gains `mounts` from the node's dialect rows; step 5 refuses first; two tests, with and without the row; fixture row checked against POLY-DIALECT-ROW-1's rules; index row added, order 165; fact map now: every behavioural PROP-080 fact flipped by exactly one entry, only the six dialect-half facts and the three open items stay).
- Import paths of the envelope, guessed by a grep rule while POLY-DIALECT was not decomposed: POLY-DIALECT-CRATE-1 (written during this pass) declares `pub mod diagnostic;`, re-exports `Diagnostic` and `Severity` from the root, keeps the 28 code constants in `vibe_dialect::diagnostic`, and adds `vibe-dialect` to `[workspace.dependencies]`. Done (PINS-1, PLAN-1/2/4/6, APPLY-1, CLOSE-2 now state exact `use` lines; all 14 constants the fold uses exist by name). POLY-MODEL-CHECK-1 re-exports `UnitRule`, `UnitRuleViolation`, `unit_rule_violations` from the `vibe_specdoc` root, as PLAN-4 assumes.

Status: complete. 22 entries (21 reviewed, 1 added), index consistent.

## Questions for the planner (entries keep the default named)

1. PROP-080 ALREADY-APPLIED says an already applied operation "never refuses a fold", but FOLD-STEPS runs step 3 (conflicts) before step 4 marks it, so an already applied operation that takes part in a contradiction gets `conflicting-operations`. Default: FOLD-STEPS order (PLAN-2).
2. POLY-OVERLAY-PLAN-6 was added for the 07:33 decision (FOLD-NATIVE-CHANGE-TARGETS-NATIVE-DOCUMENTS); it makes POLY-OVERLAY depend on POLY-DIALECT-ROW. Confirm the owner, or drop it. Edge of the same fact: a native `remove` of a unit in a lowered tree whose mirror file is absent is marked already applied in step 4 before step 5 can refuse it.
3. PROP-080 documents are printed with `println!` + `serde_json::to_string_pretty` (REPORTS-PRINTED-EXACTLY, like the base `check`), never `ctx.emit_json`, which stamps `invoked_by`/`unattended`; the base writing verbs (WRITE-3/4) use `ctx.emit_json` for their own reports. One rule for all `vibe change` verbs?
4. `crates/vibe-requirements/src/lib.rs` documents the crate as read-only; APPLY-1 and CLOSE-2 make it write files (DESIGN section 13 puts the fold there). No entry edits that doc.
5. DESIGN.md C-5 step 7 still says byte-stability is "`ByteStable` under `vibe_specdoc::convert`", against the amended PROP-080 FOLD-WRITE-NATIVE (the PROP wins by DESIGN section 12; the design text is stale).

## Planner answers (applied)

- (1) Accepted as written: conflicts first. No change.
- (2) PLAN-6 stays; FOLD-NATIVE-CHANGE-TARGETS-NATIVE-DOCUMENTS amended (address alone, before step 4). PLAN-6 now checks between the step 3 slot and step 4, from the first document-path segment and `docs.mounts` only; unpinned operations on a lowered document get `unsupported-target-format`; new test `a_missing_mirror_file_is_still_a_lowered_document` (fixture without the mirror file: the `remove` is not already applied, the `add` is not target-missing, `file == None`). Outcome and index title updated. Done.
- (3) No change.
- (4) APPLY-1 now edits the crate doc of `crates/vibe-requirements/src/lib.rs` (title line, "The query is read-only", a six-line paragraph naming `change::fold` and `change::close`) and the first line of `change/mod.rs` (two exact lines); `lib.rs` added to its Write and index row. Done.
- (5) Done by the planner.
- Found while applying (4): POLY-PROCESS-STATUS-1 adds `vibe-dialect.workspace = true` to `crates/vibe-requirements/Cargo.toml` unconditionally; MODEL-1 adds it first, so the later line would be a duplicate key. MODEL-1 now says "unless that exact line is already there"; POLY-PROCESS-STATUS-1 (not in this pass) needs the same words. Reported.
