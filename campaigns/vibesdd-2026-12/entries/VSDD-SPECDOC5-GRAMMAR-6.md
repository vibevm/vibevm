# VSDD-SPECDOC5-GRAMMAR-6

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Transformed slot currency rejects a specdoc/4 record and accepts the same slot after materialisation with specdoc/5.

**Write.** `crates/vibe-specdoc/src/lib.rs`, `crates/vibe-specdoc/src/xml_relates_tests.rs`, `crates/vibe-workspace/src/vibedeps/derived.rs`, `crates/vibe-workspace/src/vibedeps/derived/a3_tests.rs`, `crates/vibe-dialect/tests/corpus/openspec/2.2/*/expected/lowered/LOWERED.toml`, `crates/vibe-dialect/tests/corpus/speckit/1.4/*/expected/lowered/LOWERED.toml`, `vibevm/vibespecs/common/PROP-090-specdoc5-reversible-markdown.xml`, `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-workspace --lib specdoc5_recipe_currency`

**Depends on.** `VSDD-SPECDOC5-GRAMMAR-5`

**Read first.**
- `crates/vibe-specdoc/src/lib.rs`: CONVERTER_RECIPE.
- `crates/vibe-workspace/src/vibedeps/derived.rs`: format_is_current, read_derived_manifest, both on-disk formats.
- `crates/vibe-workspace/src/vibedeps/derived/a3_tests.rs`: source, install, slot and literal recipe assertions.
- `crates/vibe-workspace/src/vibedeps/derived/dialect.rs`: lowered_trees_are_current.
- `crates/vibe-dialect/src/tree.rs`: render_tree obtains converter identity from the library.
- `crates/vibe-specdoc/src/xml_relates_tests.rs`: a_document_without_the_model_is_unchanged.
- `vibevm/vibespecs/common/PROP-090-specdoc5-reversible-markdown.xml`: CONVERTER-RECIPE-SPECDOC5, OLD-MARKDOWN-RESPELLED.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-090#CONVERTER-RECIPE-SPECDOC5`, `spec://org.vibevm.core/vibevm/common/PROP-090#OLD-MARKDOWN-RESPELLED`, `spec://org.vibevm.core/vibevm/common/PROP-078#ABSENT-ATTRIBUTES-COMPATIBLE`. Status: promote the recipe on currency proof; OLD-MARKDOWN-RESPELLED and ABSENT-ATTRIBUTES-COMPATIBLE remain spec/done until GRAMMAR-3’s layout guard and the three complete old/new byte pairs plus install source-preservation checks below pass.

**Decisions already made.**
- Bump only when the actual grammar is complete. Authentic historical manifests, parse-only examples and stale fixtures can continue naming /4. No automatic rewrite of authored Markdown, no XML writer or package version bump. LOWERED-MANIFEST status waits for Markdown dialect slots.
- Budget ~110 changed lines. Baseline wc -l, in Write order: 207, 197, 569, 317, replacement-only corpus glob, replacement-only corpus glob, 66, 162. Keep Rust src files below 600 lines; scope new modules with specmark::scope!, mark public functions with #[spec(implements = fact URI)], add compiled doctests on public lib.rs items and public traits. No production unwrap/expect in gated crates. cargo fmt; clippy -D warnings; specmap.json regeneration is lead-only.

**Tests and steps.**
1. Set vibe_specdoc::CONVERTER_RECIPE to `specdoc/5`; update the recipe assertion in xml_relates_tests and three current-version assertions in a3_tests. For both specified corpus globs replace only the line below (first line old, second new). Leave XML, hashes, upstream and authored source bytes untouched.
```toml
converter_recipe = "specdoc/4"
converter_recipe = "specdoc/5"
```
2. For the path without .vibe-slot.toml in format_is_current add `manifest.converter_recipe == CONVERTER_RECIPE` to the existing transformed-format predicate. Keep record-first refusal, lowered-tree freshness, hash and overlay checks intact.
3. Add `specdoc5_recipe_currency` inside a3_tests::cases. With source(empty rows, flow), write `vibevm/vibespecs/common/R.md` containing `## R {#R}` and two final LF. Install Xml in an empty workspace, assert format_is_current and /5 record; replace /5 with /4 in the slot record while preserving everything else, assert stale, materialise anew and assert current again. For a second temp slot with no current record serialize read_derived_manifest of the fresh slot into DERIVED_MANIFEST_FILENAME, keep the overlay hash consistent, and assert /4 false then /5 true. Assert source R.md bytes before/after identical.
Extend that same named gate with three separately authored old Markdown files in the source specs root before install. For each, the complete old bytes are `## R {#R}` + two LF + point + two LF + `Body.` + two LF. Use exactly `<status stage="spec" state="done"/>`, `<status stage="impl" state="void" ref="#NEXT"/>`, and `<status stage="impl" state="work" comment="later"/>`. Pin expected new bytes independently: same heading + one LF + `@status:spec/done` or `@status:impl/void ref="#NEXT"`, respectively, then two LF + `Body.` + two LF; the third expected file is byte-identical to the complete old file, including its blank line. For each pair compare projection of the parsed authored bytes to the expected full file, reparse and compare pivots; after both installs read all three authored files from the original source root and compare against their exact old bytes. No autowrite or expected bytes derived from the writer.
4. Change only the named fact opening tags from `status="spec/done"` to `status="impl/done"`: `vibevm/vibespecs/common/PROP-090-specdoc5-reversible-markdown.xml`: CONVERTER-RECIPE-SPECDOC5, OLD-MARKDOWN-RESPELLED; `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml`: ABSENT-ATTRIBUTES-COMPATIBLE.

**Not in this entry.** Updating historical sample TOML or turning lowered XML documents into Markdown.

Entries that write `crates/vibe-specdoc/src/lib.rs`, `crates/vibe-specdoc/src/xml_relates_tests.rs`, `crates/vibe-workspace/src/vibedeps/derived.rs`, `crates/vibe-workspace/src/vibedeps/derived/a3_tests.rs`, `crates/vibe-dialect/tests/corpus/openspec/2.2/*/expected/lowered/LOWERED.toml`, `crates/vibe-dialect/tests/corpus/speckit/1.4/*/expected/lowered/LOWERED.toml`, `vibevm/vibespecs/common/PROP-090-specdoc5-reversible-markdown.xml`, `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml` run one after another.
