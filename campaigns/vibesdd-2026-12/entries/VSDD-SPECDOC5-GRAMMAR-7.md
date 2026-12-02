# VSDD-SPECDOC5-GRAMMAR-7

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** The legacy facts scan obtains rows and units exactly once from the native source tree before headings start emitting kind.

**Write.** `crates/vibe-facts/src/scan.rs`, `crates/vibe-facts/src/report.rs`, `crates/vibe-facts/src/scan_units_tests.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-facts --lib specdoc5_legacy_xml_once`

**Depends on.** `VSDD-SPECDOC5-GRAMMAR-1`

**Read first.**
- `crates/vibe-facts/src/scan.rs`: observe_with_policy (354–415), invalid and duplicate-address branches.
- `crates/vibe-facts/src/report.rs`: collect_section and kinded_section_rows.
- `crates/vibe-facts/src/scan_units_tests.rs`: DOC and the legacy test.
- `crates/vibe-facts/src/scan/declared.rs`: parse_native_document.
- `crates/vibe-specdoc/src/xml_in_ids.rs`: Parser::mint_heading.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-090#FACTS-SCAN-PARITY`, `spec://org.vibevm.core/vibevm/common/PROP-078#KINDED-SECTIONS-READ-XML-DIRECTLY`. Both stay spec/done here: READERS-1 owns native Markdown and cross-route acceptance.

**Decisions already made.** Native XML is authoritative, even for an ID or block that has no lossless Markdown spelling (Stage G decision in research/DECISIONS.md). No projection fallback. Baseline wc -l in Write order: 596, 160, 166. Budget ~95 changed lines; keep each src file below 600. Preserve the scan's witnesses, invalid-source diagnostics, provenance and duplicate-address guard across documents. No production unwrap/expect; keep existing specmarks, cargo fmt and clippy -D warnings. Lead alone regenerates specmap.json.

**Tests and steps.**
1. In `observe_with_policy` dispatch once over the already held UTF-8 bytes: native XML via `from_xml`, Markdown via `from_markdown`. Keep the path/line/message on parse errors. Call `authored_facts` and `collect_units` once on that same document. Remove the projected-text traversal, the XML-only append and its now-unused `kinded_section_rows` helper. Keep `kinded_row` in `collect_section`. Correct scan Rustdoc describing the projection-only route.
2. Add `specdoc5_legacy_xml_once` beside the legacy test in `scan_units_tests.rs`. Observe `DOC` in a legacy host; require Available, exactly one requirement row at `common/DOC#Idle` (full address from `address_prefix`), one Idle unit, child Kept as a unit only, and the Idle digest independently computed from `from_xml(DOC).sections[0]`. Repeat with `<p>## Fake {#Fake}</p>` as Idle's body: no Fake address in either collection and digest from the actual XML section. No Markdown emitter is an oracle. GRAMMAR-2 reruns this gate with attributed emission live.

**Not in this entry.** Changing declared reader dispatch, Markdown grammar, or promoting facts.

Entries that write `crates/vibe-facts/src/scan.rs`, `crates/vibe-facts/src/report.rs`, `crates/vibe-facts/src/scan_units_tests.rs` run one after another.
