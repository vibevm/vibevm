# VSDD-REVIEW-COVERAGE-S4-4

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Only validated passing evidence for a unique verifying code item on the eligible revision upgrades a coverage row.

**Write.** `crates/vibe-requirements/src/coverage.rs`, `crates/vibe-requirements/src/coverage/evidence.rs`, `crates/vibe-requirements/src/coverage/evidence_tests.rs`, `crates/vibe-requirements/Cargo.toml`, `Cargo.lock`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-requirements --lib coverage_evidence_requires_qualified_unique_clean_revision`

**Depends on.** `VSDD-REVIEW-COVERAGE-S4-1`, `VSDD-REVIEW-COVERAGE-S4-3`

**Read first.**
- `crates/vibe-requirements/src/coverage.rs`: rows, EvidenceRecord, CoverageRow
- `crates/vibe-requirements/src/coverage/provider.rs`: MapItem indices and map provenance
- `crates/vibe-requirements/Cargo.toml`: serde_json is dev-only at baseline
- `crates/vibe-safefs/src/component.rs`: split_relative
- `crates/vibe-safefs/src/file/source_read.rs`: shared-link source reader; not an MCP evidence reader

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-EVIDENCE`, `spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-STATES`. No promotion here.

**Decisions already made.**
- Promote `serde_json.workspace = true` to [dependencies] unless that exact line is already there, removing the redundant dev declaration; Cargo.lock only for real resolution changes. Expose a path-independent public parse_evidence(bytes:&[u8])->Result<Vec<EvidenceRecord>,CoverageError> shared by CLI and MCP. Transport opens its file once, before parsing; no path parameter in the join. Missing/malformed supplied evidence refuses; absence of flag = empty list. Require JSON array of records, five required strings, no unknown fields, full 40/64 lowercase hex OID, nonempty run_id/crate_name, nonempty fully qualified symbol with module/item separator, outcome exactly pass/fail. Never accept bare test name. S4-7 owns the MCP-only portable-path and single-link acquisition checks. S4-6 accepts ordinary local CLI paths including absolute and parent-relative.
- Baseline file lines: coverage.rs=new, evidence.rs=new, evidence_tests.rs=new, Cargo.toml=39, Cargo.lock=8596. ≤500 changed lines, Rust src <600. specmark::scope! first; annotate implements/verifies with cited URIs; no production unwrap/expect; doctest pub lib.rs items and public traits; cargo fmt, clippy -D warnings; lead regenerates specmap.json.

**Tests and steps.**
1. Introduce fn observed_rows(expected:&BTreeSet<String>,map:&MapObservation,evaluation_oid:Option<&str>,replay:bool,evidence:&[EvidenceRecord])->Vec<CoverageRow>. Start from rows(); eligibility requires !replay, clean map, Some(map_head)==Some(evaluation_oid), record.commit matches, exact (crate_name,symbol) occurs exactly once among all mapped code items, that item indexed by a verifies edge to this row and pass. Preserve evidence order and original fields, count each record once even with two matching edges. Do not count implementers or use a symbol-only match. Replay always suppresses even at HEAD.
2. Add `coverage_evidence_requires_qualified_unique_clean_revision` with the following fixture or assertion:
```
[{"commit":"1111111111111111111111111111111111111111","run_id":"r1","crate_name":"billing","symbol":"tests::charge","outcome":"pass"}]
```
3. Use identical symbol in billing and ledger at distinct files; positive maps to billing only. Duplicate billing key anywhere → ambiguous → no observation. Exercise wrong revision, wrong crate, fail, implements-only, dirty, unknown, replay==HEAD and absent map. Two eligible passes retain r2,r1 order. Null, wrong typed, bare symbol, short OID, duplicate/unknown fields and malformed bytes all refuse; missing or unreadable supplied files are acquisition errors in each transport, even when evidence would be suppressed. Never silently treat malformed evidence as suppressed.

**Not in this entry.** Test execution, external evidence import or assertions that a norm is correct.

Entries that write `crates/vibe-requirements/src/coverage.rs`, `crates/vibe-requirements/src/coverage/evidence.rs`, `crates/vibe-requirements/src/coverage/evidence_tests.rs`, `crates/vibe-requirements/Cargo.toml`, `Cargo.lock` run one after another.
