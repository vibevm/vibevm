# VSDD-INSPECTORS-S2-TREE-3

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Tree JSON defaults to the unchanged v1 schema and emits the enriched closed schema only for version 2.

**Write.** `crates/vibe-cli/resources/package-tree.schema.v2.json`, `crates/vibe-cli/src/cli/inspect.rs`, `crates/vibe-cli/src/commands/tree/mod.rs`, `crates/vibe-workspace/src/tree/v2.rs`, `crates/vibe-cli/tests/tree_fixture.rs`, `vibevm/vibespecs/common/PROP-089-system-inspectors-and-facade.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test tree_fixture schema_version_selects_tree_wire`

**Depends on.** `VSDD-INSPECTORS-S2-TREE-2`, `VSDD-FOUNDATION-PREP`

**Read first.**
- `crates/vibe-cli/resources/package-tree.schema.v1.json`: closed boot, staticContribution, schema_version and $id.
- `crates/vibe-cli/src/commands/tree/mod.rs`: run uses build_tree_bound, annotate_derived, CLI envelope.
- `crates/vibe-cli/src/cli/inspect.rs`: TreeArgs.
- `crates/vibe-cli/tests/tree_fixture.rs`: write_fixture.
- `crates/vibe-cli/tests/tree_json.rs`: jsonschema validator and envelope keys.
- `crates/vibe-workspace/src/tree/v2.rs`: enrich_boot.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-089#TREE-SEGMENT-HASHES`, `spec://org.vibevm.core/vibevm/common/PROP-089#TREE-RENAMED-ANCHORS`, `spec://org.vibevm.core/vibevm/common/PROP-089#TREE-SCHEMA-STAYS-V1`. Status: `TREE-SEGMENT-HASHES`, `TREE-RENAMED-ANCHORS`, `TREE-SCHEMA-STAYS-V1` become impl/done in this entry.

**Decisions already made.**
- The frozen v1 schema SHA256 is d5a5cf197e51db5a5fcc0e635a327ca7b16cadb3800fa63662fef1ba1b7247fa. No v1 field, envelope, or schema file edit. Supported flag values are 1 and 2, default 1; version 2 is a JSON-only selector.
- Baseline wc -l in Write order: new, 182, 343, new, 343, 47. Limit diff to 500 changed lines; every authored src file below 600. No production unwrap/expect, new files specmark::scope! at the first cited fact, public functions #[spec(implements = URI)], public lib.rs items and traits compiled doctests. cargo fmt; clippy -D warnings; lead alone regenerates specmap.json.

**Tests and steps.**
1. Create v2 from v1 with $id ending /v2.json, schema_version.const=2, required closed boot.renamed_anchors array of closed rows with old_uri/heir_uri/document strings, and required content_sha256/hash12 in staticContribution, lowercase hex regex ^[0-9a-f]{64}$ and ^[0-9a-f]{12}$. Keep all inherited keys/constraints.
2. Add schema_version:u8 with clap long, default_value_t=1 and range(1..=2). As the first action in tree::run, before loading settings or resolving a project/picker, reject explicit v2 without JSON or with --layers (including --json --layers). In v2 only call enrich_boot; serialize with `pub fn json_v2(tree:&PackageTree)->anyhow::Result<serde_json::Value>`: start from v1 value, update schema_version, add boot rows and augment contribution objects by matching original order, never emit internal byte range. Flatten into existing CLI envelope. v1 branch stays unchanged.
3. In `schema_version_selects_tree_wire` use this fixture:
~~~~text
tree --json
tree --json --schema-version 1
tree --json --schema-version 2
~~~~
UserScratch plus write_fixture: set `[project] group = "org.acme"` in this test’s manifest only (keep name tree-fixture); add baseline D.xml with void Old ref=#New. Run each argv against same root; strip only ok/command/invoked_by/unattended. Validate all three with jsonschema::validator_for; compare default and v1 documents (ignore generated_at only when volatile), assert the v2 row exactly: old_uri=spec://org.acme/tree-fixture/D#Old, heir_uri=spec://org.acme/tree-fixture/D#New, document=spec://org.acme/tree-fixture/D and recompute hashes from exact fixture bytes. Reject version 3. From an unresolvable cwd, exercise `tree --schema-version 2` and `tree --layers --json --schema-version 2`; require the incompatible-flags diagnostic, no picker/project lookup and byte-identical scratch settings (including absent files). Run the named Check.
4. In PROP-089 replace only `status="spec/done"` with `status="impl/done"` on the opening tags `TREE-SEGMENT-HASHES`, `TREE-RENAMED-ANCHORS`, `TREE-SCHEMA-STAYS-V1`.

**Not in this entry.** Changing the v1 file, text/TUI layout or v1 scan costs.

Entries that write `crates/vibe-cli/src/cli/inspect.rs`, `crates/vibe-cli/src/commands/tree/mod.rs`, `crates/vibe-cli/tests/tree_fixture.rs`, `vibevm/vibespecs/common/PROP-089-system-inspectors-and-facade.xml`, `crates/vibe-workspace/src/tree/v2.rs` run one after another.
