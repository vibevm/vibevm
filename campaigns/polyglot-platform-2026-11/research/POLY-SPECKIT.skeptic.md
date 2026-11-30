# POLY-SPECKIT skeptic: running problem list

One line per problem: entry, kind, fix, done or not.
Planner decisions 1 to 5 of the task are applied first, then the full pass.
Verification tool: a Python model of the lowering (lexer, scan, body assembly,
CommonMark blocks through markdown-it, XML writer) reproduced every expected
file of the corpus cases byte for byte, hashes included.

- SPEC-1 | wrong code fact (planner decision 1) | `feature_change` literal lacks `operations`, `questions`, `work_items`, which POLY-DIALECT-CRATE-2 creates, so it does not compile; write the full seven-field literal, drop the "where other entries added them" conditional in Decisions and Read first | done
- SPEC-2 | hidden prerequisite / overreach (planner decision 2) | Cargo.toml `regex` edit and `Cargo.lock` removed from steps, Write and index; regex is already listed by POLY-DIALECT-CRATE-1 | done
- SPEC-4 | decision contradicts PROP-083 RELATION-TRAILERS | the trailer loop checks only the first pattern; PROP also requires the address to match the address-form pattern; add `ADDRESS` static and the check, plus a test | done
- RULES-2 | missing test of a PROP rule | a trailer that passes the first pattern but not the address form must be reported by RULE-INVALID-TRAILER; add a test | done
- QUESTIONS-1 | planner decision 1 | remove the conditional type step (types and fields exist from POLY-DIALECT-CRATE-2); Write loses recipe.rs, lib.rs, the grep clause; index loses openspec/** and tests/**; depend on POLY-DIALECT-CRATE | done
- TASKS-1 | planner decision 1 | same as QUESTIONS-1 for `LoweredWorkItem`/`work_items` | done
- CORPUS-2 | planner decision 5 | rewritten: template and MIT licence (`LICENSE-spec-kit.txt` in the case directory, outside `input/`) as literal fixtures, expected spec.xml / LOWERED.toml / diagnostics.json derived from PROP-083 and given literally, POLY-GATE-UPSTREAM-CORPUS dropped, the temporary self-writing test dropped; depends on CORPUS-3 so that it flips CONFORMANCE-CASES last | done
- CORPUS-1 | too big (about 625 changed lines, 26 files: 6 packets with no slack) | split: CORPUS-1 keeps the harness and three cases (16 files), new CORPUS-3 takes fenced-decoy and task-story-label (12 files, check with two libtest filters) | done
- LEX-1 | planner decision 3 | it already names only `speckit/lex.rs` and forbids a crate-level `src/lex.rs`; unchanged | done
- Size pass (lines the executor writes, measured from the fences): SPEC-2 about 685, LEX-1 548 (all new, one lexer and its tests, kept), SPEC-3 about 520, SPEC-4 about 450 net, CORPUS-2 about 505, the rest below 450.
- SPEC-2 | too big (about 685 changed lines) | split: SPEC-2 keeps `body.rs`, a reduced `spec.rs` (heads all `None`), the `mod.rs` roles and a test fixture without plain-unit headings (model-checked); new SPEC-5 adds the patterns, `Keys`, the full `spec.rs` and the plain-unit test; SPEC-3 then depends on SPEC-5; references in LEX-1, RULES-1, CONSTITUTION-1 updated; index updated | done
- (question) PROP-081 RECIPE-TYPES still says the change types are "added by the first entry that fills them"; planner decision 1 overrides it; the PROP text needs the planner's amendment | open
- (question) No entry flips PROP-083 LOWERED-CHANGE-FIELDS (CRATE-2 and QUESTIONS-1/TASKS-1 all leave it); the openspec half is another milestone | open
- (question) PROP-081 CONFORMANCE-CORPUS lets a case hold further files only when the edition's PROP names them; PROP-083 does not name `LICENSE-spec-kit.txt` | open
- (question) PROP-083 FORCE-POLICY and NO-FOLD are flipped by no entry of any milestone (the spaces come from SPEC-2, OTHER-1 and CONSTITUTION-1; `vibe units --space baseline` and the refusal of `vibe change apply/close/pin` for a Spec Kit change belong to other milestones); STANDARD-PROCESS is flipped by POLY-PROCESS-TRIAL-1; the descriptive facts stay spec/done | open
