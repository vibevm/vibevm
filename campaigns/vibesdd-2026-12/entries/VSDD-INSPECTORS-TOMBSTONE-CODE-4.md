# VSDD-INSPECTORS-TOMBSTONE-CODE-4

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Each edge to a void target produces a structured warning at its source while retaining its original target.

**Write.** `vibevm/vibepacks/org.vibevm.ai-native/core-ai-native/v1.0.13/crates/core-ai-native-specmap/src/index.rs`, `vibevm/vibepacks/org.vibevm.ai-native/rust-ai-native-lang/v1.0.13/crates/vendor/core-ai-native-specmap/src/index.rs`, `crates/vibe-trace/tests/tombstone_edges.rs`, `vibevm/vibespecs/common/PROP-089-system-inspectors-and-facade.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-trace --test tombstone_edges edges_keep_old_target`

**Depends on.** `VSDD-INSPECTORS-TOMBSTONE-CODE-3`

**Read first.**
- `vibevm/vibepacks/org.vibevm.ai-native/core-ai-native/v1.0.13/crates/core-ai-native-specmap/src/index.rs`: build_with_scanner unit_revisions and for e in &edges.
- `vibevm/vibepacks/org.vibevm.ai-native/core-ai-native/v1.0.13/crates/core-ai-native-specmap/src/generated/specmap/mod.rs`: Edge, Warning, EdgeContext.
- `crates/vibe-trace/src/relations_host_tests.rs`: host_tree.
- `vibevm/vibespecs/common/PROP-089-system-inspectors-and-facade.xml`: CODE-EDGE-TO-TOMBSTONE-REPORT and CODE-EDGE-NEVER-REDIRECTED.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-089#CODE-EDGE-TO-TOMBSTONE-REPORT`, `spec://org.vibevm.core/vibevm/common/PROP-089#CODE-EDGE-NEVER-REDIRECTED`. Status: `PROP-089#CODE-EDGE-TO-TOMBSTONE-REPORT`, `PROP-089#CODE-EDGE-NEVER-REDIRECTED` become impl/done in this entry.

**Decisions already made.**
- Use first unit per URI (project before external); never filter out live units before first-wins lookup. Keep all existing suspect/dangling/pin behavior and canonical warning order.
- Planning wc -l, in Write order: 506, 506, new, 47. Limit diff to 500 changed lines; every authored src file below 600. No production unwrap/expect, new files specmark::scope! at the first cited fact, public functions #[spec(implements = URI)], public lib.rs items and traits compiled doctests. cargo fmt; clippy -D warnings; lead alone regenerates specmap.json.

**Tests and steps.**
1. In build_with_scanner index exact URI to first &SpecUnit in spec_units.chain(external_units). In the original edge loop, if the resolved unit carries Some(tombstone), append one Warning with code code-edge-to-tombstone, message `code edge from {symbol} targets tombstone {uri}`, file/line copied from edge, edgeContext symbol=e.fromSymbol, uri=e.uri, heir copied from tombstone. Do not mutate edges, traversal or suspects. Mirror to host.
2. Use host_tree configuration org.acme/auth, XML sections Old, Gone, New from the following fixture; in crates/x/src/lib.rs annotate separate functions old, gone and new with #[spec(implements = URI)] using each full address, and a fourth function again with Old.
3. In the named test `edges_keep_old_target` use this literal fixture:
~~~~text
<spec xmlns="https://vibevm.org/spec/1">
<title id="root">D</title>
<Old title="Old"><status stage="spec" state="void" ref="#New"/></Old>
<Gone title="Gone"><status stage="impl" state="void"/></Gone>
<New title="New"/>
</spec>
~~~~
Check three warnings by symbol/file/line (not merely distinct URI), expected full heir on both Old edges and omitted heir on Gone; all four edges still point at exactly their authored URI. No New warning. Run the Check above.
4. For `PROP-089#CODE-EDGE-TO-TOMBSTONE-REPORT`, `PROP-089#CODE-EDGE-NEVER-REDIRECTED`, change only each named opening fact tag’s `status="spec/done"` to `status="impl/done"` in its Write PROP.

**Not in this entry.** Mutating source attributes or resolving the edge to its successor.

Entries that write `vibevm/vibepacks/org.vibevm.ai-native/core-ai-native/v1.0.13/crates/core-ai-native-specmap/src/index.rs`, `vibevm/vibepacks/org.vibevm.ai-native/rust-ai-native-lang/v1.0.13/crates/vendor/core-ai-native-specmap/src/index.rs`, `vibevm/vibespecs/common/PROP-089-system-inspectors-and-facade.xml` run one after another.
