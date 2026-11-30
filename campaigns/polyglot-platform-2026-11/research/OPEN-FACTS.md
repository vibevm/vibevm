# Facts no single entry marks done

These facts become true through several entries together. At the close of the
named milestone the lead reads the merged code and the passing tests, and
marks each fact `impl/done` when all of it is true (PLAN.md, lead steps). A
fact that is still not true then stays `spec/done` and is named in the
milestone report. The list is completed during assembly by a script that
compares every fact of PROP-078 to PROP-085 with the status edits the entries
make.

## Closed at POLY-DIALECT close

PROP-081: DIALECT-CRATE, RECIPE-IS-PURE, RECIPE-NEVER-FAILS,
EDITION-ADDRESS-IMMUTABILITY, LOWERED-DOCUMENT, LOWERED-DOCUMENT-ROUND-TRIP,
UNIT-ORIGIN, DIAGNOSTIC-FIELDS, DIAGNOSTIC-ORDER, NOTHING-DROPPED-SILENTLY,
FACT-TOKENS-NEVER-MINTED, DIALECT-CODE-LAYOUT,
DIALECT-SOURCE-TREE (true only when POLY-LINK-CHANGES-1 also reads through the
held read with the recheck).

## Closed at POLY-OPENSPEC and POLY-SPECKIT close

PROP-081: CONFORMANCE-CORPUS, CORPUS-TESTS, UPSTREAM-RECORDED-NOT-RUN,
CASE-WITHOUT-UPSTREAM.
PROP-083: LOWERED-CHANGE-FIELDS, FORCE-POLICY, NO-FOLD.

## Closed at POLY-WRITEBACK close

PROP-081: HOST-QUERIES-READ-SOURCES, RECIPE-REGISTRY (the commands that make
them true are built here).
PROP-082: FOLD-ONLY-OWN-CHANGES (needs a package fixture; check it at close).
PROP-081: REFUSALS-CITE-THIS-DOCUMENT (every refusal message of the dialect
code cites a PROP-081 address; check by grep over the merged code).

## Closed at POLY-LINK close

PROP-079: TOMBSTONE-RENAME, TOMBSTONE-REMOVAL (writer in POLY-OPENSPEC-ARCHIVE,
reader in POLY-LINK-STATE).

## Not built in this campaign

PROP-079: the code-edge half of TOMBSTONE-IS-REPORTED-NOT-FOLLOWED (a code edge
`#[spec(...)]` that targets a tombstone). The fact stays `spec/done`; the
final report names it.

## Facts no entry mentions (computed 2026-11-30 over all 140 entries)

**Cross-cutting rules: the lead checks and marks them at the named close.**

- POLY-NAMES close: PROP-079 ADDRESS-GRAMMAR-UNCHANGED, ANCHOR-CASE-IS-SIGNIFICANT.
- POLY-OPENSPEC and POLY-SPECKIT close: PROP-079 LOWERED-UNIT-ID-IS-ONE-SEGMENT,
  IDENTITY-POLICIES, IDENTITY-POLICY-USERS, IDENTITY-POLICY-DOES-NOT-ENCODE,
  INVALID-KEY-DIAGNOSTIC, KEY-IS-STORED-VERBATIM, CHILD-ID-UNDER-IDENTITY-POLICY,
  TOMBSTONE-HAS-NO-KIND, XML-ELEMENT-FORM-IS-THE-WRITERS-CHOICE; PROP-081
  NOTHING-DROPPED-SILENTLY.
- POLY-DIALECT close: PROP-079 LOWERED-DOCUMENT-ADDRESS,
  ADDRESS-DEPENDS-ONLY-ON-SOURCE; PROP-081 DIALECT-CODE-LAYOUT.
- POLY-OVERLAY close: PROP-079 TOMBSTONE-IN-A-NATIVE-DOCUMENT.
- POLY-LINK close: PROP-079 KEY-IS-SHOWN-WITH-THE-ADDRESS.
- POLY-COEXIST close: PROP-085 VIBE-DIRECTORY-OWNERSHIP,
  FOREIGN-SKILLS-ARE-NEVER-OVERWRITTEN (already true in
  `crates/vibe-agent-projection`), UPSTREAM-TOOLS-ARE-NOT-STARTED (true by
  construction: no entry starts an upstream tool).
- POLY-WRITEBACK close: PROP-082 FOLD-ONLY-OWN-CHANGES.

**Principles and explanations: they stay `spec/done`** (they state why, or
what the model admits, and no code makes them more true): PROP-078
MODEL-ADMISSION-RULE, MODEL-VOCABULARY, QUESTIONS-AND-TASKS-ARE-NOT-KINDS;
PROP-082 EDITION-IS-A-SUBSET; PROP-083 EDITION-IS-THE-FIRST-PARSER,
NO-TOMBSTONES, UNSUPPORTED-LIST, NO-FOLD (true by the refusal of
POLY-WRITEBACK-APPLY; the lead may mark it at POLY-WRITEBACK close); PROP-085
SHARED-FILE-HAZARD.

**Open items, not built in this campaign (`spec/work`)**: PROP-080
OVERLAY-FOR-LAYERS, OVERLAY-FOR-REFACTORINGS, OVERLAY-FOR-TEMPLATE-TEXT;
PROP-084 PROCESS-GATES, PROCESS-STEP-EXECUTION, PROCESS-CONTROL-FLOW,
PROCESS-TEMPLATE-LAYERS.
