# SLOP-TELEMETRY-RATCHET-1

Planned at commit `04a7a88ee48c460d3547cbfea075ed0f06b4e653`. Locate items by symbol rather than line number.

**Outcome.** A read-only domain snapshot reports the seven spec smells and code and test proxies with their evidence and population.

**Write.** `crates/vibe-workflow/src/lib.rs`, `crates/vibe-workflow/src/slop/mod.rs`, `crates/vibe-workflow/src/slop/spec_smells.rs`, `crates/vibe-workflow/src/slop/code_signals.rs`, `crates/vibe-workflow/src/slop/test_signals.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-workflow --lib domain_snapshot_separates_zero_unknown_and_raw_hits`

**Depends on.** `WF-DIAGNOSE-CLI`, `AI-NATIVE-ACCEL`

**Read first.** `vibevm/vibespecs/common/PROP-095-antislop-distillation-and-upgrade.xml` — SLOP-OBSERVATIONAL-TELEMETRY; `crates/vibe-workflow/src/diagnose.rs` — selected consumer and domain observation; `crates/vibe-workflow/src/accelerator/ai_native.rs` — selected manifest and lock evidence seam. `crates/vibe-requirements/src/coverage.rs::CoverageRow`.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-OBSERVATIONAL-TELEMETRY`.

**Decisions already made.**
- Expose `slop::snapshot(root,domain,revision)` → schema-1 `SlopSnapshot`. Hold the selected consumer, exclude generated/install/package trees, measure the complete selected domain once. No model, command, writes or authority to delete. Sort aggregates by `(metric,scope,population,unit)` and hits by `(path,start_byte,subject)`.
- Serialize subject, subject_revision and source_sha256, `measurement`, `denominator`, `rate`, `reason`, and `hits:[{path,start_byte,end_byte,subject,identity,passage}]`. Half-open offsets in the original UTF-8 bytes; stable edge/test identities for non-text hits. Rate = numerator / denominator; null for absent or zero denominator. Missing, stale, invalid, inapplicable or truncated source → null measurement/rate and explicit reason, never a partial census.
- `accelerator::inspect(root)` supplies `Facility.subject_revision: Option<String>` and `source_sha256: Option<String>`. Join only selected locked coordinate + exact subject + independently bound revision and matching bytes; record a byte digest without asserting a revision. `discipline/health/latest.json` has no revision: retain its source reference, `None`/unknown. Never stamp requested HEAD. Preserve available health/danger_band_files/deviation_debt, conform, tripwire, fast-loop, codemod, tcg and brownfield refs; never invoke providers. `CoverageRow.observations` is not a distinguishing witness.

**Tests and steps.**
1. Enumerate authored units, functions, tests, mapped symbols and verifies edges before matching. In `domain_snapshot_separates_zero_unknown_and_raw_hits` use two unit payloads: `Call src/net.rs. Retry once. Retry once.` and `Retry once.` Count affected units once each for implementation-leakage (normative path/symbol), tautology-fluff (repeated clause in unit), norm-duplication (clause at distinct URIs), zombie-spec (no observed local incoming edge on complete map). Split sentences at terminators, not the dot inside a path; collapse ASCII whitespace; case sensitive. Expected 1/2, 1/2, 2/2, 0/2 when both are cited. `context-obesity`: one row per subject URI, UTF-8 payload bytes over one unit, respectively 40/1 and 11/1. `rubber-stamp-edge`: multi-target symbols/all mapped symbols = 1/2 for one two-target implementer and one single-target verifier. `hollow-verification`: verifies edges lacking independently checked distinguishing evidence/all verifies edges = 1/1 even after adding an ordinary passing run. Assert exact substrings and identities.
2. With three functions (`one`/`two` identical bodies, `pass` only forwards to `one`) count copies beyond the first in each byte-identical group / full population. Emit all participating hits: identical functions 1/3; `forwarding-functions` 1/3 (`all-functions`, `functions`). Same convention for `duplicate-test-bodies`: two identical mock tests, one ignored → 1/2 (`all-tests`, `tests`), ignored 1/2, mock-only 2/2. Classify mock-only only for at least one assertion and all observed assertions exclusively against recognized mocks. Unknown syntax → inapplicable, not dead. Assert complete empty inventory 0/0 and null rate; missing map has unknown counts, not zero.
3. Test same subject/different revision, unchanged report for changed subject, unversioned report, valid bound optional report and absent stack. Assert before/after tree equality, no judge/deletion fields and unchanged coverage states.

4. In the same test add a separate PROP-043 census using `progress-core` on the selected domain. Count (a) `unclassified` live facts missing `requires` / all live facts, (b) `*/void` facts carrying a `requires` attribute (even empty) / all void facts, and (c) live classified facts with a declared implementation or verification kind lacking its corresponding observed `implements` or `verifies` edge / all live classified facts declaring edge-backed kinds. Count a fact once per metric, retain its URI and missing kind(s); self-carried kinds need no code edge. Seed four live facts (unclassified, decision without edges, fully linked code, code missing its verifier) and two void facts (one with `requires`): assert 1/4, 1/2, 1/2 respectively. Removing the map makes (c) unknown, not zero; an empty population has no rate. These are observations, not new smell labels, failures or deletion authority.

**Size and gates.** Baseline existing Write files: none; other paths absent. Recount prerequisite-created modules. Budget (authored lines including tests, fixtures and fold scaffold): 310 implementation + 165 tests; hard limit 500 changed authored lines and 600 physical lines per Rust file. Only machine-sealed recordings excluded. Use exact spec URI(s) above for scope and implementation edges, doctests for public lib.rs items, spec-linked errors, no domain unwrap/expect; cargo fmt, clippy -D warnings and no new conform findings. Lead owns specmap regeneration.

**Not in this entry.** No direct baseline edits, sealed-package changes, legacy eval regeneration or unrelated commands.

Entries that write crates/vibe-workflow/src/lib.rs run one after another.
Entries that write crates/vibe-workflow/src/slop/mod.rs run one after another.
Entries that write crates/vibe-workflow/src/slop/spec_smells.rs run one after another.
Entries that write crates/vibe-workflow/src/slop/code_signals.rs run one after another.
Entries that write crates/vibe-workflow/src/slop/test_signals.rs run one after another.
