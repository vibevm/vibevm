# VSDD-REVIEW-COVERAGE-S4-3

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Map provenance is clean only when the observed map and evaluation can be tied to the same unchanged local revision.

**Write.** `crates/vibe-trace/src/providers/coverage.rs`, `crates/vibe-trace/src/providers/provenance.rs`, `crates/vibe-trace/src/providers/provenance_tests.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-trace --lib coverage_provenance_rejects_dirty_untracked_and_midbuild_change`

**Depends on.** `VSDD-REVIEW-COVERAGE-S4-2`

**Read first.**
- `crates/vibe-trace/src/providers/coverage.rs`: single map builder
- `crates/vibe-requirements/src/coverage/provider.rs`: MapState, MapObservation
- `crates/vibe-trace/src/docscan.rs`: documentation contributes scan inputs too

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-EVIDENCE`, `spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-REPORT`. No promotion here.

**Decisions already made.**
- Consume the fallible observed_host_map from S4-2: retain map and actual ReadWitness together, bracket that one acquisition with immutable HEAD/status observations. No callback returning an unbound value. Include index, worktree, relevant untracked and ignored scanner inputs, configuration and source manifests in provenance. No write-capable Git commands; use GIT_OPTIONAL_LOCKS=0, no lazy fetch. Full OIDs only. Failure of map construction still refuses; inability to prove identity suppresses observations but does not discard an otherwise valid map.
- Baseline file lines: coverage.rs=new, provenance.rs=new, provenance_tests.rs=new. ≤500 changed lines, Rust src <600. specmark::scope! first; annotate implements/verifies with cited URIs; no production unwrap/expect; doctest pub lib.rs items and public traits; cargo fmt, clippy -D warnings; lead regenerates specmap.json.

**Tests and steps.**
1. Compare actual witnessed parser buffers, identities, directory membership and absence decisions to one captured commit tree and recheck relevant membership/identity at completion. Hash Git blobs with correct Git framing or compare held bytes directly; an ordinary SHA-256 of payload is not a Git blob OID. Before/after matches alone cannot label the map clean. Opaque page/policy inputs yield Unknown, never infer Clean from a pair of status observations. Include configuration/edition inputs and external roots: untracked or changed inputs mark dirty, unprovable external roots/identity or two different HEADs mark unknown. Fail closed on index flags hiding changes. Require clean status both sides, identical tracked content at captured HEAD, and stable collection (a changing input during read is not clean; do not claim a clean map from two empty status strings alone). Use no porcelain output as evidence of test execution. Return map_head if known, else None.
2. Add `coverage_provenance_rejects_dirty_untracked_and_midbuild_change` with the following fixture or assertion:
```
crates/checks/src/lib.rs
vibevm/vibespecs/common/SESSION.xml
specmap.toml
```
3. Test a clean committed map, tracked edit, staged edit, untracked scanned Rust file, ignored-but-scanned file, temporary non-Git directory and changed HEAD/source during the observed build. Inject a transient edit to an admitted Rust source: scanner parses changed bytes and produces a distinct edge; restore committed bytes before build returns, with identical outer HEAD/status witnesses. Require actual map edge from changed bytes and map_state != Clean, no eligible evidence. Also exercise a complete clean fixture and an explicitly incomplete opaque witness. Compare index bytes before/after query. Dirty cases never produce Clean; failed map builder returns Err even on clean tree. Keep provenance function and tests in child files to respect budget.

**Not in this entry.** Trusting timestamps alone, locking the working tree or updating the index.

Entries that write `crates/vibe-trace/src/providers/coverage.rs`, `crates/vibe-trace/src/providers/provenance.rs`, `crates/vibe-trace/src/providers/provenance_tests.rs` run one after another.
