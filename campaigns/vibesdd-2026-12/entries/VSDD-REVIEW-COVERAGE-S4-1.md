# VSDD-REVIEW-COVERAGE-S4-1

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** One injected map snapshot gives one coverage row per expected address even when the map has no matching entry.

**Write.** `crates/vibe-requirements/src/lib.rs`, `crates/vibe-requirements/src/coverage.rs`, `crates/vibe-requirements/src/coverage/provider.rs`, `crates/vibe-requirements/src/coverage/row_tests.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-requirements --lib coverage_join_distinguishes_empty_map_from_provider_failure`

**Depends on.** `VSDD-REVIEW-DIFF-ENGINE-1`

**Read first.**
- `crates/vibe-requirements/src/lib.rs`: module exports
- `crates/vibe-requirements/src/change/fold/plan.rs`: affected_addresses and new_addresses
- `crates/vibe-trace/src/docscan.rs`: host_map owns Specmap
- `crates/vibe-trace/src/relations.rs`: existing inversion of relation provider

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-DENOMINATOR`, `spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-STATES`, `spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-REPORT`. No promotion here.

**Decisions already made.**
- In public coverage::provider define TraceCoverageProvider { fn snapshot(&self,root:&Path)->Result<MapObservation,CoverageError>; }. MapObservation { head:Option<String>,state:MapState,addresses:BTreeSet<String>,edges:Vec<MappedEdge>,items:Vec<MapItem> }; MapState::{Clean,Dirty,Unknown}; MapItem { crate_name:String,symbol:String,file:String,line:u32 }; MappedEdge { address:String,edge:CoverageEdge,item:Option<usize> }; item indexes distinguish identities, not user-supplied strings. CoverageEdge wire fields in order crate_name:String,symbol:String,file:String,line:u32,verb:String. Unresolved attribution retains the edge with empty crate_name and item=None; never eligible. CoverageError(String) is a typed thiserror with spec/fix context; expose constructor CoverageError::new(detail:impl Into<String>).
- Baseline file lines: lib.rs=106, coverage.rs=new, provider.rs=new, row_tests.rs=new. ≤500 changed lines, Rust src <600. specmark::scope! first; annotate implements/verifies with cited URIs; no production unwrap/expect; doctest pub lib.rs items and public traits; cargo fmt, clippy -D warnings; lead regenerates specmap.json.

**Tests and steps.**
1. Declare pub mod coverage in lib.rs; define EvidenceRecord {commit,run_id,crate_name,symbol,outcome:String}, CoverageRow {address:String,coverage_state:String,edges:Vec<CoverageEdge>,observations:Vec<EvidenceRecord>}. Derive serde::Serialize and Clone/Debug/PartialEq/Eq on wire DTOs. Implement pub fn rows(expected:&BTreeSet<String>, map:&MapObservation)->Vec<CoverageRow> for no evidence: in map order select verifies/implements only; absent address returns target-missing-from-map, present without verifies → present-no-verifies-edge, present with verifies → edge-present-run-not-observed. No synthetic observations. Provide `observe(root:&Path,provider:&dyn TraceCoverageProvider,expected:&BTreeSet<String>)->Result<Vec<CoverageRow>,CoverageError>` invoking snapshot exactly once; a provider Err propagates, not an empty map.
2. Add `coverage_join_distinguishes_empty_map_from_provider_failure` with the following fixture or assertion:
```
expected: A B C
map addresses: B C
map edges: B implements crate_b::install; C verifies crate_c::check
```
3. Use full addresses spec://org.fixture/alpha/d#A through #C. Inject counting fake, assert one call and exact sorted three states, implements retained, observations empty. Empty valid map → all three missing; failing fake → error and no rows. Compile a public trait doctest with a fake provider. Do not introduce any reverse Cargo dependency.

**Not in this entry.** Git cleanliness, evidence parsing or a CLI.

Entries that write `crates/vibe-requirements/src/lib.rs`, `crates/vibe-requirements/src/coverage.rs`, `crates/vibe-requirements/src/coverage/provider.rs`, `crates/vibe-requirements/src/coverage/row_tests.rs` run one after another.
