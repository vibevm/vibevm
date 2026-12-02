# VSDD-REVIEW-COVERAGE-S4-2

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** The trace adapter projects one in-memory host map with file-qualified code-item identities and never consults a persisted map.

**Write.** `crates/vibe-trace/src/lib.rs`, `crates/vibe-trace/src/providers.rs`, `crates/vibe-trace/src/providers/coverage.rs`, `crates/vibe-trace/src/providers/coverage_tests.rs`, `crates/vibe-trace/src/docscan.rs`, `crates/vibe-trace/src/docscan/observed.rs`, `crates/vibe-doc/src/pages.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-trace --lib coverage_adapter_reads_live_xml_and_markdown_not_persisted_map`

**Depends on.** `VSDD-REVIEW-COVERAGE-S4-1`, `VSDD-REVIEW-COVERAGE-S4-8`

**Read first.**
- `crates/vibe-requirements/src/coverage/provider.rs`: TraceCoverageProvider and DTOs
- `crates/vibe-trace/src/docscan.rs`: host_map(root,&Config) returns Specmap not Result
- `crates/vibe-trace/src/lib.rs`: explain_fresh
- `crates/vibe-trace/src/relations_host_tests.rs`: local host config, crate and annotated source fixtures
- `crates/vibe-trace/src/select.rs`: specUnits, codeItems, edges
- `crates/vibe-trace/Cargo.toml`: requirements already a production dependency

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-DENOMINATOR`, `spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-EVIDENCE`. No promotion here.

**Decisions already made.**
- Public unit struct HostTraceCoverage in vibe_trace::providers; pub mod providers in lib.rs exactly once, preserve inspector sibling HostCodePositions and module declarations. Impl trait in providers.rs delegating to child coverage. Config::load error → CoverageError, absent config uses default as explain_fresh. Refuse unreadable roots or incomplete scan; never interpret build/read failure as a successful empty map. Initialize provenance conservatively Unknown/None until the next entry.
- Baseline file lines: lib.rs=294, providers.rs=new, coverage.rs=new, coverage_tests.rs=new, docscan.rs=270, docscan/observed.rs=new, pages.rs=245. ≤500 changed lines, Rust src <600. specmark::scope! first; annotate implements/verifies with cited URIs; no production unwrap/expect; doctest pub lib.rs items and public traits; cargo fmt, clippy -D warnings; lead regenerates specmap.json.

**Tests and steps.**
1. Expose a fallible docscan::observed_host_map(root) -> Result<(Specmap,ReadWitness),ReadFailure>. Enclose config load/default and the single actual host_map build inside S4-8’s observed scope. Thread its collector into doc_packages/doc_coordinate; record directory membership, propagate walk and admitted manifest-read failures instead of flatten/ok, distinguish legitimately absent package roots/manifests. Make pages::walk_package distinguish NotFound from inaccessible root even before enumeration. For selected doc packages use the actual fallible page scanner, classify doc-pages-unreadable as failure. Any successful opaque page/policy reads not witnessed at consumption explicitly make provenance incomplete; never certify them via a separate walk. Share this same build result with S4-3. Take specUnits.uri for presence; copy all codeItems keeping crateName, symbol, file, line; walk edges in original order, keep only Implements and Verifies. Resolve source identity by exact symbol and normalized file, matching unique declaring item (annotation line can precede item; do not require equal lines). Missing or multiple candidates have no eligible item; preserve edge and never infer identity from basename. Use the actual code item’s crate on unique binding. Treat unreadable admitted scanner inputs and build/read-failure warnings as failure, not all semantic warnings; dangling edges are not a map-read failure. No reads of specmap.json or invocation of specmap CLI.
2. Add `coverage_adapter_reads_live_xml_and_markdown_not_persisted_map` with the following fixture or assertion:
```
namespace = "org.example/demo"
scan_roots = ["crates/*"]
spec_roots = ["vibevm/vibespecs"]
```
3. Use sibling host fixture configuration, a crate with verifies and implements marks, and bogus specmap.json containing no such units. Assert maps on XML and equivalent specdoc/5 Markdown expose same URI/kinds of edges; assert source crate/symbol/file/line are real map values. Inject a read failure on an admitted package manifest and on an engine-admitted file, including after a first valid row; require query failure with path and no partial map. An invalid specmap.toml refuses; existing configured empty source directories give an empty successful map. In synthetic map include two same-named code items at distinct files and a third ambiguous duplicate: only exact unique file+symbol binds item.

**Not in this entry.** Clean revision attestation or historical map generation.

Entries that write `crates/vibe-trace/src/lib.rs`, `crates/vibe-trace/src/providers.rs`, `crates/vibe-trace/src/providers/coverage.rs`, `crates/vibe-trace/src/providers/coverage_tests.rs`, `crates/vibe-trace/src/docscan.rs`, `crates/vibe-trace/src/docscan/observed.rs`, `crates/vibe-doc/src/pages.rs` run one after another.
