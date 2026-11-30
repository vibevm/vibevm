# Skeptic list: POLY-LINK and POLY-PROCESS

One line per problem: entry, kind, fix, done or not.
Entries: POLY-LINK-STATE-1..2, POLY-LINK-CHECK-1..2, POLY-LINK-CHANGES-1..4,
POLY-LINK-TRIALS-1..3, POLY-PROCESS-DATA-1, POLY-PROCESS-STATUS-1..2,
POLY-PROCESS-TRIAL-1.

## Progress

- started 2026-11-30; reading rules, plan, design done; all 15 entries read.
- verified: STATE-1 (vibe-facts facts, literal counts 8+1, StatusEl, State::Void,
  XML status/ref parsing, POLY-MODEL-UNITS-1/ROWS-1 contracts); STATE-2 and
  CHECK-1 (sources.rs loop, QueryError variants, wire PartialEq, slot fixture,
  host_coordinate refusal without group, POLY-MODEL-UNITS-7 contract).
- CHECK-2 verified (vibe-check crate); STATE-1/2, CHECK-1/2 fixes saved, index updated.
- CHANGES-1..4 verified and fixed; index updated (CHANGES-2 write/deps/facts).
- TRIALS-1..3 verified (decision 5: file registry pattern as in cli_install_source_evidence / locked_version_move; spec_format under [project]; fixtures literal).
- PROCESS-DATA-1, STATUS-1/2, TRIAL-1 verified and fixed.
- final pass done: PROP citations of all 15 entries resolve; both index files are valid JSON.

## Problems

- STATE-2 | wrong code fact | `units_query`, the known-address set and recipe 4 `observation_id` are POLY-MODEL-UNITS-7's (not -3); step 5 names the wrong tests; point to UNITS-7 and DIALECT-SCAN-7 | done
- STATE-1 | wrong code fact (minor) | no production `AuthoredUnit`/`AuthoredFact` literal exists in `scan/dialect.rs` (DIALECT-SCAN calls `collect_units`/`authored_facts`); `AuthoredUnit` already ends with `origin` (DIALECT-SCAN-5), so `tombstone` follows it; a grep hit that is a return type (`-> &'a AuthoredUnit {`) is no literal | done
- CHECK-1, CHECK-2 | decision contradicts PROP-081 DIAGNOSTIC-FIELDS / DESIGN L-6 | for a unit of a host dialect source `AuthoredUnit.document` is the lowered path `vibevm/vibespecs/<mount>/<doc>.xml` (the mirror), so findings would send users to a generated file; `UnitLink` takes `origin.file` and gains `line: Option<u32>` (`origin.start_line`), the cell passes it; CHECK-1 gets a test with an OpenSpec host row and depends on POLY-OPENSPEC-BASELINE; index updated | done
- CHANGES-1 | invitation to complete a structure | Read first names `DocumentSet.mounts` (POLY-OVERLAY-PLAN-6); filling it would make WRITEBACK's dialect fold (`plan_input` runs the PLAN-6 mount check) refuse every dialect operation; add the decision that `mounts` stays empty | done
- CHANGES-1 | verified, no defect | op ids (sha256 recipe), pins format, `LoweredChange`/`LoweredOperation`/`Operation`/`BasePin`/`OperationState` fields, `dialect_rows`, `capture_dialect_tree`, FEATURE-NAME, rules (no diagnostic for its fixtures), FROM/TO with or without backticks, WRITEBACK-PINS-2/APPLY-1 rely on its locals and names; no fold logic here (decision 2 holds: `FoldInput` is WRITEBACK-APPLY-1's) | n/a
- CHANGES-2 | planner decision 1 not applied | it introduces `vibe-dialect-change-report/1`: add PROP-080 DIALECT-CHANGE-REPORT (impl/done) after FOLD-RESULT-REPORT, append one sentence to PROP-071 CHANGE-COMMANDS and CHANGE-MCP-QUERY, depend on ADV-SDD-CHANGE-READ-3/-4, PROP files in Write | done
- CHANGES-3 | wrong reference | Read first names `commands/dialect.rs` (POLY-DIALECT-CLI-2) though the entry does not depend on POLY-DIALECT-CLI; say the file may be absent and nothing is taken from it | done
- CHANGES-4 | stale contract text | the `change_query` descriptor says structuredContent is one of three documents; a dialect `show` returns a fourth; give the exact new description (no test pins it) | done
- CHECK-2 | verified, no defect | `SpecAddress::parse` refuses `spec://org.example/demo#Rule` (MissingDocPath) while the RELATES reader accepts it; `CheckId` has no match outside vibe-check; oracle/lib_tests names exist; no dependency cycle; `vibe-requirements` is in `[workspace.dependencies]` | n/a
- TRIALS-3 | check cannot pass (wrong code fact) | `requirements["requirements"] == 1` reads the report's format epoch (`REQUIREMENTS_EPOCH` = 2), not a count; assert exactly one row with the requirement's address; index title updated | done
- CHANGES-2 (and the tests of CHANGES-3, -4) | wrong code fact, checks cannot pass | `ChangeId::parse` accepts every bootstrap name (`[A-Za-z0-9_-]+`), so the rule "an id that ChangeId::parse accepts names the native change" sends `remember-me` to the native reader and the tests expecting the dialect report fail; rule rewritten to PROP-084 STATUS-CHANGE-SELECTION (native candidate = `<specs root>/changes/<id>/change.toml` exists, recorded in the new field `DialectChanges::native` by `native_ids`; `resolve(read, id)` keeps its signature for WRITEBACK), `AmbiguousChange { id, candidates }` with PROP-084's text, tests extended (native clash) | done
- STATUS-2 | planner decision 4 | budget sentence now states 581 lines at planning before ADV-SDD-CHANGE-READ-3 adds `change` (+2), the other new commands (`units` +2, `dialect` +2) and its own +1; last line already names `command_progress.rs` | done
- STATUS-1 | open decision | `edition_process(..)` returns `Option` and nothing said how `None` is handled without `unwrap`; a dialect row is now looked at only when `edition_process` is `Some(process)` and the candidate keeps that process | done
- DATA-1, STATUS-1, STATUS-2, PROCESS-TRIAL-1 | verified, no defect | `ChangeDocument` fields public, corpus `representative.toml` (id chg-0123..., rows intent/acceptance/closure), `ChangeId::parse` accepts `remember-me` (native candidate in the ambiguity test holds), only `policy` and `main` match on `Command`, `--quiet` global, `summary` prints to stdout, `specmark::scope!` allowed in integration tests, each PROP-084/082/083 fact flipped once | n/a
- TRIALS-1 | Read first | named `cli_generated_slot_lanes.rs` (registry packages are also workspace members there) as the install pattern; now names `cli_install_source_evidence.rs` for `install --offline` against a `file://` registry | done

## Questions and cross-milestone notes

- Planner: CHANGES-2 appends the PROP-071 sentences (decision 1), so CHANGE-COMMANDS and CHANGE-MCP-QUERY (impl/done) describe dialect `show` before CHANGES-3/-4 land; keep, or move each sentence to CHANGES-3 / CHANGES-4?
- Planner: PROP-078 UNITS-REPORT-RELATION-STATE says `heir` holds "that `ref`", while PROP-079 TOMBSTONE-RENAME and STATE-1/2 give the full address resolved from `#<id>`; amend the PROP-078 sentence before STATE-2 flips it?
- Planner: CHECK-1/2 now show a dialect unit at its dialect file and first line (decided here from PROP-081 DIAGNOSTIC-FIELDS and DESIGN L-6); confirm.
- POLY-WRITEBACK (PINS-2, PINS-3): their sentence "`resolve` gives a bare id that `ChangeId::parse` accepts to the native reader" is outdated after the CHANGES-2 fix (bare ids now follow PROP-084 candidates); their tests use qualified ids and still hold; `DialectChanges` also gains `native` (built by a `..DialectChanges::default()` literal, so their `sources` field needs no extra edit).

## Planner answers applied

- (1) PROP-071 sentences moved: CHANGE-COMMANDS to CHANGES-3 (step 5, PROP-071 in Write, last line), CHANGE-MCP-QUERY to CHANGES-4 (step 5, PROP-071 in Write, last line); CHANGES-2 keeps only PROP-080 DIALECT-CHANGE-REPORT and depends again on CHANGES-1 and READ-2 only; index updated | done
- (2)-(4) noted; nothing to change in these entries.
- CHANGES-1 capture and recheck: it already captured through `vibe_facts::capture_dialect_tree` (no `std::fs`, no own walker); added SCAN-2's digest-only recheck before answering (`SourceFileWitness::of` pairs, `ModelError::SourceChanged`), a `#[cfg(unix)]` test that links inside the declared directory are left out, DIALECT-SOURCE-TREE in Spec; dependency on POLY-DIALECT-SCAN was already there. Note: SCAN-2's shared held root (`hold`/`capture_in`) is private to vibe-facts, so the recheck calls the public function again | done
- CHANGES-2 `native_ids` now lists native changes through the held safefs read (`Project::open`, `dir_if_present`, `child_names`, `read_source_bytes`), as `list_changes` does (PROP-071 CHANGE-SAVED-READ) | done
