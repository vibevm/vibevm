# VSDD-FOUNDATION-CHANGE-OP-6

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** The shared native operation reader retains the admitted physical source for each logical target or parent, including numbered XML and Markdown aliases.

**Write.** `crates/vibe-requirements/src/change/model/documents.rs`, `crates/vibe-cli/tests/foundation_numbered_change.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test foundation_numbered_change foundation_numbered_observation`

**Depends on.** `VSDD-FOUNDATION-SPEC-NEW-3`, `VSDD-FOUNDATION-CHANGE-OP-1`

**Read first.**
- `crates/vibe-requirements/src/change/model/documents.rs`: read_documents currently probes two paths made from the logical name; CurrentDocument stores path, form and retained bytes.
- `crates/vibe-spec/src/source_policy/host.rs`: capture_cited_native, candidates and CitedNativeSource; `crates/vibe-spec/src/resolver/lookup.rs`: canonical_doc_path. SPEC-NEW-1 target admission defines editable native candidates, not a CLI dependency for requirements.
- `crates/vibe-requirements/src/change/freshness.rs` and `crates/vibe-requirements/src/change/model.rs`: plan_pins, live_unit and is_taken; `crates/vibe-cli/tests/cli_change_pin.rs`: native pin fixture.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-080#PIN-COMMAND`, `spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-REPLACE`. No status change.

**Decisions already made.**
- Baseline file lines (0 = new): crates/vibe-requirements/src/change/model/documents.rs (203), crates/vibe-cli/tests/foundation_numbered_change.rs (0). Under 500 changed lines, each src file under 600. Use specmark::scope!, spec implementation/test markers, compiled public examples, no production unwrap/expect; cargo fmt and clippy -D warnings. Lead regenerates specmap.json.

**Tests and steps.**
1. Keep targets and parents deduplicated by logical document key. For explicit sources resolve the coordinate and canonical key through the declared native selector and use the returned relative path, form and held bytes. Respect explicit-empty, ambiguity and materialization refusals; never fall back to guessing a filename. For legacy inspect the trusted specs parent via held no-follow enumeration, compare canonical_doc_path, admit just XML/Markdown, and read the one physical candidate. Only genuine absence is a missing observation; links, read failures, ambiguity, changed membership or invalid bytes are errors. Preserve existing dialect mount handling. Store actual path/bytes in CurrentDocument under the logical key; all callers, not just op, get the same mapping.
2. In separate UserScratch projects create numbered XML and Markdown via the real spec new command below. Seed a native delta with an unpinned live-target operation and verify native pin and check use the digest of the parsed physical section, not a missing-target warning. Modify the physical file then refresh; expect its new digest. Exercise explicit file selection and legacy, a genuinely absent logical document, and ambiguous numbered aliases (refusal, no write).
```text
spec new common/PROP-021-pay.md --title Payments --id PAY --kind design
spec://local.demo/demo/common/PROP-021#PAY
```

**Not in this entry.** A second resolver for pin or op, materialization edits, or changing operation authoring.

Entries that write `crates/vibe-requirements/src/change/model/documents.rs`, `crates/vibe-cli/tests/foundation_numbered_change.rs` run one after another.
