# VSDD-INSPECTORS-S1-WHERE-4

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** A source position resolves to every code-edge target whose annotated item spans that line.

**Write.** `crates/vibe-workspace/src/where_ctx.rs`, `crates/vibe-workspace/src/where_ctx/provider.rs`, `crates/vibe-trace/src/lib.rs`, `crates/vibe-trace/src/providers.rs`, `crates/vibe-trace/src/providers/position.rs`, `crates/vibe-trace/src/providers/position_tests.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-trace --lib where_position_collects_target_edges`

**Depends on.** `VSDD-INSPECTORS-S1-WHERE-2`, `VSDD-INSPECTORS-TOMBSTONE-CODE-5`

**Read first.**
- `crates/vibe-workspace/src/where_ctx.rs`: WhereHit.
- `crates/vibe-trace/src/docscan.rs`: host_map.
- `crates/vibe-trace/src/relations_host_tests.rs`: host_tree.
- `crates/vibe-trace/src/providers.rs`: host observation module.
- `vibevm/vibepacks/org.vibevm.ai-native/rust-ai-native-lang/v1.0.13/crates/vendor/core-ai-native-specmap/src/generated/specmap/mod.rs`: CodeItem.line/endLine, Edge.fromSymbol/file/line/uri.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-089#WHERE-POSITION-MODE`. Leave statuses unchanged.

**Decisions already made.**
- `pub trait CodePositionProvider { fn hits(&self,root:&Path,path:&Path,line:u64)->anyhow::Result<Vec<WhereHit>>; }` in workspace. `pub struct HostCodePositions;` implements it in trace providers.rs via child position. Workspace does not depend on trace. No serialized map rewriting or second parser.
- Baseline wc -l in Write order: new, new, 294, new, new, new. Limit diff to 500 changed lines; every authored src file below 600. No production unwrap/expect, new files specmark::scope! at the first cited fact, public functions #[spec(implements = URI)], public lib.rs items and traits compiled doctests. cargo fmt; clippy -D warnings; lead alone regenerates specmap.json.

**Tests and steps.**
1. Use Config::load then docscan::host_map once per code query on selected project root (absent config returns no hits). Match project-relative forward-slashed path, inclusive CodeItem.line..=endLine (missing end means start only). Join by exact symbol + file, disambiguate same-symbol items by occurrence/span containing edge line; include matching edge.line even without extended item span. No implicit follow to heir. Produce one hit per edge, not two if line is both span and attribute.
2. Use original code line as snippet; spec_uri=e.uri, package from its parsed authority, version only when known, editable_source_path verified authored file for the code position, layer project for project source, lane_offset null. Never read arbitrary absolute paths or traverse filesystem links outside root.
3. In `where_position_collects_target_edges` use this fixture:
~~~~text
#[spec(implements = "spec://org.acme/auth/D#A")]
#[spec(verifies = "spec://org.acme/auth/D#B")]
fn bounded() {
    let x = 1;
}
~~~~
Use host_tree layout; line 4 yields A and B, line 1 resolves the span, outside the span and outside the project return no hits. Original source and specmap.json existence unchanged. Run the named Check.

**Not in this entry.** Changing coverage providers or implementing map parsing in workspace.

Entries that write `crates/vibe-trace/src/lib.rs`, `crates/vibe-trace/src/providers.rs`, `crates/vibe-workspace/src/where_ctx.rs` run one after another.
