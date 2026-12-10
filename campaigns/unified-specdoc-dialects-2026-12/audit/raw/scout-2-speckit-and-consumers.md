# Scout 2 — SpecKit 1.4 and downstream consumers

**Static audit at `3c3fa7e559e5728e1fecd785eccb2898359d19cc`.** Read the campaign `VISION.md:3–17` first; inspected the pinned worktree. No build, test, install, sync, generated map, or product edit. Expected runtime outcomes below are deductions from source, not observed executions. All paths are repo-relative unless marked otherwise. Within sections, `SK/` = `crates/vibe-dialect/src/speckit/`; `COREMAP/` = `vibevm/vibepacks/org.vibevm.ai-native/rust-ai-native-lang/v1.0.13/crates/vendor/core-ai-native-specmap/src/` (actual Cargo dependency, `Cargo.toml:213–214`, `xtask/Cargo.toml:21–23`).

**Decision for planning:** Reusing the Markdown frontend solves only the representation problem. Project-mounted XML can already supply ordinary paragraph/list and section anchors to specmap. It does not supply authored line ranges to `where`, make a fact a coverage requirement, or make host registry synchronization checkout-aware. The highest-consequence gap is that legacy `facts sync --write` can interpret a missing/stale mirror as a deleted marked fact and delete an existing host record. Do not use a successful empty-registry check as evidence that dialect facts work.

## 1. Edition grammar and where to splice native semantics

| Source | Current behavior and exact evidence |
|---|---|
| Discovery | `SK/mod.rs:35–55,70–92,107–181,187–225,229–289,292–316`: `speckit/1.4#1`, area `specs/` plus `.specify/memory/constitution.md`. Sorted, deduplicated files; each valid feature creates a change (even before file admission), no derived fold operations. `<NNN>-<slug>` is a convention, not a required pattern: first ASCII alnum then alnum/underscore/hyphen. Only UTF-8 lowercase `.md`, safe document segments; reject routed PROP/FEAT filenames, first case-insensitive document path wins. Outside the area ignored. `spec.md` and `tasks.md` special only directly below the feature; nested Markdown retained as distinct paths. |
| Lexing | `SK/lex.rs:88–145,148–195,197–268,270–328`: strip BOM, normalize CRLF, trim trailing horizontal whitespace, keep one-based physical line numbers. Initial closed front matter, fences and HTML comments are masked **for structure**. First unmasked `# ` title; spec/constitution accept H2–H3, plain docs H2–H6, exactly a space after the hashes. Parent/end and separator flags set before lowering. No native heading-attribute parsing here: suffixes remain title text or break anchored edition matchers. |
| `specs/<feature>/spec.md` | `SK/spec.rs:25–36,50–103,105–155,162–201`: `<feature>/spec`, change space, H1 with optional `Feature Specification: ` prefix removed, fallback feature name; `### User Story N - … (Priority: Pn)` → id/key `USN`, kind req, story label, priority **only** in unit-origin attrs. Leading zero/duplicate story refused. Edge Cases, Key Entities, Assumptions get title-encoded IDs and dialect labels, no kind. Remaining headings anonymous today. |
| Requirements, criteria, scenarios | `SK/spec/scan.rs:20–55,98–115,163–250,254–326,328–393,407–446,452–493`: `- **FR-001**: …` only in `### Functional Requirements` (allows specified annotation); analogous `SC-...` under Success Criteria/eligible H3. Three or more digits, id/key verbatim, both kind req, different labels. Requirement without uppercase MUST/SHALL warns. Continuations require two spaces/tab; interior blank lines retained; masked/other lines terminate the item. Last-line `[refines|references|supersedes|serves spec://…#…]` trailers become ordered relations; bad trailers stay text and warn. Exact `**Acceptance Scenarios**:` under a story opens numbered items, positional keys `USN-AC1`, etc., kind scenario, independent of printed list number. Near misses are not promoted to valid units. |
| Questions | `SK/questions.rs:17–22,30–94,98–130`: scans original unmasked spec lines, independently of the block parser. Each complete nonempty `[NEEDS CLARIFICATION: …]` → open `q-N` in encounter order, with file/line and innermost containing **unit** (document fallback); incomplete marker warns. `- Q: … → A: …` under `## Clarifications`, optionally `### Session YYYY-MM-DD`, → answered document-level question; wording/answer/session retained. These are change observations, not facts, statuses, or automatic resolutions of earlier questions. |
| Constitution | `SK/constitution.rs:22–72,76–123`: baseline `constitution`, Spec outline, `###` directly under exact `## Core Principles`; strip optional Roman numeral and period from the key, encode title to ID, keep original heading title, kind principle. Checks key/duplicate; other sections remain ordinary. |
| Plan and other files | `SK/mod.rs:153–174,200–214`, `SK/other.rs:18–60`: `<feature>/plan`, `/research`, `/data-model`, `/quickstart`, `/contracts/<stem>`, and `/tasks` all use Plain outline, default empty plans, no generated unit heads; title is H1 or final stem; space change. No special plan/research/contract body parser. `PROP-083-speckit-dialect.xml:139,189` under `vibevm/vibespecs/common/`. |
| Tasks | Plain document above **plus** separate pass after all specs: `SK/tasks.rs:17–33,35–97,101–117`, `SK/mod.rs:166–173,309–316`: `- [ xX]` conceptually (literal boxes `[ ]`, `[x]`, `[X]`), `T` + 3–58 digits, optional `[P]` then `[USn]`, description. Work-item `work-t<digits>`, nearest H2 group, parallel, serves spec story, checked observation, source/line. Duplicate/invalid ID or misplaced marker not accepted; unknown story reports Error but the item still records the reference. Checkbox ≠ `impl/done`. |

**Body vs shell.** `SK/body.rs:72–100,105–152` emits optional YAML fence, preamble, section blocks, then item children and outline children. `:155–193` puts construct lines into `text` fences; `:196–239` blanks title, front matter, separators, consumed lines and item ranges rather than shifting lines. **Only two direct `lower_blocks` calls**, `:222` for each body slice and `:265` for stripped item text. Starts are original one-based line numbers. Heading/item origin writes `:118–135,257–274` are section-only. `spec.rs`, `constitution.rs` and `other.rs` all call `assemble`, not a second Markdown frontend. `blocks.rs:56–86,89–131,189–221,224–250,253–275,285–324` under `crates/vibe-dialect/src/` uses CommonMark with tables; preserves inline Markdown literally. A leading fact-looking token in an eligible paragraph/list/table/quote can quarantine the **whole block** as a text fence + Info. Prefix list includes `@requires:`, `@status:`, `@fact:`, `@fact/`, `##` + ASCII letter; it is not a general detector of all markers (e.g. bare `@impl/done`, inline text, `@relates:`). Every ordinary fence has `fact: None`; a literal fence containing example directives must stay literal.

**Rule surface.** `SK/rules.rs:15–33,35–132,140–185,188–257,259–354`: constructors, not the parser/grammar. Info: stray file, non-MD, bad feature name. Error: non-UTF-8, document path collision, duplicate/invalid key, ambiguous story number, unknown task story. Warning: unclosed fence/comment, refused document path, story/task/clarification near misses, incomplete marker, misplaced/empty scenarios, item near miss, FR/SC outside section, lazy continuation, missing modal, invalid trailer. Error severity does not imply the entire lowering aborts. Shared diagnostics sort by location/code etc. (`crates/vibe-dialect/src/diagnostic.rs:192–214`). No dedicated malformed native fact/status/attribute rule in this edition.

**Recommendation, not current behavior.** Keep two views of a line: untouched numbered source for masking, question/task ownership and diagnostics; structural heading text with only a *validated* native suffix removed for edition recognition. Feed unmasked eligible content to a shared `vibe-specdoc` adapter which returns semantic blocks, heading metadata **and authored origins**; do not just call `from_markdown` independently per paragraph. Its grammar is at `crates/vibe-specdoc/src/md_attrs.rs:84–119,130–207,241–284,288–312`; marker/fence/carrier handling at `md_in.rs:48–70,120–203,217–255,317–358,424–459`. `{#id …}` sets ID/validated kind/key/labels; `##ID`/`@fact:ID` set carrier.fact.id; inline status/short form belongs to that carrier, header metadata to the owning document/section; `@fact/code:ID` is a fact on a carrier plus a reference from the immediately following fence, not a standalone fact on the fence. `@relates:<verb> <full spec URI>` is ordered section metadata, not arbitrary paragraph text. Keep existing SpecKit trailers, do not double-count; preserve written order. Use contextual native grammar, not global token search (escaped/inline code, front matter, fenced decoys). Keep vanilla blocks, statuses, line numbers and digests exactly as witnessed. Never overwrite inferred `FR-001`/`US1` with a different explicit ID, or silently change its key/kind; define conflicts and duplicate IDs (including fact vs generated section) as source-located errors. Addressable custom subheadings, including deeper-than-H3 spec headings, need an explicit opt-in structural rule so ordinary deeper headings keep their old text fences. Mask termination at `SK/spec/scan.rs:418–420` is especially relevant to fence bindings in FR continuations. Keep question association indexed by **sections**, not all new fact origins. Preserve original byte/line mapping across FR prefix and indentation stripping. Validate composed document, not only each substring.

**Specification blocker:** `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml:93,97,100,102,155–159,388–391,404–405` currently forbids emitting facts, mandates section-only origins, and freezes the section ID set for the *same source*, not just the vanilla corpus. A newly recognized `{#id}` on an input previously accepted as anonymous changes that set; a revision bump alone does not satisfy the shipped-edition law. Decide whether to retain a distinct edition or explicitly amend the law and define migration, recipe/pin invalidation and byte-compatibility policy. `vibevm/vibespecs/common/PROP-083-speckit-dialect.xml:149–153,161,189` also needs reconciliation (outline, priority, line ranges, plain docs). Bumping the recipe changes `LOWERED.toml` bytes even when document XML/digests do not change; specify which bytes are promised.

## 2. XML, manifest and `where` are three different interfaces

1. **XML semantics: yes for valid pivot instances of the requested fields; no blanket lossless codec for arbitrary structs or Markdown spelling.** `crates/vibe-dialect/src/tree.rs:37–79` emits `to_xml` per doc, hashes original and output bytes, clones `document.units`, sorts and writes schema 1. No deserialize/reparse in `render_tree`; it is not a serialization of all `Lowered` (changes/questions/tasks/diagnostics absent). `crates/vibe-specdoc/src/xml_out.rs:87–119,129–174,207–260,275–335,445–479,491–505` writes document/section status, ordered labels/relations, nested sections, paragraph/list units, named/generic facts, requires with status, status extras and fence `fact` reference. `xml_in_descent.rs:58–177,178–229,230–395,415–431`, `xml_blocks.rs:182–234,241–333,424–480`, `xml_facts.rs:106–205`, `xml_support.rs:142–213` are the corresponding typed readers. Label order/multiplicity and relation order/duplicates have dedicated tests (`xml_model_tests.rs:42–110`, `xml_relates_tests.rs:39ff`). Valid `@fact/code` is one counted fact plus one fence binding. Invalid IR is not guaranteed to round-trip: empty fact emits plain; `requires` without status is omitted by writer, rejected by reader if supplied; malformed ID, duplicate title/section/fact ID, metadata on idless section, or fence not binding prior carrier can fail (`xml_in_ids.rs:15–57`, `xml_model_tests.rs:151–205`). Arbitrary heading attributes are not a free-form XML bag. Edition metadata such as story priority is manifest-only; `crates/vibe-dialect/tests/render_tree.rs:81–127`.
2. **Authored origins: no fact ranges.** `crates/vibe-dialect/src/recipe.rs:65–84`, `manifest.rs:12–31,154–229,251–286,292–end` store per-document source/hash/space and `(id,start_line,end_line,attrs)` from the lowering; no automatic walk for facts, no typed fact-origin table. The schema-1 reader rejects unknown keys/schema; a fact ID string could syntactically fit `unit` but violates PROP-081:102 and would corrupt assumptions such as question ownership. Mirror setup `crates/vibe-workspace/src/install/dialect_mirror.rs:131–181,185–236,239–282` selects project mount vs key under `.vibe/mirrors`, reads the corresponding source, renders then reconciles exactly those files. Error diagnostics are counted and printed after writing, not proof the XML read back. Recommend explicit schema/versioned compatible reader path or separate origin artifact, specifying legacy behavior, per-kind ownership and no origins for synthesized tombstones. Do not infer Markdown positions by parsing pretty-printed XML.
3. **`where` resolves a document path, not an anchor to an authored line.** `crates/vibe-cli/src/commands/where_cmd.rs:31–40`, `crates/vibe-workspace/src/where_ctx/position.rs:33–52,57–132`: dispatch is numeric `file:line` or phrase; a `spec://…#ID` is a phrase unless coincidentally matching other syntax/text. Bound-target file positions even return the code provider directly. `where_ctx/phrase.rs:78–151,235–275,276–347` searches project/active-key XML, tracks enclosing section/title/fact for **text occurrences**, not attribute strings as an address lookup. `where_ctx/sources.rs:162–223,348–370` checks row/edition/converter and both hashes; chooses project vs bound checkout for **file**, translates physical cache to stable logical path, never consults `doc.units` for line. Stale source/output does not authorize an editable origin. `where_ctx/report.rs:8–28` has `editable_source_path`, snippet, optional lane byte offset, no authored line member. The bound-target test `where_ctx/sources.rs:386–438` tests path selection, not fact line lookup. Exact URI→line needs dispatch, report contract and verified origin lookup for both topologies; two linked checkouts with same URI must not share origin bytes.

## 3. Specmark/specmap vs coverage

* `xtask/src/main.rs:81`, `xtask/src/specmap.rs:16–22,49–66,67–94,95–144`: run packaged engine then host resolve gate; `--check` makes unresolved host citations blocking. It compares exact edge URI against `map.specUnits`, not `vibe where`, not emitted registry, not a recipe. Non-host edges outside carried map counted separately. `--with-change` is check-only and explicitly evaluates `native:<id>`, not a dialect delta overlay. Code `#[spec]`/`#[verifies]`/`scope!` describes edges, not target declarations. `specmap.toml:14–21,69` defines namespace, code roots, host spec root and excludes. `COREMAP/index.rs:58–96`, `mdspec/walk.rs:81–129,148–204`, `mdspec.rs:223–252`: walks configured Markdown **and XML**, skips split-brain pairs/excludes, strips physical `vibevm/vibespecs/` or `spec/`, removes extension and handles PROP/FEAT stems. No `LOWERED.toml` read, dialect-source discovery or lowering. A current project mirror under the configured root is scanned like native XML (including change-space docs; no manifest-space filtering). A stale project mirror can thus mint stale targets.
* `COREMAP/xmlspec.rs:169–203,205–253,256–334,398–419` mints valid title/section IDs and meaningful addressed paragraph/list facts. The engine's *own* XML reader admits kind/key/label and relates (`xmlspec/doc.rs:205–213,292–302`). Once lowerer produces genuine supported XML, a valid `#CUSTOM_SECTION_ID` or ordinary `#AUTH-1` can resolve in a scanned project mirror without changing specmap. **Not universal:** quote/cell facts and the carrier bound to the next fence are explicitly below specmap's grain; it skips `@fact/code` even with a valid ID and status. Exposing these as code citation targets is a deliberate engine/parity change, not just unquarantining. Target cache outside configured spec root is not automatically scanned; adding `.vibe/mirrors` indiscriminately both risks multiple checkout observations and would mint a physical-prefix URI by `mdspec.rs:223–252`. Need explicit selected source/map inputs, logical rebasing and stale/missing checks; do not index all keys. For stealth code outside Vibe project also select correct **code** root/authority, not just XML.
* Coverage uses **two inputs**. CLI `crates/vibe-cli/src/commands/coverage.rs:9–33` passes selected pair plus `HostTraceCoverage`; `crates/vibe-requirements/src/coverage/query.rs:92–131,168–184` computes expected + snapshot; `coverage.rs:43–75` left-joins expected addresses to map membership/implements/verifies edges (`target-missing-from-map` is distinct from no verifies edge). `crates/vibe-trace/src/providers/coverage.rs:17–23,35–57`, `docscan.rs:205–213` and `providers/coverage_tests.rs:14–42,76–113`: live map, not committed `specmap.json`, not an execution attestation. Provider receives **workspace root only**. Prefix expected addresses use `crates/vibe-requirements/src/units/query.rs:155–179,194–205,241–252`: observe host and slots, then **baseline, kind=req, non-tombstone, address prefix** only. `sources.rs:111–129,243–282` gives host selected *Vibe* root to `observe_authored_source`, no bound target. Thus project-anchored dialect expected units re-lower in memory; installed materialized inputs are separate. Target-anchored host prefix observation can miss units or observe unrelated same-named project bytes, even though CLI paired selection succeeded. Map snapshot can independently miss the target/edges. `--change` expected set is union of affected/new; `change/fold/addresses.rs:29–65,69–129` indexes live **req sections** in applied subtrees, not every child fact or section. SpecKit FR/story/SC live in change, not baseline; constitution principle also not a baseline req. Neither a generic custom section nor a fact becomes a coverage row merely by resolving in specmap. For `kind=req` custom sections, eligibility depends on space/selector. Keep denominator unless owner explicitly wants a new fact/all-anchor coverage contract; fix topology independently. Test counted rows, missing-target state, and deliberate non-rows separately.

## 4. Facts scan, registry and L2 sync

`vibevm/vibespecs/common/PROP-046-adoption-facts-registry.xml:13–22` distinguishes authored truth from consumer adoption. `crates/vibe-facts/src/lib.rs:3–16,127–177`, `store.rs:37–55,147–179,222–247`: registry and validation are in `store.rs`/`lib.rs`, **no `src/registry.rs`**. `crates/vibe-cli/src/commands/facts.rs:85–118,119–160,198–226,315–365,453–489`: list/get use persisted records; adopt/report concern package facts; sync checks or explicitly reconciles existing host records. `facts` subcommands resolve current directory with `vibe.toml`, not stealth-pair selection (`commands/mod.rs:14–25`); running in a target checkout with no manifest is not equivalent to running in its Vibe root.

* **Census:** `crates/vibe-facts/src/scan.rs:245–289,337–405,430–497`, `scan/declared_capture.rs:10–33`, `scan/host.rs:15–45,85–116`: legacy native walk over spec root (.md/.xml), exclude generated boot and declared mounts for host; explicit inventory captures supported native selections (`crates/vibe-spec/src/source_policy/inventory.rs:101–115`, `source_policy/dialect_mode_tests.rs:54–91`). This is not a universal test for a `LOWERED.toml` sentinel on every directory. After Available host native observation, `scan/dialect.rs:26–89,90–149` captures each registered row, re-lowers from **authored bytes**, mints from logical `<mount>/<doc>`, joins section origins, detects duplicate full fact addresses, records/rechecks input witnesses; lowering diagnostics collected, not automatically Invalid. Current host census uses `hold(root)` and `capture_in(...)`, **not** `capture_dialect_tree_anchored`; compare `:303–326,348–380,410–432,450–470`. Unbound/wrong root can give an empty tree, not necessarily a refusal. Installed slots instead read binding/native bytes and apply manifest metadata/stale warning, no re-lowering from source (`scan/installed.rs:16–132`, `scan/dialect.rs:160–198,208–265`).
* **What it counts:** `report.rs:36–43,69–142`: req/principle section rows; recurse paragraphs, lists, quotes, table cells and applicable doc carriers; ID required. Fact status reduced to stage/state, requirements/tombstone copied; fence itself ignored (preceding carrier provides typed fact once). `units.rs:129–165` is *sections only*, keeps first label, not all labels, plus relations, digest and tombstone. XML preserving a field does not imply every report exposes it. With current lowering a leading `@fact:AUTH-1 … @status:impl/done` is not minted: on the supported ordinary body route it becomes opaque Info, not a mandatory error. After correct rich lowering project-anchored census can count the fact without scanning a mirror; target-anchored census still needs target plumbing.
* **Sync is a different reader:** `sync.rs:47–80,88–147,150–207,213–273,275–291`: only `origin=spec` addresses already in registry; nothing needed → clean without opening spec files. Legacy walks `vibevm/vibespecs` recursively, does **not** exclude declared mounts/LOWERED directories; filters to cited canonical doc paths, projects XML to Markdown, runs progress-core, selects marked facts and non-document/non-section markers. Mismatch compares status; missing marked fact → `spec_status=None`; reconcile can **remove** record. Locations are from the projection, not original dialect lines. Explicit/explicit-empty branch `sync/declared.rs:9–54` captures cited **native** files; `crates/vibe-spec/src/source_policy/host.rs:211–249` missing/ambiguous native citation → error before reconcile, not permission to delete. `source_policy.rs:311–339`, `source_policy/dialect_mode_tests.rs:19–39`: dialect rows alone do not normally opt a project into explicit native policy; distinguish an explicit mixed source policy and package-specific modes.

| Project / checkout case | Predicted user-visible result for a dialect fact |
|---|---|
| Normal or isolated stealth, `anchor=project` | With no host record, no sync mismatch regardless of authoring; list remains registry-only. Existing host record, dialect-only legacy policy: reads last project **mirror** if it exists. Today no marked fact there → mismatch and `--write` may remove record. With future rich lowering, current mirror can match/update; stale or absent mirror can still produce wrong outcome. Mixed explicit policy: cited dialect doc is not an admitted native source merely because it has a mirror; expect capture refusal absent independent qualifying native candidate. |
| Overlay stealth, `anchor=target`, including linked checkout | CLI `check` passes bound target to lowered-mirror comparison, not to FactsSync (`crates/vibe-check/src/lib.rs:540–562`, `crates/vibe-cli/src/commands/check.rs:24–67`). L2 legacy doesn't walk `.vibe/mirrors/<key>` or selected authored checkout. Same URI can erroneously be missing (or matched to stale project-mount bytes); `--write` from Vibe root can drop host record. Mixed explicit path is still native-only. Standalone `facts` from unmanifested target fails before scanning. Do not delete on unavailable/mismatched checkout; also decide registry policy for two real worktrees with different statuses at the same logical URI. |

`crates/vibe-check/src/checks/facts_sync.rs:21–59`: no registry directory → no finding; invalid registry/read error → Error; each mismatch → Error. This is a gate on agreement, not completeness. `vibe check` may have unrelated findings; no claim it always exits zero. Proposed fix: resolve cited dialect docs from selected, bounded authored capture, with source-file/line origins; keep cited-doc-only, asymmetric host/package semantics, recheck-before-write, and distinguish truly deleted anchor from unavailable reader, edition, stale cache or unselected checkout. Test dry run before every write witness.

## 5. Checks, changes, process, and tree

* `crates/vibe-check/src/checks/lowered_mirror.rs:92–157,158–196`: project mount or selected checkout key; unowned existing dir → Error, failure to capture → Error, missing/different owned files → stale Warning. Byte-compares full rendered file map; **does not parse its own XML or surface every lowering diagnostic**. Rich fields alone only change expected bytes. `commands/dialect.rs:89–138,144–184,188–205` in `crates/vibe-cli/src/` is the explicit lower/diagnostic/sync surface. `checks/boot_directory.rs:45–91,136–201` in `crates/vibe-check/src/` checks direct files of boot directory, generated INDEX/STATIC handling, collisions and authored format; not a mounted-spec schema gate. `checks/unit_model.rs:41–79,104–127` filters host mount dirs. A green check does not prove a generated mirror is valid pivot XML.
* `crates/vibe-requirements/src/change/model/dialect.rs:251–259,287–354,364–399,402–469`: selects correct authored root, captures/rechecks, calls recipe in memory, inserts baseline docs as `SpecDoc`, clones section payload and qualifies operation targets; filters diagnostics to change dir. No XML schema rejecting modeled facts/labels here. `change/fold/dialect.rs:59–107,128–137`: errors stop; must have patch backend. `crates/vibe-dialect/src/registry.rs:57–75` registers OpenSpec patching, not SpecKit. `crates/vibe-cli/src/commands/change/pin.rs:13–35` explicitly refuses SpecKit. SpecKit’s absence of fold/pin is by design, not new failure from a fact. `change/pin_dialect.rs:37–93` (requirements crate) computes OpenSpec digest pins, decodes lowered target to original key, checks existing pin recipe and refresh flag. Rich content changes a section digest when semantically different; pinning does not validate rich XML or suppress writing solely because a recipe emitted an error. CLI checks `pins.refused`, not a generic all-diagnostics exit.
* OpenSpec applies text patches, not XML serialization: `crates/vibe-dialect/src/openspec/patch.rs:50–93,262–311,371–394`, `crates/vibe-requirements/src/change/fold/dialect_patch.rs:21–60,95–149`, `crates/vibe-dialect/src/patch.rs:262–288,307–343`. Re-lowering the edited tree must match expected unit digests and leave unrelated units intact. Treat matching decorated structural headings, retaining consumed/continuation bytes and closing with tombstones as compatibility requirements; no assumption that a rich XML round-trip proves patching. Invalid relations, duplicate ids/keys, a kinded child under a scenario etc. can be real structural refusals, not arbitrary schema hostility (`crates/vibe-requirements/src/change/fold/invariants.rs:39–66`, `crates/vibe-specdoc/src/unit_model.rs:75–end`).
* `crates/vibe-requirements/src/process.rs:242–270,313–349`, `process/candidates.rs:52–99`, `process/gate_files.rs:11–65`: edition process selects feature/change dirs and authored artifact/gate observations; target rows bind disjoint target, no extra tag whitelist for rich pivot XML. Do not turn task checkbox/clarifications into completed implementation. `crates/vibe-workspace/src/tree/v2.rs:310–343,393–435` **does** verify manifest/output hash, admit baseline docs only, read strict `from_xml` under logical mount, then collect section tombstone→heir rows. Valid modeled facts do not harm this facet; invalid combined IR can fail here even if mirror bytes compare equal. This is not an index of all fact anchors.

## 6. Required Mode 3 evidence (not run)

| Witness | What must be observed; negative control |
|---|---|
| Vanilla compatibility | Run existing SpecKit unit/integration suites and all six SpecKit golden trees. Compare XML, native unit IDs/digests, diagnostics, questions, tasks and origin attrs/lines; check manifest recipe-version differences separately. Include all vanilla OpenSpec corpora and pin/apply/close/archive tests. Existing `crates/vibe-dialect/tests/speckit_corpus.rs:57–98,107–249`, `blocks_lowering.rs:99–122`, `blocks_containers.rs:104–125` explicitly exercise previous quarantine; do not quietly bless changed expectations as vanilla. |
| Rich SpecKit feature and plain files | Constitution, FR/SC, story/scenario, plan, tasks, research, data-model, quickstart and nested contract. Include H2/H3/deeper custom ID, key/labels, explicit status/short form, ordered relations + edition trailers, repeated FR numbers across documents, inline clarification retained. Verify deep `from_xml(to_xml(doc)) == doc`, both named and reserved-name/generic fact elements, bound fence and preceding carrier, multiple labels; equal bytes on repeat. Include malformed directive, duplicate generated/custom/fact IDs, bad relation, missing fence binding, cross-FR association, masked decoy, literal escape, CRLF/BOM/blank lines and exact source ranges. |
| Mirror / where / selected checkout | Normal + isolated project anchors; overlay with explicit pair and two linked worktrees with divergent facts at same URI and different authored line numbers. Sync both, assert stable logical URI, actual **editable path and numeric line**, never XML line, cache key or sibling checkout. Touch authored and mirror bytes independently: stale/tampered hash or missing binding must not produce falsely editable origin. Existing `crates/vibe-cli/tests/cli_stealth_dialects.rs:103–122,162–223`, `crates/vibe-workspace/src/where_ctx/sources.rs:386–438` cover adjacent paths only. |
| Map and coverage are separable | Add real code edges to ordinary fact, custom section, req and code-bound/quote/cell facts; assert documented eligibility vs intended new scope, cold `specmap --check`, stale/missing mirror, cache-only and no cross-worktree edges. Force absent/present target and verify `coverage --prefix` and `--change` by exact rows/states, not exit status. Test SpecKit change-space FR **excluded** from baseline denominator, mirror-only stale URI disagreement and section fact changing parent req digest without becoming a req row. |
| Facts and registry | Test authored census without mirror, current and deliberately stale mirrors, installed package lowered slot, project legacy dialect-only and mixed explicit policies, missing manifest from target cwd. Test no registry record, equal, unequal, genuinely deleted, reader unavailable, missing cache and adversarial wrong-checkout same address; verify exact mismatches and registry bytes before/after, no deletion on uncertainty, package records untouched. Test `facts list/get` separately from sync, check, report/adopt. |
| Check/patch/acceptance | `dialect check` vs `check` vs strict XML reader; invalid unit reported at authored file/line. OpenSpec baseline/delta with same logical requirement name and facts/status/attrs: pin→apply→verify untouched sibling bytes/digests→close→archive/tombstone, repeated sync stable, source file stays Markdown. SpecKit should still refuse OpenSpec pin/fold. Replay and linked-worktree isolation. Run with independently authored cold acceptance fixtures per campaign VISION, not just self-generated golden snapshots. |

### Inventory: physical line and existing test counts

The inventory below reports newline counts (`wc -l`) and literal Rust `#[test]` declarations (not discovery/execution; excludes doctests, fixtures and macro-generated tests). Group summaries are sums of disjoint file entries; named integration suites included so zero tests in a production module is not mistaken for zero coverage. Source/test inventory is scoped to the named consumer surfaces plus directly relevant dependency code, not unrelated CLI commands or unrelated xtasks.

#### SpecKit recipe and its integration suites
23 files · 4982 physical lines · 40 test declarations.
```text
lines  tests  path
  277      0  crates/vibe-dialect/src/speckit/body.rs
  124      0  crates/vibe-dialect/src/speckit/constitution.rs
  349      0  crates/vibe-dialect/src/speckit/lex.rs
  208      8  crates/vibe-dialect/src/speckit/lex_tests.rs
  316      0  crates/vibe-dialect/src/speckit/mod.rs
   61      0  crates/vibe-dialect/src/speckit/other.rs
  131      0  crates/vibe-dialect/src/speckit/questions.rs
  356      0  crates/vibe-dialect/src/speckit/rules.rs
  494      0  crates/vibe-dialect/src/speckit/spec/scan.rs
  202      0  crates/vibe-dialect/src/speckit/spec.rs
  117      0  crates/vibe-dialect/src/speckit/tasks.rs
  179      2  crates/vibe-dialect/tests/speckit_constitution.rs
  195      2  crates/vibe-dialect/tests/speckit_constructs.rs
  293      7  crates/vibe-dialect/tests/speckit_corpus.rs
  177      4  crates/vibe-dialect/tests/speckit_discovery.rs
  161      2  crates/vibe-dialect/tests/speckit_plain.rs
  175      1  crates/vibe-dialect/tests/speckit_plain_units.rs
  170      2  crates/vibe-dialect/tests/speckit_questions.rs
  216      3  crates/vibe-dialect/tests/speckit_requirements.rs
  153      2  crates/vibe-dialect/tests/speckit_rules.rs
  196      3  crates/vibe-dialect/tests/speckit_spec_outline.rs
  194      2  crates/vibe-dialect/tests/speckit_stories.rs
  238      2  crates/vibe-dialect/tests/speckit_tasks.rs
```

#### Shared dialect and regression suites
31 files · 7125 physical lines · 76 test declarations.
```text
lines  tests  path
  346      0  crates/vibe-dialect/src/blocks.rs
  222      0  crates/vibe-dialect/src/diagnostic.rs
   35      0  crates/vibe-dialect/src/lib.rs
  269      3  crates/vibe-dialect/src/manifest/tests.rs
  330      0  crates/vibe-dialect/src/manifest.rs
  424      0  crates/vibe-dialect/src/openspec/patch.rs
  453      0  crates/vibe-dialect/src/patch.rs
  174      0  crates/vibe-dialect/src/process.rs
  299      0  crates/vibe-dialect/src/recipe.rs
   76      0  crates/vibe-dialect/src/registry.rs
   85      0  crates/vibe-dialect/src/tree.rs
  137      4  crates/vibe-dialect/tests/blocks_containers.rs
  136      4  crates/vibe-dialect/tests/blocks_lowering.rs
   74      2  crates/vibe-dialect/tests/lowered_manifest_corpus.rs
  225      3  crates/vibe-dialect/tests/openspec_archive.rs
  185      4  crates/vibe-dialect/tests/openspec_baseline.rs
  223      3  crates/vibe-dialect/tests/openspec_changes.rs
  133      7  crates/vibe-dialect/tests/openspec_corpus.rs
  353      3  crates/vibe-dialect/tests/openspec_delta_documents.rs
  283      3  crates/vibe-dialect/tests/openspec_deltas.rs
  195      3  crates/vibe-dialect/tests/openspec_new_capability.rs
  435      4  crates/vibe-dialect/tests/openspec_patch.rs
  306      3  crates/vibe-dialect/tests/openspec_pins_and_conflicts.rs
  225      3  crates/vibe-dialect/tests/openspec_removals.rs
  228      3  crates/vibe-dialect/tests/openspec_rules.rs
  220      3  crates/vibe-dialect/tests/openspec_tombstones.rs
  158      4  crates/vibe-dialect/tests/openspec_upstream.rs
  351      4  crates/vibe-dialect/tests/patch_edits.rs
  203      5  crates/vibe-dialect/tests/recipe_contract.rs
  141      3  crates/vibe-dialect/tests/render_tree.rs
  201      5  crates/vibe-dialect/tests/standard_processes.rs
```

#### Facts (complete crate Rust sources and tests)
34 files · 7307 physical lines · 85 test declarations.
```text
lines  tests  path
  124      4  crates/vibe-facts/src/kinded_rows_tests.rs
  490      0  crates/vibe-facts/src/lib.rs
   72      0  crates/vibe-facts/src/lifecycle.rs
  133      1  crates/vibe-facts/src/overlay.rs
  143      0  crates/vibe-facts/src/report.rs
   68      2  crates/vibe-facts/src/scan/declared/data_tests.rs
   40      1  crates/vibe-facts/src/scan/declared/dialect_walk_tests.rs
  147      5  crates/vibe-facts/src/scan/declared/export/tests.rs
  111      0  crates/vibe-facts/src/scan/declared/export.rs
  167      0  crates/vibe-facts/src/scan/declared/walk.rs
  307      0  crates/vibe-facts/src/scan/declared.rs
  122      0  crates/vibe-facts/src/scan/declared_capture.rs
  533      0  crates/vibe-facts/src/scan/dialect.rs
   43      1  crates/vibe-facts/src/scan/dialect_tests.rs
  118      0  crates/vibe-facts/src/scan/host.rs
  187      1  crates/vibe-facts/src/scan/installed.rs
  570      0  crates/vibe-facts/src/scan.rs
  413      9  crates/vibe-facts/src/scan_tests.rs
  393      7  crates/vibe-facts/src/scan_units_tests.rs
  283      8  crates/vibe-facts/src/scan_witness_tests.rs
  316      0  crates/vibe-facts/src/store.rs
   55      0  crates/vibe-facts/src/sync/declared.rs
  507     12  crates/vibe-facts/src/sync/m_06_a_4_cases.rs
  307      0  crates/vibe-facts/src/sync.rs
  395      9  crates/vibe-facts/src/tests.rs
  112      3  crates/vibe-facts/src/tombstone_tests.rs
  203      0  crates/vibe-facts/src/units.rs
  129      4  crates/vibe-facts/src/units_tests.rs
  133      1  crates/vibe-facts/tests/dialect_origins.rs
  146      4  crates/vibe-facts/tests/dialect_scan.rs
  145      3  crates/vibe-facts/tests/dialect_slot_origins.rs
  105      4  crates/vibe-facts/tests/dialect_tree.rs
   45      2  crates/vibe-facts/tests/inline_anchor_opacity.rs
  245      4  crates/vibe-facts/tests/judging_exempt.rs
```

#### Checks and their focused tests
12 files · 2537 physical lines · 25 test declarations.
```text
lines  tests  path
   40      1  crates/vibe-check/src/checks/boot_directory/tests/system_prompt_files.rs
  381     10  crates/vibe-check/src/checks/boot_directory/tests.rs
  186      1  crates/vibe-check/src/checks/boot_directory/tracked_prompt.rs
  248      0  crates/vibe-check/src/checks/boot_directory.rs
  135      2  crates/vibe-check/src/checks/facts_sync.rs
  193      4  crates/vibe-check/src/checks/lowered_mirror/tests.rs
  202      0  crates/vibe-check/src/checks/lowered_mirror.rs
  137      3  crates/vibe-check/src/checks/unit_links/tests.rs
  142      0  crates/vibe-check/src/checks/unit_links.rs
  160      4  crates/vibe-check/src/checks/unit_model/tests.rs
  131      0  crates/vibe-check/src/checks/unit_model.rs
  582      0  crates/vibe-check/src/lib.rs
```

#### Requirements/coverage, changes, process, units and sources
110 files · 21784 physical lines · 150 test declarations.
```text
lines  tests  path
  132      0  crates/vibe-requirements/src/change/capture.rs
  119      2  crates/vibe-requirements/src/change/capture_cases.rs
  317      0  crates/vibe-requirements/src/change/check.rs
   95      3  crates/vibe-requirements/src/change/check_freshness_cases.rs
  158      0  crates/vibe-requirements/src/change/close.rs
  103      3  crates/vibe-requirements/src/change/close_cases.rs
  245      3  crates/vibe-requirements/src/change/close_dialect_cases.rs
  397      5  crates/vibe-requirements/src/change/dialect_change_cases.rs
  200      3  crates/vibe-requirements/src/change/dialect_list_cases.rs
  259      4  crates/vibe-requirements/src/change/dialect_pin_cases.rs
  142      3  crates/vibe-requirements/src/change/documents_cases.rs
  151      0  crates/vibe-requirements/src/change/drift.rs
  150      4  crates/vibe-requirements/src/change/drift_cases.rs
  460      0  crates/vibe-requirements/src/change/evaluation.rs
  171      1  crates/vibe-requirements/src/change/fold/address_cases.rs
  130      0  crates/vibe-requirements/src/change/fold/addresses.rs
  120      0  crates/vibe-requirements/src/change/fold/apply.rs
   74      0  crates/vibe-requirements/src/change/fold/conflicts.rs
   49      0  crates/vibe-requirements/src/change/fold/created.rs
  245      0  crates/vibe-requirements/src/change/fold/dialect.rs
  296      0  crates/vibe-requirements/src/change/fold/dialect_apply.rs
  188      0  crates/vibe-requirements/src/change/fold/dialect_patch.rs
  259      0  crates/vibe-requirements/src/change/fold/effect.rs
   96      0  crates/vibe-requirements/src/change/fold/input.rs
   67      0  crates/vibe-requirements/src/change/fold/invariants.rs
   33      0  crates/vibe-requirements/src/change/fold/mod.rs
  480      0  crates/vibe-requirements/src/change/fold/plan.rs
  199      0  crates/vibe-requirements/src/change/fold/preflight.rs
   54      0  crates/vibe-requirements/src/change/fold/report.rs
  191      1  crates/vibe-requirements/src/change/fold/view_cases.rs
   36      0  crates/vibe-requirements/src/change/fold/views.rs
  227      0  crates/vibe-requirements/src/change/fold/write.rs
  247      3  crates/vibe-requirements/src/change/fold/write_cases.rs
  334      7  crates/vibe-requirements/src/change/fold_apply_cases.rs
  126      3  crates/vibe-requirements/src/change/fold_conflict_cases.rs
  310      4  crates/vibe-requirements/src/change/fold_dialect_apply_cases.rs
  268      3  crates/vibe-requirements/src/change/fold_dialect_cases.rs
  224      4  crates/vibe-requirements/src/change/fold_dialect_patch_cases.rs
  199      3  crates/vibe-requirements/src/change/fold_effect_cases.rs
  150      3  crates/vibe-requirements/src/change/fold_mount_cases.rs
  223      3  crates/vibe-requirements/src/change/fold_plan_cases.rs
  193      4  crates/vibe-requirements/src/change/fold_rule_cases.rs
  226      3  crates/vibe-requirements/src/change/fold_title_cases.rs
  269      0  crates/vibe-requirements/src/change/freshness.rs
  189      4  crates/vibe-requirements/src/change/freshness_cases.rs
   93      0  crates/vibe-requirements/src/change/identity.rs
   20      0  crates/vibe-requirements/src/change/lifecycle.rs
  182      5  crates/vibe-requirements/src/change/m_02_b_1_cases.rs
  180      3  crates/vibe-requirements/src/change/m_02_b_2_cases.rs
  111      0  crates/vibe-requirements/src/change/mod.rs
  494      1  crates/vibe-requirements/src/change/model/dialect.rs
  420      0  crates/vibe-requirements/src/change/model/documents.rs
  447      4  crates/vibe-requirements/src/change/model/held.rs
  281      0  crates/vibe-requirements/src/change/model.rs
  211      3  crates/vibe-requirements/src/change/model_cases.rs
  109      0  crates/vibe-requirements/src/change/op/drop.rs
  191      0  crates/vibe-requirements/src/change/op/payload.rs
  166      1  crates/vibe-requirements/src/change/op/pin.rs
  387      1  crates/vibe-requirements/src/change/op.rs
  204      4  crates/vibe-requirements/src/change/overlay_target_cases.rs
   95      0  crates/vibe-requirements/src/change/pin_dialect.rs
  208      0  crates/vibe-requirements/src/change/read.rs
  415      1  crates/vibe-requirements/src/change/replay/git_tree.rs
  362      0  crates/vibe-requirements/src/change/replay/layout.rs
  131      1  crates/vibe-requirements/src/change/replay/layout_tests.rs
  316      2  crates/vibe-requirements/src/change/replay.rs
  293      0  crates/vibe-requirements/src/change/report.rs
  151      2  crates/vibe-requirements/src/change/report_cases.rs
  130      0  crates/vibe-requirements/src/change/review/diff.rs
  109      3  crates/vibe-requirements/src/change/review/diff_cases.rs
  162      0  crates/vibe-requirements/src/change/review/git_base/historical_dialect.rs
  168      1  crates/vibe-requirements/src/change/review/git_base/historical_dialect_cases.rs
  135      0  crates/vibe-requirements/src/change/review/git_base.rs
  178      1  crates/vibe-requirements/src/change/review/git_base_cases.rs
   20      0  crates/vibe-requirements/src/change/review/mod.rs
   91      1  crates/vibe-requirements/src/change/review/question_cases.rs
   96      0  crates/vibe-requirements/src/change/review/questions.rs
  200      0  crates/vibe-requirements/src/change/review/render.rs
  167      1  crates/vibe-requirements/src/change/review/render_cases.rs
  252      0  crates/vibe-requirements/src/change/review/report.rs
  253      1  crates/vibe-requirements/src/change/review/report_cases.rs
   49      0  crates/vibe-requirements/src/change/scaffold.rs
  137      0  crates/vibe-requirements/src/coverage/evidence.rs
  157      2  crates/vibe-requirements/src/coverage/evidence_tests.rs
   80      0  crates/vibe-requirements/src/coverage/provider.rs
  239      0  crates/vibe-requirements/src/coverage/query.rs
  270      2  crates/vibe-requirements/src/coverage/query_tests.rs
  109      1  crates/vibe-requirements/src/coverage/row_tests.rs
   86      0  crates/vibe-requirements/src/coverage.rs
  105      0  crates/vibe-requirements/src/process/candidates.rs
  184      2  crates/vibe-requirements/src/process/gate_files.rs
  218      1  crates/vibe-requirements/src/process/native_gates.rs
  125      1  crates/vibe-requirements/src/process/protocol_tests.rs
   80      0  crates/vibe-requirements/src/process/report.rs
  252      1  crates/vibe-requirements/src/process/selection.rs
  598     11  crates/vibe-requirements/src/process/tests.rs
  554      0  crates/vibe-requirements/src/process.rs
  109      0  crates/vibe-requirements/src/sources/installed.rs
  453      0  crates/vibe-requirements/src/sources.rs
  150      0  crates/vibe-requirements/src/units/links.rs
  166      3  crates/vibe-requirements/src/units/links_tests.rs
   26      0  crates/vibe-requirements/src/units/mod.rs
  201      2  crates/vibe-requirements/src/units/query/dialect_tests.rs
  279      6  crates/vibe-requirements/src/units/query/tests.rs
  370      0  crates/vibe-requirements/src/units/query.rs
   78      0  crates/vibe-requirements/src/units/report.rs
  133      2  crates/vibe-requirements/src/units/tests.rs
   61      1  crates/vibe-requirements/src/units/text/tests.rs
   38      0  crates/vibe-requirements/src/units/text.rs
  248      3  crates/vibe-requirements/src/units/unit_links_tests.rs
```

#### Workspace mirrors, where and tree
24 files · 6407 physical lines · 58 test declarations.
```text
lines  tests  path
  245      8  crates/vibe-workspace/src/install/dialect_mirror/tests.rs
  317      0  crates/vibe-workspace/src/install/dialect_mirror.rs
  162      0  crates/vibe-workspace/src/tree/artifacts/embeds.rs
  243      2  crates/vibe-workspace/src/tree/artifacts/markers.rs
  530     14  crates/vibe-workspace/src/tree/artifacts.rs
  117      3  crates/vibe-workspace/src/tree/diagnostics.rs
  513      3  crates/vibe-workspace/src/tree/in_place/read.rs
   81      0  crates/vibe-workspace/src/tree/in_place.rs
  404      0  crates/vibe-workspace/src/tree/model.rs
  421     15  crates/vibe-workspace/src/tree/tests.rs
  112      0  crates/vibe-workspace/src/tree/v2/legacy_xml.rs
  229      4  crates/vibe-workspace/src/tree/v2/tests.rs
  441      0  crates/vibe-workspace/src/tree/v2.rs
  594      0  crates/vibe-workspace/src/tree.rs
  315      1  crates/vibe-workspace/src/where_ctx/layers.rs
  349      0  crates/vibe-workspace/src/where_ctx/phrase.rs
  135      2  crates/vibe-workspace/src/where_ctx/phrase_tests.rs
  253      0  crates/vibe-workspace/src/where_ctx/position.rs
  173      1  crates/vibe-workspace/src/where_ctx/position_tests.rs
   60      0  crates/vibe-workspace/src/where_ctx/provider.rs
  112      1  crates/vibe-workspace/src/where_ctx/report.rs
  440      1  crates/vibe-workspace/src/where_ctx/sources.rs
  134      3  crates/vibe-workspace/src/where_ctx/sources_tests.rs
   27      0  crates/vibe-workspace/src/where_ctx.rs
```

#### CLI commands and integration witnesses
37 files · 11855 physical lines · 88 test declarations.
```text
lines  tests  path
   90      0  crates/vibe-cli/src/commands/change/answer.rs
  151      0  crates/vibe-cli/src/commands/change/apply.rs
   91      0  crates/vibe-cli/src/commands/change/ask.rs
   48      0  crates/vibe-cli/src/commands/change/close.rs
   51      0  crates/vibe-cli/src/commands/change/dialect.rs
   31      0  crates/vibe-cli/src/commands/change/home.rs
  219      0  crates/vibe-cli/src/commands/change/mod.rs
  188      0  crates/vibe-cli/src/commands/change/new.rs
  137      0  crates/vibe-cli/src/commands/change/op.rs
   94      0  crates/vibe-cli/src/commands/change/pin.rs
  101      0  crates/vibe-cli/src/commands/change/questions.rs
  198      0  crates/vibe-cli/src/commands/change/rebase.rs
   37      0  crates/vibe-cli/src/commands/change/review.rs
   58      4  crates/vibe-cli/src/commands/check/tests.rs
  356      0  crates/vibe-cli/src/commands/check.rs
   40      0  crates/vibe-cli/src/commands/coverage.rs
  230      0  crates/vibe-cli/src/commands/dialect.rs
  175      5  crates/vibe-cli/src/commands/facts/selected/tests.rs
  286      0  crates/vibe-cli/src/commands/facts/selected.rs
  512      0  crates/vibe-cli/src/commands/facts.rs
  136      0  crates/vibe-cli/src/commands/mod.rs
   27      0  crates/vibe-cli/src/commands/stealth_select.rs
   57      0  crates/vibe-cli/src/commands/where_cmd.rs
   43      1  crates/vibe-cli/tests/cli_artifacts_quiet.rs
  300      2  crates/vibe-cli/tests/cli_change_dialect.rs
  202      1  crates/vibe-cli/tests/cli_coverage.rs
  141      4  crates/vibe-cli/tests/cli_dialect.rs
  261      6  crates/vibe-cli/tests/cli_dialect_mirror.rs
  362      6  crates/vibe-cli/tests/cli_display_golden_coverage.rs
  550      7  crates/vibe-cli/tests/cli_facts.rs
  464     13  crates/vibe-cli/tests/cli_facts_declared.rs
  567     13  crates/vibe-cli/tests/cli_facts_selected.rs
  273      6  crates/vibe-cli/tests/cli_stealth_dialects.rs
  218      2  crates/vibe-cli/tests/trial_1_three_dialects.rs
  478      3  crates/vibe-cli/tests/trinity_w0a_dialect.rs
 4566     14  crates/vibe-cli/tests/trinity_w3_speckit.rs
  117      1  crates/vibe-cli/tests/where_context.rs
```

#### Specmap & coverage provider
16 files · 4961 physical lines · 8 test declarations.
```text
lines  tests  path
  277      0  crates/vibe-trace/src/docscan.rs
   89      0  crates/vibe-trace/src/providers/coverage.rs
  139      2  crates/vibe-trace/src/providers/coverage_tests.rs
  123      1  crates/vibe-trace/src/providers.rs
  134      0  specmap.toml
  455      3  vibevm/vibepacks/org.vibevm.ai-native/rust-ai-native-lang/v1.0.13/crates/vendor/core-ai-native-specmap/src/authority.rs
  534      0  vibevm/vibepacks/org.vibevm.ai-native/rust-ai-native-lang/v1.0.13/crates/vendor/core-ai-native-specmap/src/index.rs
  289      0  vibevm/vibepacks/org.vibevm.ai-native/rust-ai-native-lang/v1.0.13/crates/vendor/core-ai-native-specmap/src/mdspec/walk.rs
  503      0  vibevm/vibepacks/org.vibevm.ai-native/rust-ai-native-lang/v1.0.13/crates/vendor/core-ai-native-specmap/src/mdspec.rs
  527      0  vibevm/vibepacks/org.vibevm.ai-native/rust-ai-native-lang/v1.0.13/crates/vendor/core-ai-native-specmap/src/xmlspec/blocks.rs
  337      0  vibevm/vibepacks/org.vibevm.ai-native/rust-ai-native-lang/v1.0.13/crates/vendor/core-ai-native-specmap/src/xmlspec/doc.rs
  298      2  vibevm/vibepacks/org.vibevm.ai-native/rust-ai-native-lang/v1.0.13/crates/vendor/core-ai-native-specmap/src/xmlspec/facts.rs
  449      0  vibevm/vibepacks/org.vibevm.ai-native/rust-ai-native-lang/v1.0.13/crates/vendor/core-ai-native-specmap/src/xmlspec.rs
  416      0  xtask/src/cli.rs
  233      0  xtask/src/main.rs
  158      0  xtask/src/specmap.rs
```

#### Native codec/policy evidence
20 files · 6687 physical lines · 54 test declarations.
```text
lines  tests  path
   93      2  crates/vibe-spec/src/source_policy/dialect_mode_tests.rs
  305      0  crates/vibe-spec/src/source_policy/host.rs
  468      0  crates/vibe-spec/src/source_policy/inventory.rs
  534      0  crates/vibe-spec/src/source_policy.rs
  589      1  crates/vibe-specdoc/src/doc.rs
  343      0  crates/vibe-specdoc/src/md_attrs.rs
  157      0  crates/vibe-specdoc/src/md_in/map.rs
  188      0  crates/vibe-specdoc/src/md_in/metadata.rs
  556      0  crates/vibe-specdoc/src/md_in.rs
  482     20  crates/vibe-specdoc/src/md_in_tests.rs
  151      0  crates/vibe-specdoc/src/unit_model.rs
  491      0  crates/vibe-specdoc/src/xml_blocks.rs
  249      0  crates/vibe-specdoc/src/xml_facts.rs
  435      0  crates/vibe-specdoc/src/xml_in_descent.rs
   59      0  crates/vibe-specdoc/src/xml_in_ids.rs
  248     11  crates/vibe-specdoc/src/xml_model_tests.rs
  508      0  crates/vibe-specdoc/src/xml_out.rs
  198      7  crates/vibe-specdoc/src/xml_out_tests.rs
  299     13  crates/vibe-specdoc/src/xml_relates_tests.rs
  334      0  crates/vibe-specdoc/src/xml_support.rs
```

#### Normative documents
3 files · 1010 physical lines · 0 test declarations.
```text
lines  tests  path
   31      0  vibevm/vibespecs/common/PROP-046-adoption-facts-registry.xml
  591      0  vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml
  388      0  vibevm/vibespecs/common/PROP-083-speckit-dialect.xml
```

**Inventory total: 310 distinct files, 74655 physical lines, 584 standalone `#[test]` declarations.** No test was run.
