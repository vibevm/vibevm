# Planner decisions taken during decomposition

Each line: date, question, decision, where it is applied.

- 2026-11-30. Where does the mount name check live? In `vibe-core`
  (`crates/vibe-core/src/manifest/source_descriptor/mount.rs`), owned by
  POLY-DIALECT-ROW, because the source row validates `mount` and `vibe-core`
  does not depend on `vibe-specdoc`. POLY-NAMES-CODEC-3 drops the mount check;
  the skeptic of POLY-NAMES applies that edit.
- 2026-11-30. Descriptive facts that no entry implements (for example
  PROP-079 TITLE-CODEC-V1-IS-FROZEN, the explanatory facts of PROP-085) stay
  `spec/done`. No entry exists to mark them done.
- 2026-11-30. Versioning `.vibe/skills/` does not change publishing: `.vibe`
  stays outside the package content hash. No entry in POLY-COEXIST.
- 2026-11-30. How does a dialect row name the project root, and does it switch
  the manifest to explicit classification? A dialect row does not classify
  files: it does not count for the opt-in of PROP-072 and `select_source_rows`
  ignores it, so native specs keep their reader. Only a dialect row may say
  `directory = "."`. A recipe reads only the paths its edition names; the walk
  skips `vibevm/`, `.vibe/`, `.git/`, `target/`, `node_modules/`. Applied in
  DESIGN.md L-1 and sent to the PROP-081 author. Raised by the PROP-083 author.
- 2026-11-30. The PROP-081 author chose to make `vibe-core` depend on
  `vibe-specdoc` for the mount check; overridden: the check stays in `vibe-core`
  (`source_descriptor/mount.rs`). PROP-081 is the authority for slot record rows
  and the closed list of 27 diagnostic codes (adds `invalid-text-edit`; PROP-080
  added `unit-rule-violated`).
- 2026-11-30. Shared lexer between editions? No. Each edition owns its lexer
  (`openspec/lex.rs`, `speckit/lex.rs`); shared code is limited to `lower_blocks`
  and the title codec, both frozen by their facts. Reason: PROP-081
  EDITION-ADDRESS-IMMUTABILITY. Applied in DESIGN.md section 18.
- 2026-11-30. Fold byte-stability (raised by the POLY-OVERLAY decomposer): the
  test is a round trip in the document's own form, never a conversion to the
  other form. PROP-080 FOLD-WRITE-NATIVE amended by the planner; entries do
  not edit that fact.
- 2026-11-30. Unit rules are one public function,
  `vibe_specdoc::unit_rule_violations` (PROP-078 UNIT-RULES-FUNCTION, added by
  the planner). The `unit_model` cell and the fold call it; no private copy in
  `vibe-requirements`. POLY-OVERLAY-PLAN depends on POLY-MODEL-CHECK.
- 2026-11-30. One diagnostic envelope: the fold reports use
  `vibe_dialect::Diagnostic` (PROP-081 DIAGNOSTIC-ENVELOPE); no local
  `ChangeDiagnostic`. Entries that build fold reports depend on
  POLY-DIALECT-CRATE.
- 2026-11-30. Defect in the base plan (found by the POLY-OVERLAY decomposer):
  ADV-SDD-CHANGE-READ-3 and ADV-SDD-CHANGE-WRITE-3..6 assumed different
  layouts and signatures for `vibe change`. One contract: argument types in
  `crates/vibe-cli/src/cli/change.rs` (`ChangeArgs`, `ChangeSubcommand`,
  re-exported from `cli.rs`), dispatcher `commands/change/mod.rs` with
  `run(...) -> anyhow::Result<Option<u8>>`; `Some(code)` is the exit code.
  The five base briefs are edited to match; POLY-OVERLAY entries follow it.
- 2026-11-30. PROP-079 CHILD-UNIT-ID is marked done by the first OpenSpec
  baseline entry that lowers scenarios, not by POLY-NAMES-CODEC-3 (the codec
  function alone does not make it true). PROP-085 VIBE-DIRECTORY-OWNERSHIP
  amended by the planner with `package-skills/`, `package-skills.lock`,
  `compile-trace.lock`, `lifecycle.lock`. Both raised by the POLY-NAMES skeptic.
- 2026-11-30. PROP-082 (written last) amended PROP-081 and PROP-083 through
  AMEND facts. The planner had them applied in place (one consistent text);
  PROP-082 keeps a plain note instead. PROP-082 is right that OpenSpec reports
  misplaced change files as Errors (a fold must not skip a delta silently);
  PROP-081's general rule now defers to each edition. New code `short-purpose`.
- 2026-11-30. Rename and modify of one requirement in one OpenSpec change is
  refused with `conflicting-operations` (PROP-080 names units as they were
  before the fold); recorded as an open item of PROP-082, not a defect.
- 2026-11-30. The base-contract fix also added READ-3 to WRITE-3's Depends on
  (it named only READ-1, which builds no CLI) and pointed READ-3's model module
  at `cli/cache.rs` / `commands/cache/mod.rs`. Confirmed by the planner.
- 2026-11-30. A native change may only target native documents (PROP-080
  FOLD-NATIVE-CHANGE-TARGETS-NATIVE-DOCUMENTS, added by the planner); a dialect
  document changes only through a change of its dialect. Closes the open point
  of the reconciliation: planned operations of native changes never need
  dialect source lines. The reconciliation's stricter Spec Kit relation
  trailer (a target that does not match the address pattern stays text) is
  accepted.
- 2026-11-30. Answers to the POLY-OVERLAY skeptic: conflicts are checked
  before already-applied; whether a target lies in a lowered document is
  decided from its address (mount of a declared dialect source), before the
  target state, regardless of mirror files (PROP-080 amended); report
  documents print alone, base writing verbs keep their envelope; APPLY-1
  updates the read-only docs of `vibe-requirements`; DESIGN C-5 step 7 fixed.
- 2026-11-30. Plan tree: no phase-level or campaign-level `depends_on`.
  Cross-milestone order is carried only by entry dependencies on capability
  ids; phase-level gates would deadlock (an earlier milestone's entry may need
  a capability of a later one, e.g. POLY-MODEL-UNITS needs POLY-DIALECT-CRATE).
  POLYGLOT-PLATFORM no longer depends on the whole of ADVANCED-ARCHITECTURE;
  POLY-OVERLAY entries depend on the exact ADV-SDD-CHANGE-* entries.
- 2026-11-30. The units query uses `vibe_dialect::Diagnostic` (one envelope).
  POLY-MODEL-ENGINE splits: ENGINE-1 fixes `sync-engines.toml` (v1.0.13 sets,
  v1.0.12 frozen; `cargo xtask sync-engines --check` already fails on this
  branch), ENGINE-2 is the tolerance change.
- 2026-11-30. Older clients refuse the new constructs. PROP-081
  POLYGLOT-PACKAGES-DECLARE-MIN-VERSION (planner): such packages declare
  `[compatibility] min_vibe_version`; `vibe check` (`manifest_validity`) warns
  when it is absent (new POLY-DIALECT-ROW entry). Publishing stays an owner
  decision.
- 2026-11-30. Answers to the POLY-OPENSPEC decomposer: `vibe-dialect` may
  depend on `progress-core` (status `Stage`/`State`), so tombstone statuses are
  built directly, not by parsing an XML template. Tombstone `ref` is `#<id>`
  for an heir in the same document (always so in lowered documents; a recipe
  does not know the coordinate), else a full address; readers resolve `#<id>`
  against the tombstone's document (PROP-079 amended). The change types
  (`LoweredOperation`, `LoweredQuestion`, `LoweredWorkItem`, `UnitRef`,
  `RoleFile`) belong to POLY-DIALECT-CRATE; edition entries only fill them.
  PROP-081 owns the `lower_blocks` signature.
- 2026-11-30. Answers to the POLY-SPECKIT decomposer: the workspace `regex`
  crate is allowed in `vibe-dialect`; POLY-DIALECT-CRATE-1 adds it with the
  other dependencies. PROP-081's code-layout table no longer has a shared
  `src/lex.rs` (each edition owns its lexer; planner edit). The corpus case
  `unfilled-template` embeds Spec Kit v1.4.5 `templates/spec-template.md`
  (commit 6ba8beefff8d6408cadd62038e92d459093e33a8, MIT) verbatim with the
  MIT notice in a `LICENSE-spec-kit.txt` beside it; no network, no gate. The
  owner may overturn the inclusion of third-party text.
- 2026-11-30. Answers to the POLY-DIALECT decomposer: the host mirror is
  written for every workspace node that is regenerated; PROP-081
  RECIPE-TYPES and DIALECT-CRATE amended to the planner decisions (types with
  the crate; dependencies `vibe-core`, `vibe-specdoc`, `progress-core`,
  `regex`), HOST-MIRROR-WRITE likewise. DIAGNOSTIC-JSON is flipped by
  POLY-DIALECT-CRATE-1 only (UNITS-3 only cites it). Cross-cutting facts that
  no single entry flips are marked done by the lead at milestone close; list
  in research/OPEN-FACTS.md.
- 2026-11-30. Answers to the POLY-OPENSPEC skeptic: PROP-082 tombstone
  references (TOMBSTONE-SECTIONS and the two examples) amended to `#<id>`;
  a removal reason replaces `"` by `'` (PROP-079 TOMBSTONE-REMOVAL and
  PROP-082 TOMBSTONE-SECTIONS amended); PROP-079 TOMBSTONE-RENAME and
  TOMBSTONE-REMOVAL are cross-cutting (writer in POLY-OPENSPEC-ARCHIVE, reader
  in POLY-LINK-STATE) and are flipped by the lead at POLY-LINK close; PROP-081
  RECIPE-TYPES and DIALECT-CRATE were already amended.
- 2026-11-30. Answers to the POLY-LINK/POLY-PROCESS decomposer: two storage
  types (`ChangeModel`, `DialectChange`) with one borrowed fold view and one fold
  implementation are accepted (DESIGN C-1 updated). The entry that introduces
  `vibe-dialect-change-report/1` defines it as a fact in PROP-080 and appends
  one sentence to PROP-071 CHANGE-COMMANDS and CHANGE-MCP-QUERY. Change names
  on the command line follow POLY-LINK-CHANGES-2 `resolve` everywhere. The
  code-edge half of PROP-079 TOMBSTONE-IS-REPORTED-NOT-FOLLOWED is not built in
  this campaign (known gap, final report). `command_progress.rs` (581 lines)
  stays below 600 with the four new commands; entries state current length.
- 2026-11-30. Answers to the POLY-SPECKIT skeptic: PROP-083
  CASE-UNFILLED-TEMPLATE names `LICENSE-spec-kit.txt` (planner edit), so the
  corpus rule admits it; PROP-083 LOWERED-CHANGE-FIELDS, FORCE-POLICY and
  NO-FOLD are cross-cutting and go to research/OPEN-FACTS.md for the lead.
- 2026-11-30. Answers to the POLY-LINK/POLY-PROCESS skeptic: the PROP-071
  sentences move to the entries that build the behaviour (CHANGE-COMMANDS to
  POLY-LINK-CHANGES-3, CHANGE-MCP-QUERY to POLY-LINK-CHANGES-4); the PROP-080
  DIALECT-CHANGE-REPORT fact stays in CHANGES-2. PROP-078
  UNITS-REPORT-RELATION-STATE amended: `heir` is the full address resolved
  from `#<id>`. Confirmed: `vibe check` shows a dialect unit at its source file
  and first line. POLY-WRITEBACK-PINS-2/-3 drop the sentence that a bare id
  goes to the native reader.
- 2026-11-30. Answer to the POLY-DIALECT skeptic: dialect source bytes are read
  through the held no-follow source read (`vibe_safefs`), never plain
  `std::fs`; a digest recheck may read again; PROP-081 DIALECT-SOURCE-TREE
  amended. research/OPEN-FACTS.md created.
- 2026-11-30. Answers to the POLY-WRITEBACK decomposer: HOST-QUERIES-READ-SOURCES
  and RECIPE-REGISTRY close at POLY-WRITEBACK; FOLD-ONLY-OWN-CHANGES added to
  OPEN-FACTS. A change refused as a whole exits 1 even with no operation
  (PROP-080 FOLD-EXIT-CODES amended). Sub-sections of a changed unit count as
  affected in the patch post-verify (PROP-081 PATCH-POST-VERIFY amended).
  Files that two entries both create (corpus expected files) use "create, or
  verify equal bytes" and the entries run one after another. A new
  capability's Purpose is read by the POLY-OPENSPEC-CHANGE reader only.
- 2026-11-30. Answers to the POLY-WRITEBACK skeptic: APPLY-5 extracts the
  shared write helpers of POLY-OVERLAY-APPLY-1 (`fold/apply.rs`) instead of
  repeating them, and APPLY-2 reuses the planned digests of `plan_fold`; the
  FOLD-EXIT-CODES flip moves from POLY-OVERLAY-APPLY-2 to
  POLY-WRITEBACK-APPLY-6; REFUSALS-CITE-THIS-DOCUMENT joins OPEN-FACTS; pin and
  check build no new-capability skeleton (PROP-082 FOLD-CURRENT-DOCUMENTS
  amended). The record mode `VIBE_RECORD_CORPUS=1` of the trials is accepted:
  it writes only missing files, never overwrites, and the lead reviews the
  recorded files in the diff. PATCH-1 (~720 lines) and OPENSPEC-1 (~640) stay
  single entries: their code is given verbatim and fits two packets each.
- 2026-11-30. OWNER decision: recording the OpenSpec upstream corpus is
  allowed («разрешаю»). Recorded is only the deterministic CLI (no agent step),
  once, in an empty environment with a temporary home. The gate node is
  `planned` after POLY-OPENSPEC-CORPUS-2; the script
  `research/record-openspec-upstream.sh` was tested on two synthetic cases
  (refusal and new capability) with the install of the first probes, which
  showed two needed normalisations (scratch path in JSON output, empty
  directories). PROP-082 now names the recording commands of all six recorded
  cases and the normalisation rules.
