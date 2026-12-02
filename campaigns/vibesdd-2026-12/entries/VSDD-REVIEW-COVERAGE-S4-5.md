# VSDD-REVIEW-COVERAGE-S4-5

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** The coverage report uses an uncapped live-requirement prefix or the exact fold union and labels evaluation, host map and evidence policy separately.

**Write.** `crates/vibe-requirements/src/coverage.rs`, `crates/vibe-requirements/src/coverage/query.rs`, `crates/vibe-requirements/src/coverage/query_tests.rs`, `crates/vibe-requirements/src/units/query.rs`, `crates/vibe-requirements/src/units/mod.rs`, `crates/vibe-requirements/src/change/evaluation.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-requirements --lib coverage_report_uses_complete_denominator_and_labels_replay`

**Depends on.** `VSDD-REVIEW-COVERAGE-S4-4`, `VSDD-REVIEW-DIFF-ENGINE-1`, `VSDD-REVIEW-REPLAY-3`, `VSDD-SPECDOC5-READERS`

**Read first.**
- `crates/vibe-requirements/src/coverage.rs`: row and evidence helpers
- `crates/vibe-requirements/src/coverage/provider.rs`: trait boundary
- `crates/vibe-requirements/src/units/query.rs`: units_query loads source outcomes before a capped page
- `crates/vibe-requirements/src/units/mod.rs`: reexports
- `crates/vibe-facts/src/units.rs`: AuthoredUnit, UnitSpace, tombstone
- `crates/vibe-requirements/src/change/evaluation.rs`: evaluate and HeldEvaluation
- `crates/vibe-requirements/src/change/fold/plan.rs`: plan projection

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-REPORT`, `spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-DENOMINATOR`, `spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-STATES`, `spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-IS-NOT-A-VERDICT`. No promotion here.

**Decisions already made.**
- Expose pub fn validate_query(q:&CoverageQuery)->Result<(),CoverageError>, used before any project access: exactly one nonempty selector, use one no-I/O coverage prefix validator, not UnitsQuery::try_new: accept spec:// and incomplete prefixes that can extend to a valid spec address (including group/package and trailing path separator); reject missing scheme, whitespace or control characters anywhere, doubled interior separators, repeated #, and impossible anchor syntax. Use spec/address.rs grammar for completed components, without requiring a complete document, change one nonempty portable name with at most one nonempty native/mount qualifier. Expose CoverageQuery { change:Option<String>,prefix:Option<String> }; pub fn coverage_query(selected:&SelectedWorkspace,q:&CoverageQuery,format:SpecFormat,evidence:&[EvidenceRecord],today:&str,provider:&dyn TraceCoverageProvider)->Result<CoverageReport,CoverageError>. CoverageReport order protocol,denominator,change,prefix,head,snapshot,rows. CoverageSnapshot order evaluation_ref,evaluation_oid,map_source,map_tree,map_head,map_state,evidence_policy. Optional strings serialize null, rows/edges/observations are arrays. Strings protocol=vibe-coverage-report/1,map_source=host_map,map_tree=working-tree. Provide pub fn coverage_for_evaluation(root:&Path,change:&str,affected:&[String],new:&[String],target:&EvaluationTarget,witness:&EvaluationWitness,provider:&dyn TraceCoverageProvider)->Result<CoverageReport,CoverageError> (no evidence, no second plan). pub fn render_text(report:&CoverageReport)->String. Pass the already resolved SpecFormat into the uncapped UnitsContext; CLI resolves as commands/units.rs does with UserConfig.install.spec_format and MCP resolves as tools/units_query.rs does using lifecycle_policy.spec_format_default; make no assumption that a unit is native XML. In coverage.rs publicly reexport the query types/functions, and provide pub fn snapshot_line(snapshot:&CoverageSnapshot)->String for both renderers.
- Baseline file lines: coverage.rs=new, query.rs=new, query_tests.rs=new, query.rs=281, mod.rs=25. Additional file lines: crates/vibe-requirements/src/change/evaluation.rs=new. ≤500 changed lines, Rust src <600. specmark::scope! first; annotate implements/verifies with cited URIs; no production unwrap/expect; doctest pub lib.rs items and public traits; cargo fmt, clippy -D warnings; lead regenerates specmap.json.

**Tests and steps.**
1. Extract shared pre-pagination source observation from units_query; implement uncapped expected_prefix over AuthoredUnit with validated prefix, space Baseline, Req, tombstone None, address starts_with prefix. Never use capped UnitsReport pages. For change route evaluate open selection once then union input.evaluation.{affected_addresses,new_addresses} in BTreeSet; prefix route never plans. Define EvaluationTarget and EvaluationWitness in neutral change/evaluation.rs. In its constructor capture revision/status before any selection/model/document acquisition; bind actual held input bytes and membership to the same revision, recheck after acquisition, never attest if inputs or selection cannot be proven. Use the same bracket around uncapped units collection. An uninstrumented denominator read yields no attestation, not a clean guess; do not set evaluation_oid to map_head merely because the latter is clean. Carry the resulting witness (including evaluation_oid:Option<String>) and target metadata on HeldEvaluation from change::evaluation::evaluate; implement a requirements-owned read-only evaluation witness, with no reference to vibe-trace for coverage_for_evaluation. Replay uses frozen target oid and original spelling; policy suppressed-replay takes precedence, else dirty→suppressed-dirty, unknown or mismatched/unprovable identities→suppressed-unknown, eligible only when proven clean and coherent. Set evaluation_oid=null on unproven working eval. Invoke provider once, use supplied validated evidence even when suppressed, join observed_rows. No dependency on change::review, even for selection: coverage and review call the neutral evaluator independently; review supplies only the held sets, target metadata and witness to the join. Test an evaluation read from different bytes with clean map HEAD: evaluation_oid null and no observation.
2. Add `coverage_report_uses_complete_denominator_and_labels_replay` with the following fixture or assertion:
```
coverage: denominator=prefix rows=257
evaluation_ref=working-tree evaluation_oid=- map_source=host_map map_tree=working-tree map_head=- map_state=unknown evidence_policy=suppressed-unknown
```
3. Generate #R000..#R256 plus a plain section, void req, scenario and change-space req; assert all and only 257 prefix rows with empty map and snapshot fields in specified order. For change include a pre-fold addition and retired expected address absent from map; no magic ready/done member. Freeze replay at host HEAD and assert suppressed-replay and both map/evaluation OIDs in labelled fields. Text prints the header, snapshot line above (use `-` for null) and one `<address> state=<coverage_state>` per row. Assert one provider call, effective Markdown format with manifest omitted, and no evidence-file read when omitted. Share invalid prefix examples `spec://org.fixture/a b`, `spec://org.fixture/a\u0001` (actual U+0001) and `spec://org.fixture//bad` across CLI and MCP before discovery; accept `spec://` and `spec://org.fixture/`.

**Not in this entry.** CLI/MCP argument parsing, storing results or a merge verdict.

Entries that write `crates/vibe-requirements/src/coverage.rs`, `crates/vibe-requirements/src/coverage/query.rs`, `crates/vibe-requirements/src/coverage/query_tests.rs`, `crates/vibe-requirements/src/units/query.rs`, `crates/vibe-requirements/src/units/mod.rs`, `crates/vibe-requirements/src/change/evaluation.rs` run one after another.
