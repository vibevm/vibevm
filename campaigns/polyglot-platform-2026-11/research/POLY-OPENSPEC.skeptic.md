# POLY-OPENSPEC skeptic list

One line per problem: entry, kind, fix, done or not.
Planner decisions applied (PLANNER-DECISIONS.md, 2026-11-30, "Answers to the
POLY-OPENSPEC decomposer"): D1 progress-core StatusEl, D2 tombstone ref `#<id>`,
D3 change types owned by POLY-DIALECT-CRATE, D4 PROP-081 owns `lower_blocks`.

## Problems

- LEX-1 | exact bytes | fixture of `fences_mask_their_lines` sits in a 4-backtick fence whose content holds 4-backtick lines (closes early, trailing spaces invisible) -> give a Rust array literal | done
- LEX-1 | open decision | "use the paths the crate actually has" hedge; no scope fact for `lex_tests.rs` -> fixed paths, named scope | done
- BASELINE-1 | open decision | no scope fact for `requirement_tests.rs` -> named | done
- BASELINE-2 | open decision | no scope fact for `capability_tests.rs`; `UnitOrigin` import not pointed at -> named | done
- BASELINE-3 | exact bytes | `SESSION`/`SESSION_XML` copied "from another entry" -> point at the test files that hold them | done
- BASELINE-3 | spec status | LEXING-NORMALISATION flipped before delta specs, tasks.md and archived delta specs are read -> flip moved to the entry that reads the last Markdown file | done
- RULES-1 | exact bytes | `SESSION` copied "from another entry" -> point at the file | done
- CHANGE-2 | planner D3 | step adds `LoweredWorkItem`/`UnitRef`, writes recipe.rs/lib.rs and every `LoweredChange {` literal -> removed; depends on POLY-DIALECT-CRATE; literal fills all seven fields | done
- CHANGE-2 | spec status | CHANGE-METADATA-FILE flipped although `skip_specs` is read only in CHANGE-6 -> flip moved to CHANGE-6 | done
- CHANGE-3 | planner D3 | step adds `LoweredOperation` and `operations`, writes recipe.rs/lib.rs/literals -> removed; depends on POLY-DIALECT-CRATE | done
- cross (POLY-DIALECT-CRATE-2) | mismatch | CRATE-2 (first read) lacked `operations`/`questions`/`work_items` and the change types -> resolved by the POLY-DIALECT helper (CRATE-2 rewritten 08:05: every type, field and re-export my entries use matches; it depends on POLY-OVERLAY-DELTA, no cycle) | done
- cross (PROP-081) | spec contradiction | RECIPE-TYPES still says the change types "are added by the first entry that fills them" (CRATE-2 creates them and lists RECIPE-TYPES); DIALECT-CRATE still names no `progress-core` (CRATE-1 notes the planner amends it); the shared `src/lex.rs` row is gone since 08:06 -> question for the planner | question
- CHANGE-3 | exact bytes | `SESSION` copied "from another entry" -> point at `tests/openspec_baseline.rs` | done
- CHANGE-6 | invites looping | step 5 "Confirm that every line pattern ... skips masked lines" is an audit with no check -> replaced by a stated decision; CHANGE-METADATA-FILE flip added | done
- ARCHIVE-1 | planner D3 | `questions: Vec::new()` "when that field exists" -> always present | done
- ARCHIVE-1 | hidden prerequisite | wiring position vs. the baseline conversion left implicit (ARCHIVE-2 needs the archived changes before it) -> stated | done
- ARCHIVE-2 | planner D1 | void status parsed from an XML template to avoid naming progress-core -> built directly as `StatusEl` with `Stage::Spec`/`State::Void` | done
- ARCHIVE-2 | planner D2 | `#<id>` ref called an open question; status line claimed TOMBSTONE-RENAME asks for a full address -> restated from the amended PROP-079; TOMBSTONE-RENAME stays open for its reader half (POLY-LINK-STATE) | done
- ARCHIVE-2 | open question | `"` of a removal reason written as `'` (reader refuses `"` in status attributes, round trip needs it) vs PROP-079 TOMBSTONE-REMOVAL / PROP-082 TOMBSTONE-SECTIONS "the reason" -> kept as default, raised to the planner | question
- cross (PROP-082) | spec contradiction | TOMBSTONE-SECTIONS, the example after it and CASE-RENAME-THEN-MODIFY still give the tombstone `ref` as `spec://org.acme/auth/openspec/session#Session_timeout` -> planner amends to `#Session_timeout` (decision 2) | question
- cross (PROP-079) | status owner | no entry flips TOMBSTONE-RENAME (writer half in ARCHIVE-2, reader half in POLY-LINK-STATE-1; neither depends on the other) -> planner decides | question
- CHANGE-4 | open decision | `removed_bullet_key`/`renamed_line` described `\s*` as "whitespace" (reads as at least one) -> "optional whitespace", defined | done
- CHANGE-6 | open decision | legacy-delta pattern described `\s*` as "whitespace" and the tail loosely -> optional whitespace, non-empty rest | done
- CHANGE-1 | open decision | no scope fact for the new `pins_cases.rs` (DESIGN 14: every new file starts with `specmark::scope!`) -> named | done

## Summary (pass complete, 2026-11-30)

24 problems: planner decision not applied 5, open decision 6, exact bytes by
reference or broken fence 4, fact flipped too early 2, invites looping 1,
hidden prerequisite 1, cross-milestone mismatch 1 (resolved by the POLY-DIALECT
helper), questions for the planner 4. 20 done, 4 questions open. No wrong code
fact found: every operation id, LOWERED.toml hash, unit digest, line range,
diagnostic order and expected XML byte was recomputed or traced and matches.
No entry split or added.
