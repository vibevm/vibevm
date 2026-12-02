# VSDD-INSPECTORS-S1-WHERE-3

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** A phrase search finds individual case-insensitive occurrences across static bodies, INDEX sources and project units.

**Write.** `crates/vibe-workspace/src/where_ctx.rs`, `crates/vibe-workspace/src/where_ctx/phrase.rs`, `crates/vibe-workspace/src/where_ctx/phrase_tests.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-workspace --lib where_phrase_three_surfaces`

**Depends on.** `VSDD-INSPECTORS-S1-WHERE-2`, `VSDD-INSPECTORS-S2-TREE-1`, `VSDD-SPECDOC5-READERS`

**Read first.**
- `crates/vibe-workspace/src/tree/artifacts.rs`: decompile_static and read_index.
- `crates/vibe-workspace/src/tree/model.rs`: StaticContribution byte range; IndexEntry.path.
- `crates/vibe-workspace/src/where_ctx/sources.rs`: origin.
- `crates/vibe-spec/src/doctree.rs`: DocTree::parse, anchored, node.span.
- `crates/vibe-specdoc/src/load.rs`: project_spec_text_with and load_spec_text.
- `crates/vibe-spec/src/resolver/lookup.rs`: canonical_doc_path.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-089#WHERE-PHRASE-MODE`, `spec://org.vibevm.core/vibevm/common/PROP-089#WHERE-EDITABLE-SOURCE`. Leave statuses unchanged.

**Decisions already made.**
- `pub fn phrase_hits(root:&Path, layer:&str, query:&str)->anyhow::Result<Vec<WhereHit>>`. Search the decoded contribution BODY, not marker headers; INDEX means contents of each referenced source, not the TOML control text. Resolve authored spec headings/facts to most specific unit, not every ancestor. A source occurrence also present in the compiled lane is two observations; count all, never suppress an identical hit in finish.
- Baseline wc -l in Write order: new, new, new. Limit diff to 500 changed lines; every authored src file below 600. No production unwrap/expect, new files specmark::scope! at the first cited fact, public functions #[spec(implements = URI)], public lib.rs items and traits compiled doctests. cargo fmt; clippy -D warnings; lead alone regenerates specmap.json.

**Tests and steps.**
1. Read selected static lane through decompile_static; use its body_start/end and nested EmbedSpan to attribute original byte position to the contribution or embedded address. Expose the per-line occurrence matcher to sibling where_ctx modules for use on admitted unit slices. Search per line, using Unicode lowercase matching and a folded-character-to-original-byte map; keep the original full line without its terminator. Start a match at every original character boundary (advance one original character from the previous start, not to the previous end). Each occurrence, including an overlapping one, yields a separate hit (lane_offset = zero-based absolute UTF-8 start of match, never a folded-string offset). Empty query yields zero hits.
2. Read INDEX via read_index, resolve each declared path relative to the project root (not INDEX’s parent), read-only with root containment. Use parsed doc sections/facts to search the project spec sources once each, exclude generated boot/installed slots and already searched INDEX sources from this project-doc pass. Keep actual source line/snippet; map XML character data to the containing address via native XML positions; for native MD use specdoc/5 heading IDs, not the metadata block. For non-lane hits lane_offset=null. No second specmap parser; resolve each Origin via sources.rs.
3. In `where_phrase_three_surfaces` use this fixture:
~~~~text
<!-- vibe:static host — rules.md -->
ÉCHO écho

[[entry]]
path = "inputs/notes.md"
kind = "static"

## Rule {#R kind=req}
Écho in the unit
~~~~
Place the first two lines in compiled STATIC.md, the entry table in boot/INDEX.md, project-root inputs/notes.md containing Écho once, and boot/inputs/notes.md containing only DECOY, and the final two lines in D.md. Query éCHO returns four hits; keep both static offsets (different, byte-accurate), INDEX path, and D#R URI. Query DECOY returns none; assert the INDEX hit names the project-root path. With a separate lane body `aaa`, query `aa`: unrestricted hits start at body_start and body_start+1; limit 1 retains the first offset, total_matching=2, state=ambiguous and truncated=true. Query absent returns none; compare tree bytes before and after. Run the named Check.

**Not in this entry.** Running recipes, searching external networks or adding a CLI.

Entries that write `crates/vibe-workspace/src/where_ctx.rs` run one after another.
