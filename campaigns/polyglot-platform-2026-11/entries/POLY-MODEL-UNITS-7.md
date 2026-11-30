# POLY-MODEL-UNITS-7

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe_requirements::units::units_query` answers a `vibe-units-report/1` document over the same sources as the requirements query: every unit that has a kind, sorted by address, with kind, key, label, parent, space, digest, source, `origin: null` and relations whose state is `resolved` or `missing`, filtered by address prefix, kind, space and key, cut at the limit with `truncated`, the units of an installed package read through its installed binding, one `source-unavailable` warning per source that is not available, and an observation whose `source_digest` equals the requirements query's.

**Write.** `crates/vibe-requirements/src/units/mod.rs`, `crates/vibe-requirements/src/units/query.rs`, `crates/vibe-requirements/src/units/query/tests.rs` (new), `crates/vibe-requirements/src/digest.rs`, `crates/vibe-requirements/src/sources.rs`, `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-requirements --lib units::query::tests::`

**Depends on.** POLY-MODEL-UNITS-2, POLY-MODEL-UNITS-3, POLY-DIALECT-CRATE

**Read first.**
- `crates/vibe-requirements/src/query.rs`: `query` (discovery, registry snapshot, `sources::enumerate`, `sources::observe`, `sources::orphan_or_unavailable`, `scope_digest`, recipe 3), `QueryContext`
- `crates/vibe-requirements/src/sources.rs`: `SourceOutcome`, `observe`, `orphan_or_unavailable` (all six `SourceOutcome { .. }` literals), `REASON_NO_SLOT`
- `crates/vibe-requirements/src/digest.rs`: `field`, `presence`, `count`, `seed`, `finish`, `scope_digest`, `kind_spelling`, `source_state_spelling`, recipe 3 `observation_id`
- `crates/vibe-requirements/src/units/query.rs`: `UnitsQuery`, `UnitsQueryError` (POLY-MODEL-UNITS-3)
- `crates/vibe-requirements/src/units/report.rs`: the seven report types (POLY-MODEL-UNITS-3)
- `crates/vibe-requirements/src/tests_installed_sources.rs`: `installed_fixture` (how a declared package slot is materialised, locked and read through its installed binding; it also shows the helpers `project` and `write_lock` of `crate::tests_query`)
- `crates/vibe-facts/src/units.rs`: `AuthoredUnit`, `UnitSpace` (POLY-MODEL-UNITS-1); POLY-MODEL-UNITS-2 gave `AuthoredSourceObservation::Available` its `units` field
- `crates/vibe-dialect/src/diagnostic.rs`: `Diagnostic`, `Severity`, `SOURCE_UNAVAILABLE` (the file exists once capability POLY-DIALECT-CRATE is done)

**Spec.** spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-REPORT, #UNITS-REPORT-UNIT-MEMBERS, #UNITS-SOURCES, #NO-VERDICT-FIELDS, #UNIT-LABEL, and in part #UNITS-REPORT-ROOT-MEMBERS and #UNITS-REPORT-RELATION-STATE (all under spec://org.vibevm.core/vibevm/common/PROP-078). Status: UNITS-REPORT, UNITS-REPORT-UNIT-MEMBERS, UNITS-SOURCES, NO-VERDICT-FIELDS and UNIT-LABEL (stored and written back since POLY-MODEL-ATTRS-1, shown by this report) become impl/done in this entry. UNITS-REPORT-ROOT-MEMBERS (lowering diagnostics of dialect sources), UNITS-REPORT-ORIGIN (dialect origins) and UNITS-REPORT-RELATION-STATE (`void` with `heir`) stay `spec/done`: in this milestone a relation's `state` is only `resolved` or `missing`, and `void` arrives with POLY-LINK.

**Decisions already made.**
- `pub struct UnitsContext { pub selected_root: PathBuf, pub observed_at: crate::Timestamp, pub materialized_format: Option<vibe_core::manifest::SpecFormat> }` deriving `Debug, Clone` (no lifecycle run id: the units report has no member for it), in `units/query.rs`. Also in `query.rs`: `impl UnitsQuery { pub(crate) fn echo(&self) -> UnitsQueryEcho { .. } fn admits(&self, entry: &UnitEntry, kind: UnitKind, space: UnitSpace) -> bool { .. } }`, `echo` giving kind and space in their wire spellings.
- `pub fn units_query(query: &UnitsQuery, context: &UnitsContext) -> Result<UnitsReport, UnitsQueryError>` does, in order: `vibe_workspace::Workspace::discover_selected(&context.selected_root)` (error → `QueryError::Workspace { source }`); `vibe_facts::Registry::load_with_witnesses(&selected.selected_root)` (error → `QueryError::Registry { source }`); `sources::enumerate`; for every coordinate `sources::observe(coord, &workspace_root, &coords, context.materialized_format)` when it has a root, otherwise `sources::orphan_or_unavailable` — with NO prefix pruning, so relations to other packages can resolve and `source_digest` covers the whole scope. Known addresses are the fact addresses and the unit addresses (all units, with or without a kind) of every `available` outcome. Every unit with a kind of every available outcome becomes a `UnitEntry` (`kind`/`space` in wire spelling, `source.kind` from `digest::kind_spelling`, `source.package` the outcome's package, `origin: None`, relations in stored order with `state` `"resolved"` when the target is a known address (exact string) and `"missing"` otherwise, `heir: None`); the filters (prefix `starts_with`, kind, space, key equal) are joined with AND; the result is sorted by address; `truncated` is `count > limit`, then the list is cut to `limit`. Every outcome whose state is not `available` (host or package) adds one diagnostic `vibe_dialect::Diagnostic { severity: vibe_dialect::Severity::Warning, code: vibe_dialect::diagnostic::SOURCE_UNAVAILABLE, message, file: None, start_line: None, end_line: None, address: None, fix: None }`, in the order of the outcomes, with `message = format!("source `{package}` is {state}{reason}; it contributes no units")`, where `state` is `digest::source_state_spelling` and `reason` is `format!(" ({code})")` for a `reason_code` or empty. `source_digest = scope_digest(selected, sources with a digest, registry witnesses)` exactly as the requirements query computes it. `observation_id` is recipe 4 below, computed on the assembled report while `observation_id` is still empty. `units_query` carries `#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-SOURCES")]`.
- Recipe 4 in `digest.rs`, domain `b"vibe-units-observation-id\0epoch=1\0"`, function `pub(crate) fn units_observation_id(report: &crate::units::UnitsReport) -> String`, with a helper `fn optional(hasher: &mut Sha256, member: &[u8], value: Option<&str>)` that frames `presence(hasher, member, value.is_some())` and then, when present, `field(hasher, member, value.as_bytes())`. Framing order, plain `field` unless `optional` is named: `protocol`; `source_digest`; the query's `address_prefix`, `kind`, `space` and `key`, each `optional`, then `limit` in decimal; `count("unit_count")`, then per unit `address`, `kind`, then `key`, `label` and `parent`, each `optional`, then `space`, `digest`, `source.kind`, `source.package`, `presence("origin")` and, when present, `origin.dialect`, `origin.edition`, `origin.file`, `origin.start_line`, `origin.end_line` (numbers in decimal), then `count("relation_count")` and per relation `verb`, `target`, `state`, then `heir` `optional`; `count("diagnostic_count")` and per diagnostic `severity` (its `as_str()`), `code`, `message`, then the five members `file`, `start_line`, `end_line`, `address` and `fix`, each `optional` (numbers in decimal); last `field("truncated", "true"|"false")`. `observed_at` and `observation_id` are not framed. `source_state_spelling` becomes `pub(crate)`.
- `SourceOutcome` gains `pub units: Vec<AuthoredUnit>`: the `Available` arm of `sources::observe` binds `units` from the observation; the five other literals set `units: Vec::new()`. The requirements query ignores it.
- `units/mod.rs`: the `pub use query::{..};` line becomes `pub use query::{UNITS_LIMIT_MAX, UNITS_LIMIT_MIN, UnitsContext, UnitsQuery, UnitsQueryError, units_query};`. `units/query.rs` ends with `#[cfg(test)] mod tests;` (file `units/query/tests.rs`, so the tests are `units::query::tests::*` and the check does not match the grammar tests of POLY-MODEL-UNITS-3 in `units::tests`).
- Gates: vibe-requirements is gated: no `unwrap` or `expect` in production code; no new item in lib.rs, no trait, so no doctest is required. File budget: digest.rs 418 lines (adds about 80), sources.rs 406 (adds about 8), `units/query.rs` about 150 after POLY-MODEL-UNITS-3 (adds about 150); all stay under 600. `cargo clippy -p vibe-requirements --all-targets -- -D warnings` must pass. `specmap.json` is regenerated by the lead.
- One diagnostic envelope (PROP-081 #DIAGNOSTIC-ENVELOPE): the report holds `vibe_dialect::Diagnostic`, and `code` is the constant `SOURCE_UNAVAILABLE`, never a string built here. `crates/vibe-requirements/Cargo.toml` already has `vibe-dialect.workspace = true` since POLY-MODEL-UNITS-3. `RelationVerb::as_str` and `UnitKind::as_str` give the wire spellings of a relation verb and a kind.

**Tests and steps.**
1. `sources.rs` (`SourceOutcome.units`) and `digest.rs` (`optional`, recipe 4, `pub(crate) fn source_state_spelling`) as decided.
2. `units/query.rs`: `UnitsContext`, `echo`, `admits` and `units_query` as decided, and the `#[cfg(test)] mod tests;` line; extend the `pub use query::{..};` line of `units/mod.rs`.
3. `units/query/tests.rs` (header `//! The units query over the requirements query's sources (PROP-078 §8).`, then `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-SOURCES");`) with `crate::tests_query::{project, write_lock}`, a local `write(root, rel, body)` that writes below `vibe_core::layout::current_specs_root()`, `fn address(document: &str, id: &str) -> String` = `vibe_facts::address_prefix("org.example/demo", &vibe_core::machine_json_path(&vibe_core::layout::current_specs_root().join(document))).unwrap() + id`, a helper `fn context(root: &std::path::Path, format: Option<vibe_core::manifest::SpecFormat>) -> UnitsContext` at `observed_at` `"2026-01-01T00:00:00Z"`, and the fixture `project("# Rules\n\n@fact:A a.\n")` plus `common/SESSION.xml` = `SESSION`, `common/POLICY.md` = `# Policy\n\n@fact:LIMIT Fifteen minutes. @status:spec/done\n`, and `changes/chg-0123456789abcdef0123456789abcdef/payload/op-1.xml` = `OPENED`:
   ```rust
   const SESSION: &str = concat!(
       "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
       "  <title id=\"session\">Session</title>\n",
       "  <Idle title=\"Idle\" kind=\"req\" key=\"Idle timeout\" label=\"openspec:requirement\">\n",
       "    <relates verb=\"refines\" ref=\"spec://org.example/demo/common/POLICY#LIMIT\"/>\n",
       "    <relates verb=\"references\" ref=\"spec://org.example/demo/common/POLICY#Gone\"/>\n",
       "    <p>The system SHALL end an idle session.</p>\n",
       "    <Kept title=\"Kept\" kind=\"scenario\" key=\"Active session is kept\">\n",
       "      <p>WHEN a request arrives THEN the session stays open.</p>\n",
       "    </Kept>\n",
       "  </Idle>\n",
       "  <Least title=\"Least\" kind=\"principle\">\n",
       "    <relates verb=\"refines\" ref=\"spec://org.example/demo/common/SESSION#Notes\"/>\n",
       "    <p>Grant only what a task needs.</p>\n",
       "  </Least>\n",
       "  <Notes title=\"Notes\">\n",
       "    <p>Plain notes.</p>\n",
       "  </Notes>\n",
       "</spec>\n",
   );

   const OPENED: &str = concat!(
       "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
       "  <Opened title=\"Opened\" kind=\"req\">\n",
       "    <p>The system SHALL keep a session open.</p>\n",
       "  </Opened>\n",
       "</spec>\n",
   );

   const PACKAGE_POLICY: &str = concat!(
       "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
       "  <Limit title=\"Limit\" kind=\"req\" key=\"Idle limit\">\n",
       "    <p>Sessions end after fifteen idle minutes.</p>\n",
       "  </Limit>\n",
       "</spec>\n",
   );
   ```
   and a helper `installed_units_fixture() -> tempfile::TempDir` that mirrors `installed_fixture` of `tests_installed_sources.rs`: `project("# Rules\n\n@fact:A a.\n")`; a source tempdir holding `PACKAGE_POLICY` at `vibe_core::layout::current_specs_root().join("rules/POLICY.payload")` and `vibe.toml` = `format!("[package]\nkind='feat'\ngroup='org.example'\nname='pkg'\nversion='1.0.0'\n[[package.sources]]\nfile='{}'\nmedia='application/xml'\ninterpretation='vibe-spec'\nrole='spec'\nloading='explicit'\n", vibe_core::machine_json_path(&relative))`; `vibe_workspace::vibedeps::materialise_with_spec_format(root, &Group::parse("org.example").unwrap(), "pkg", &"1.0.0".parse().unwrap(), source, CopyMode::Copy, SpecFormat::Xml, &ContentHash::from_validated(format!("sha256:{}", "a".repeat(64))))`; then `write_lock(root, false)`. The `.payload` file is a declared `vibe-spec` source that only the installed binding reads (the legacy walk sees `.md`/`.xml` only), so its unit proves the installed route of POLY-MODEL-UNITS-2.
4. Tests (`units_query(&query, &context(root, None))` unless said otherwise):
   - `the_report_lists_kinded_units_sorted_by_address`: default query; `protocol == "vibe-units-report/1"`; unit addresses are exactly `[address("changes/chg-0123456789abcdef0123456789abcdef/payload/op-1.xml", "Opened"), address("common/SESSION.xml", "Idle"), address("common/SESSION.xml", "Kept"), address("common/SESSION.xml", "Least")]` (no `Notes`, no Markdown unit); `Idle` has kind `req`, key `Some("Idle timeout")`, label `Some("openspec:requirement")`, parent `None`, space `baseline`, a 71-character `sha256:` digest, source `{ kind: "host", package: "org.example/demo" }`, origin `None`, and relations, in this order, `{ verb: "refines", target: "spec://org.example/demo/common/POLICY#LIMIT", state: "resolved" }` and `{ verb: "references", target: "spec://org.example/demo/common/POLICY#Gone", state: "missing" }`, both with `heir: None`; `Kept` has kind `scenario` and parent `Some(Idle's address)`; `Least` has one relation to `spec://org.example/demo/common/SESSION#Notes` with state `resolved`; `Opened` has space `change`; `diagnostics` is empty; `truncated` is false; the query echo is all `None` with limit 100.
   - `filters_join_with_and`: kind `req` gives `[Opened, Idle]`; kind `req` with space `baseline` gives `[Idle]` and echoes `kind: Some("req")`, `space: Some("baseline")`; key `Active session is kept` gives `[Kept]`; prefix `spec://org.example/demo/common/` gives `[Idle, Kept, Least]`.
   - `the_limit_cuts_in_address_order_and_says_so`: limit 2 gives `[Opened, Idle]` and `truncated == true`.
   - `an_unavailable_package_gets_a_source_unavailable_diagnostic`: the fixture plus `write_lock(root, false)` gives the same four units and exactly one diagnostic equal to `vibe_dialect::Diagnostic { severity: vibe_dialect::Severity::Warning, code: vibe_dialect::diagnostic::SOURCE_UNAVAILABLE, message: "source `org.example/pkg` is unavailable (no-materialised-slot); it contributes no units".to_string(), file: None, start_line: None, end_line: None, address: None, fix: None }`.
   - `an_installed_package_contributes_its_units`: `installed_units_fixture()` with `context(root, Some(SpecFormat::Xml))` and the default query gives exactly one unit: address `spec://org.example/pkg/rules/POLICY.payload#Limit`, kind `req`, key `Some("Idle limit")`, space `baseline`, source `{ kind: "package", package: "org.example/pkg" }`; `diagnostics` is empty.
   - `the_observation_is_reproducible_and_shares_the_scope_digest`: two runs give equal reports; a run with `observed_at` `2026-06-01T00:00:00Z` has the same `observation_id`; a run with kind `req` has a different `observation_id`; `source_digest` equals `crate::query(&RequirementsQuery::default(), &QueryContext { selected_root, observed_at, lifecycle_run_id: None, materialized_format: None }, None).unwrap().observation.source_digest`.
5. In `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml` change `status="spec/done"` to `status="impl/done"` in exactly `<UNITS-REPORT fact="true" status="spec/done">`, `<UNITS-REPORT-UNIT-MEMBERS fact="true" status="spec/done">`, `<UNITS-SOURCES fact="true" status="spec/done">`, `<NO-VERDICT-FIELDS fact="true" status="spec/done">` and `<UNIT-LABEL fact="true" status="spec/done">`.
6. Run the check, then `cargo test -p vibe-requirements` (the requirements query tests and the grammar tests of POLY-MODEL-UNITS-3 pass unchanged), `cargo fmt -p vibe-requirements` and `cargo clippy -p vibe-requirements --all-targets -- -D warnings`.

**Not in this entry.** The text form (POLY-MODEL-UNITS-4), the command and the MCP tool, the `void` state and `heir` (POLY-LINK), dialect origins and lowering diagnostics, resolving a relation target through address canonicalisation, registering the document as a format, and any change to the requirements report.

Entries that write `crates/vibe-requirements/src/units/mod.rs`, `crates/vibe-requirements/src/units/query.rs`, `crates/vibe-requirements/src/sources.rs` or `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml` run one after another.
