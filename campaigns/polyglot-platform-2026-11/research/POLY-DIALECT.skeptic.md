# POLY-DIALECT skeptic: running problem list

Skeptic pass over the 28 entries `entries/POLY-DIALECT-*.md` and
`research/POLY-DIALECT.entries.json`. One line per problem: entry, kind, fix,
done or not. Resume from the last line.

## Progress

Reviewed, code facts verified, no problem beyond the lines below: ROW-1 to ROW-5,
CRATE-1, CRATE-2, BLOCKS-1, BLOCKS-2 (pulldown-cmark 0.13.6 events and table
cell ranges checked in the local registry source), MANIFEST-1 (toml 0.9.12
`de::Error::message` exists), MANIFEST-2, TREE-1, SCAN-1, CLI-1, CLI-2, SLOT-1 to SLOT-4 (verify_record, ResolvedDep literal,
declared/mixed/transformed routes, validate_mixed_shape and its existing test
checked), SCAN-2 (scan.rs body, SourcePolicyError, POLY-MODEL-UNITS names), SCAN-3
(validate.rs, resolver fixture), SCAN-4 (declared_read::prepare), SCAN-5 (units literals, Available constructors),
SCAN-6 (installed.rs, resolver API), SCAN-7 (UNITS-7 API, tests_query helpers,
xml record derived_hash not recomputed). Cargo lines:
only CLI-1 shares its line with another milestone (POLY-LINK-CHANGES-3);
SCAN-1 (vibe-facts), SLOT-1 (vibe-workspace) and MIRROR-3 (vibe-check) add
lines no other entry adds.

## Problems

Checks run: no dependency cycle across all `research/*.entries.json` (capability
ids expanded to their entries; CRATE-2 -> POLY-OVERLAY-DELTA-1..3, none of which
depends on POLY-DIALECT-*); every POLY-DIALECT entry file agrees with the index
on Depends on, Check and Write.

1. ROW-1, wrong cross-reference: Spec line says the "classifies no file" half of DIALECT-SOURCE-ROW and DIALECT-ADMITTED-PAIR is ROW-3; ROW-4 flips them. Fix: name ROW-4. done
2. ROW-2, wrong cross-reference: Spec line and "Not in this entry" put the status edit and the PROP-072 amendment in ROW-3; ROW-4 does both. Fix: name ROW-4. done
3. CRATE-1, stale decision: tells the executor PROP-081 DIALECT-CRATE names only vibe-specdoc and vibe-core and "the planner amends it"; the amended text already names progress-core and regex. Fix: cite the amended text. done
4. CRATE-1, wrong code fact: Read first and Spec cite PROP-082 AMEND-PROP-081-DIAGNOSTIC-CODES, which no longer exists (applied in place; PROP-081 table holds 28 codes). Fix: cite PROP-081 table and PROP-082 RULE-PURPOSE-LENGTH. done
5. CRATE-2, stale decision: says the RECIPE-TYPES sentence about "the first entry that fills them" is superseded and the planner amends it; the amended text already says all types come with the crate. Fix: drop the remark. done
6. CRATE-2, wrong code fact: Read first cites PROP-082 AMEND-PROP-081-RECIPE-TYPES, which no longer exists (RoleFile and roles are in PROP-081 RECIPE-TYPES). Fix: drop the item. done
7. MANIFEST-2, wrong code fact: install path `vibevm/vibepacks/org.vibevm.ai-native/jtd-codegen/v1.0.0/README.md` does not exist (v1.0.12, v1.0.13 only). Fix: point to `tools/jtd-codegen/README.md`. done
8. MANIFEST-2, check that cannot pass: `cargo xtask check-codegen` runs `git diff --exit-code` (working tree vs index) over the generated dirs, so it fails until the regenerated files are staged. Fix: stage with `git add` before it. done
9. CLI-1, Cargo line not conditional: `vibe-dialect.workspace = true` in `crates/vibe-cli/Cargo.toml` is also added by POLY-LINK-CHANGES-3, which does not depend on CLI-1. Fix: add "unless that exact line is already there". done
10. SLOT-1, missing repository gate (lint): `lower_slot` and its types are crate-private and only the tests call them until SLOT-2, so `cargo clippy --all-targets -- -D warnings` fails on `dead_code` (and an unused restricted re-export). Fix: SLOT-1 puts `#[cfg_attr(not(test), expect(dead_code, reason = …))]` on `mod dialect;` (house precedent `install/bootgen/replay_publish.rs`), adds no re-export, and its tests import `super::dialect::{SlotLowering, lower_slot}`. done
11. SLOT-2, write area too small / hidden prerequisite: its routes call `super::lower_slot` / `derived::lower_slot`, which needs the re-export in `derived.rs`, not in its Write. Fix: Write gains `derived.rs`; SLOT-2 deletes the `expect` attribute and adds `pub(in crate::vibedeps) use dialect::lower_slot;`; SLOT-3 names that line; index updated. done
12. SCAN-1, wrong cross-reference: says SLOT-1 "also edits the PROP"; SLOT-1 edits no PROP and MIRROR-3 flips DIALECT-SOURCE-TREE and EDITION-AREA. Fix: wording. done
13. SCAN-4, wrong code fact (explanation only): says the carried file is kept out by the policy inventory of ROW-3; `declared_read::prepare` walks no directory and reads only record rows. Fix: corrected the sentence. done
14. SCAN-5, hidden prerequisite (missing dependency): the test asserts `short-purpose` and `no-scenario` diagnostics, which POLY-OPENSPEC-RULES-1 adds; SCAN-5 depended on POLY-OPENSPEC-BASELINE only. Fix: Depends on gains POLY-OPENSPEC-RULES (no cycle: RULES-1 depends on BASELINE-3 only); index updated. done
15. SCAN-6, wrong code fact (does not compile): the installed route applies `?` to `apply_slot_trees` (returns `RegistryError`) inside `observe_installed_source`, which returns `ResolveError`; no `From` exists. Fix: explicit `.map_err` onto the public `ResolveError::SourceObservation { path, reason }`, with the reason written into the entry. done
16. MIRROR-1, stale decision against the amended PROP: justified "every node" by saying HOST-MIRROR-WRITE names only the selected node; the amended fact already says every regenerated workspace node. Fix: wording cites the amended text (behaviour unchanged; both install paths reach the two hooked functions). done
17. MIRROR-2, hidden prerequisite (missing dependency): two tests need the recipe's `no-scenario` Error (stderr line, exit code 1 of `vibe dialect check`), which POLY-OPENSPEC-RULES-1 adds; no dependency path reached it. Fix: Depends on gains POLY-OPENSPEC-RULES; reason in the decisions; index updated. done
18. SCAN-1, contradiction with the PROP (EDITION-AREA, flipped by MIRROR-3: "captures no byte outside the area"): the walker read every regular file of an entered directory and dropped non-area files later, so a row with `directory = "."` read every file at the project root. Fix: the walker reads a file only when `vibe_dialect::in_area` admits it; doc comment, outcome, explanation and index title updated. done
Q1. Question for the planner (not fixed): PROP-081 DIALECT-SOURCE-TREE says the bytes are captured once "through the held source read of the node (PROP-072#SOURCE-ADMISSION-BOUNDARY)" and "No file is read a second time". SCAN-1's host walker (used by SCAN-2, MIRROR-1, MIRROR-3, CLI-2) reads with plain `std::fs` (no held root), and SCAN-2 re-captures every row's tree to recheck. MIRROR-3 flips DIALECT-SOURCE-TREE. Either amend the fact for the host walk (no-follow `std::fs` walk plus a recapture recheck) or have SCAN-1/SCAN-2 read through the held root (`PackagePolicyObservation::read_source_bytes`). Entries left as decided.
Info for the planner: PROP-081 facts no entry flips (for research/OPEN-FACTS.md, which does not exist yet): DIALECT-CRATE, RECIPE-IS-PURE, RECIPE-NEVER-FAILS, RECIPE-REGISTRY, EDITION-ADDRESS-IMMUTABILITY, LOWERED-DOCUMENT, LOWERED-DOCUMENT-ROUND-TRIP, UNIT-ORIGIN, DIAGNOSTIC-FIELDS, DIAGNOSTIC-ORDER, NOTHING-DROPPED-SILENTLY, FACT-TOKENS-NEVER-MINTED, HOST-QUERIES-READ-SOURCES, CONFORMANCE-CORPUS, CORPUS-TESTS, UPSTREAM-RECORDED-NOT-RUN, CASE-WITHOUT-UPSTREAM, DIALECT-CODE-LAYOUT. Amendments: each of the seven is applied by exactly one entry (ROW-1, ROW-4, SCAN-2, SCAN-4, SLOT-2 twice, BLOCKS-1), sentence byte-equal to PROP-081.
19. ROW-1 and CLI-2, state word: prose used "accepted" (a list state). Fix: "admitted" / "may follow"; ROW-1 index title updated. done

## Summary (pass complete, all 28 entries)

19 problems, all fixed: wrong code facts 8 (3 of them cross-references), stale or
PROP-contradicting decisions 4, hidden prerequisites / missing dependencies 3
(one also a write area too small), check that cannot pass 1, missing lint gate 1,
Cargo line not conditional 1, state word 1. No entry split or added. Hub check:
every public name of CRATE-1/-2, BLOCKS, MANIFEST and TREE used by POLY-OPENSPEC,
POLY-SPECKIT, POLY-LINK, POLY-WRITEBACK, POLY-MODEL-UNITS, POLY-OVERLAY and
POLY-PROCESS matches (struct fields, code constants, module paths, re-exports,
signatures); no mismatch found on either side. No dependency cycle (135 entries).
Open: Q1 for the planner.

## Planner answer to Q1 (applied)

20. SCAN-1: the host walker now lists and reads through the held source read (`hold` = canonicalise + `vibe_safefs::Project::open`; `child_names`, no-follow `Pinned::open_child`, `read_source_bytes_in`; kind by `fs::symlink_metadata` of the entry as the materialiser's held walk does, no byte read that way); links and special entries are left out; new `#[cfg(unix)]` test `a_link_inside_the_declared_directory_is_left_out` (targets outside the project); private `capture_in` for a held root. done
21. SCAN-2: captures with `hold` once and `capture_in`, and the recheck recaptures through the same held root and compares `SourceFileWitness` (path, digest) pairs only; recaptured bytes are never lowered. done
22. MIRROR-3: DIALECT-SOURCE-TREE no longer flipped there. Every POLY-DIALECT walker satisfies the amended fact (materialiser: declared route from its inventory, legacy routes through `policy.read_source_bytes`, links never in their payload), but POLY-LINK-CHANGES-1 lowers host sources for `vibe change` with no recheck and does not depend on MIRROR-3. Tell the planner: add DIALECT-SOURCE-TREE to OPEN-FACTS (19th) and give POLY-LINK-CHANGES-1 the SCAN-2-style recheck. done
