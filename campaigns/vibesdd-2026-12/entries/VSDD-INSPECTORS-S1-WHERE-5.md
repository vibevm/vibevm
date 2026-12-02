# VSDD-INSPECTORS-S1-WHERE-5

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** A file:line lookup combines boot span attribution and code positions without treating unmatched positions as phrases.

**Write.** `crates/vibe-workspace/src/where_ctx.rs`, `crates/vibe-workspace/src/where_ctx/position.rs`, `crates/vibe-workspace/src/where_ctx/position_tests.rs`, `crates/vibe-workspace/src/where_ctx/layers.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-workspace --lib where_position_layers_and_spans`

**Depends on.** `VSDD-INSPECTORS-S1-WHERE-3`, `VSDD-INSPECTORS-S1-WHERE-4`

**Read first.**
- `crates/vibe-cli/src/commands/user_override.rs`: select, read, user_enabled and observed_root (read-only admission rules).
- `crates/vibe-cli/src/commands/layer_selection.rs`: relations_for_delivery eligibility.
- `crates/vibe-workspace/src/tree/artifacts.rs`: decompile_static and C1/legacy markers.
- `crates/vibe-workspace/src/tree/model.rs`: EmbedSpan start_line/end_line and contribution byte range.
- `crates/vibe-workspace/src/where_ctx/provider.rs`: CodePositionProvider::hits.
- `crates/vibe-workspace/src/where_ctx/phrase.rs`: phrase_hits.
- `crates/vibe-workspace/src/where_ctx/sources.rs`: origin.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-089#WHERE-POSITION-MODE`, `spec://org.vibevm.core/vibevm/common/PROP-089#WHERE-EDITABLE-SOURCE`. Leave statuses unchanged.

**Decisions already made.**
- `pub fn inspect(root:&Path,query:&str,limit:u16,code:&dyn CodePositionProvider)->anyhow::Result<WhereReport>`. Parse by last colon, nonempty path, suffix nonempty and all ASCII digits (thus Windows drive prefixes survive). Zero/overflow is an unresolved position. A non-digit suffix is a phrase. Reject invalid limit before any I/O. Use absolute or root-relative paths resolved below an admitted root. Never interpret an arbitrary STATIC.md basename as the actual compiled lane.
- Baseline wc -l in Write order: new, new, new, new. Limit diff to 500 changed lines; every authored src file below 600. No production unwrap/expect, new files specmark::scope! at the first cited fact, public functions #[spec(implements = URI)], public lib.rs items and traits compiled doctests. cargo fmt; clippy -D warnings; lead alone regenerates specmap.json.

**Tests and steps.**
1. Define a read-only selection carrying the project root plus exact optional unit slices (layer, owner/version, source URI/path, original line/byte span, relation kind and target/target_source) in where_ctx/layers.rs and use it in inspect. Use Workspace::discover_selected, project identity via git-common-dir plus node (canonical non-Git root otherwise), ExternalStore::open_existing_disjoint and bounded read of override-bindings.toml, preserving schema 1/2 validation including controls as in user_override::read. Apply workspace::layer_relations::resolve and user_project::status, excluding disabled, unsafe or denied layers; do not call a CLI-private function from workspace. Keep the project’s three phrase surfaces and their occurrence provenance; exclude only matched target-unit slices superseded by an active replacement from effective unit results, without discarding unrelated or distinct physical lane observations; for optional relations search only the delivered source unit text from active rows of enabled, admitted layers. Resolve the matching original unit span for attribution, including on lane-position queries. Replacement substitutes the target unit in the effective optional selection; supplement adds its exact source; never interpret either as admitting the entire optional document, sibling units or all files in that root. Omit denied_layers even if a relation had looked valid. Preserve unrelated project hits on optional failure. Use phrase_hits for the project; reuse its occurrence matcher on selected slices, not a root-wide optional phrase_hits call. For a lane query match the exact canonical lane path, locate start-of-line byte offset in the original UTF-8 including CRLF; use the enclosing contribution range and the innermost matching EmbedSpan (its address overrides the outer URI/owner, resolve its own editable source). Marker lines outside body have no contribution.
2. For a position also invoke code.hits for a safe project file; append all applicable hits and call finish ONCE globally for the union. For a missing path return not-found, no writes. No filesystem reads outside selected roots. Opening an unsafe optional layer does not discard the project matches.
3. In `where_position_layers_and_spans` use this fixture:
~~~~text
<!-- vibe:static host — rules.md -->
outer
<!-- embed: spec://org.acme/auth/D#R -->
rule
<!-- /embed: spec://org.acme/auth/D#R -->
~~~~
Query compiled lane line 4; assert embedded URI and exact offset for rule. Fake CodePositionProvider returns a second distinct hit at same path: limit=1, total=2, state ambiguous. Also verify outer line 2, different basename-identical file, line 0, digit overflow, and phrase whose last colon is followed by nondigits. For real binding/manifest fixtures, put a unique needle in an overridable project preference, a different project unit, an accepted replacement, a supplement and an undeclared sibling in the same optional document. Assert original URI/path and snippet of each effective optional hit, no replaced target or sibling; repeat with user_enabled=false and with a denied declaration invalidating the layer: project matches remain, no optional hits. Assert an unsafe optional input likewise leaves the project result intact. Run the named Check.

**Not in this entry.** Registering commands or loading unrelated layer plans.

Entries that write `crates/vibe-workspace/src/where_ctx.rs` run one after another.
