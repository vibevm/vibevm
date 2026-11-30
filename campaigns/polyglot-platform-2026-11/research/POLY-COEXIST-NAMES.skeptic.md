# Skeptic list: POLY-COEXIST and POLY-NAMES

One line per problem: entry, kind, fix, done or not.

- POLY-NAMES-CODEC-3, planner decision (mount check moves to POLY-DIALECT-ROW in vibe-core), removed `check_mount_name`, `MountNameError`, `RESERVED_MOUNT_NAMES` and MOUNT-NAME from outcome, spec, decisions, code, tests (7 to 5), status edits and "Not in this entry"; index row updated. Done.
- POLY-NAMES-CODEC-1, stale cross-reference after the planner decision ("`child_id` and the mount name check (POLY-NAMES-CODEC-3)", names.rs "about 330 after the three entries"), now points the mount check to POLY-DIALECT-ROW and says about 245 lines. Done.
- POLY-NAMES-CODEC-2, same stale cross-reference in "Not in this entry", fixed the same way. Done.
- POLY-NAMES index, group_title of all three rows still announced "a mount name check", replaced. Done.
- POLY-NAMES-CODEC-1/2/3, code facts, verified by a Python model of the entries' Rust code: all 16 vectors both ways, the 8 refused keys, the 21 refused ids, every child_id and split assertion, the doctests. No defect; entries unchanged there.
- POLY-COEXIST-VIBEDIR-1, fact done too early (trap 23): INIT-NEVER-REWRITES-AN-EXISTING-GITIGNORE ends "a project created before this document learns about its patterns from `vibe check`", true only once the cell of VIBEDIR-2 exists; the status flip moved to VIBEDIR-2 (its other sentences are true today), the test stays in VIBEDIR-1; both index rows updated. Done.
- POLY-COEXIST-VIBEDIR-2, cross-milestone cell count: step 2 and Read first quoted `assert_eq!(checks.len(), 24)` and "to 25"; restated as "the N that stands there becomes N + 1", and a new test `the_cell_is_registered_under_its_wire_name` asserts presence (wire name, `CheckId::all`, `all_checks`), never a total; check now 5 tests. Done.
- POLY-COEXIST-VIBEDIR-2, last line: restated in the standard form, naming every shared vibe-check file and the PROP, with POLY-MODEL, POLY-DIALECT and POLY-LINK. Done.
- POLY-COEXIST-VIBEDIR-2, repository gate: the new test file had no `specmark::scope!` (DESIGN section 14, every new file); added. Done.
- POLY-COEXIST-VIBEDIR-2, vague outcome: "the root .gitignore line that is exactly `/.vibe/`" while the rule and the test use the trimmed line; outcome and index title now say trimmed. Done.
- POLY-COEXIST-LOST-BLOCK-1, all code facts checked (run loop, INSTRUCTION_FILES, resolve_static_path and its re-export, Finding fields, test_support, path of the child module, test paths of the filter, no other vibe-check or vibe-cli test with a lane and a marker-less harness file, self-check on this repo). No defect; unchanged.
- POLY-COEXIST-NEIGHBOUR-1, same checks plus every fixture's line numbers and finding order traced by hand; independent of LOST-BLOCK-1 in either order. No defect; unchanged.
- PROP-085 VIBE-DIRECTORY-OWNERSHIP (not an entry), code fact contradicts the PROP: vibe also writes `.vibe/package-skills/` (stage dir), `.vibe/package-skills.lock`, `.vibe/compile-trace.lock`, `.vibe/lifecycle.lock`, none listed. Harmless for the entries (`/.vibe/*` ignores them all). Reported to the planner, not fixed (spec edits are out of scope).
- PROP-079 CHILD-UNIT-ID (question, not changed): CODEC-3 flips it although its first sentence is about ids of child units that only recipes produce (vacuously true now). Default kept: flipped in CODEC-3. Reported to the planner.
