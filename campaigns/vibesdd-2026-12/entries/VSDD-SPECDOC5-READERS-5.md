# VSDD-SPECDOC5-READERS-5

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** The host-compiled Markdown specmap scanner indexes only the ID of an attributed heading and preserves incoming edges to that ID.

**Write.** `vibevm/vibepacks/org.vibevm.ai-native/core-ai-native/v1.0.13/crates/core-ai-native-specmap/src/mdspec/lines.rs`, `vibevm/vibepacks/org.vibevm.ai-native/rust-ai-native-lang/v1.0.13/crates/vendor/core-ai-native-specmap/src/mdspec/lines.rs`, `crates/vibe-trace/src/relations_host_tests.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-trace --lib specdoc5_host_heading_edge && bash tools/cargo-test-ran.sh -p vibe-specdoc --lib a_fence_quoting_a_fence_widens_its_run`

**Depends on.** `VSDD-SPECDOC5-GRAMMAR-5`

**Read first.**
- `vibevm/vibepacks/org.vibevm.ai-native/core-ai-native/v1.0.13/crates/core-ai-native-specmap/src/mdspec/lines.rs`: parse_heading, fence_mask.
- `vibevm/vibepacks/org.vibevm.ai-native/rust-ai-native-lang/v1.0.13/crates/vendor/core-ai-native-specmap/src/mdspec/lines.rs`: host copy, identical canonical edit.
- `vibevm/vibepacks/org.vibevm.ai-native/core-ai-native/v1.0.13/crates/core-ai-native-specmap/src/mdspec.rs`: parse_units_with anchor validation, heading-level ownership and contentHash.
- `crates/vibe-specdoc/src/md_attrs.rs`: heading suffix escaping, ordering, status grammar.
- `crates/vibe-trace/src/relations_host_tests.rs`: host_tree and configured namespace.
- `crates/vibe-trace/src/docscan.rs`: host_map.
- `vibevm/vibespecs/common/PROP-090-specdoc5-reversible-markdown.xml`: MD-ATTRS-ONE-MODULE and READER-PARITY.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-090#MD-ATTRS-ONE-MODULE`, `spec://org.vibevm.core/vibevm/common/PROP-090#READER-PARITY`, `spec://org.vibevm.core/vibevm/common/PROP-078#ENGINE-TOLERANCE`. No fact status change; CONVERSION-3 owns the cross-engine acceptance and statuses.

**Decisions already made.**
- Implement the dependency-free scanner adapter here; no host vibe-specdoc dependency in the independently distributed engine. The inspector capability later wires tombstone values and verifies heir resolution; do not make READERS depend on it. No schema edit. No content hash, span or kind-line parity promise across source forms.
- Budget ~250 changed lines. Baseline wc -l, in Write order: 127, 127, 299. Keep Rust src files below 600 lines; scope new modules with specmark::scope!, mark public functions with #[spec(implements = fact URI)], add compiled doctests on public lib.rs items and public traits. No production unwrap/expect in gated crates. cargo fmt; clippy -D warnings; specmap.json regeneration is lead-only.

**Tests and steps.**
1. Keep parse_heading(line: &str) -> Option<(usize,String,String)> and bare anchor behavior. For trailing attributed brace block, scan a candidate suffix from its opener, skip escaped quote/backslash within quoted strings, stop only at a closing brace outside quotes at line end; split ID at first space or closing brace. Prefer the actual complete suffix, never rfind a fake `{#` inside a quoted key. Return heading and bare ID only. Repair fence_mask in both copies: track opening character and run length (at least three), mask opener and closer, and close only on that character repeated at least the opening width with no non-whitespace suffix. A shorter run or other delimiter inside cannot unmask syntax; an unclosed fence masks to EOF. This adapter does not decode statuses. The inspector supplies the status-to-tombstone decoder and uses it immediately, after the optional wire field exists. Mirror this file byte-for-byte to the host vendor path.
2. Add `specdoc5_host_heading_edge` in relations_host_tests. Create two temp roots with host_tree(root,"org.example/demo"). Replace D.md in the first with the Markdown below; in the second remove D.md and write D.xml with the same R-equivalent section id `req-r`, title Rule, kind req, XML key `Pay &quot;Q&quot; {#trap}`, ordered XML label `a:b c:d`, and a fence holding the shorter backtick delimiter, false attributed heading and false void status shown below. Keep the host independent of the specdoc crate: rerun specdoc’s real emitted-fence test alongside the host test; the literal host fixture uses the same four-backtick spelling. Run the host map on the wide-fence fixture, not just on a short synthetic fence. Keep host_tree code targeting D#req-r. Build both with crate::docscan::host_map and specmap_core::config::Config::load(root); compare sorted URIs and actual incoming `verifies` edge target/symbol. The real edge resolves to req-r, not Fake or trap, and no invalid-anchor warnings. Assert canonical and vendor lines.rs are byte-identical via include_bytes! with paths relative to CARGO_MANIFEST_DIR.
~~~~markdown
## Rule {#req-r key="Pay \"Q\" {#trap}" label="a:b" kind=req label="c:d"}

````md
```
## Fake {#Fake kind=req}
@status:spec/void ref="#Missing"
~~~
````
~~~~
After the close append a second real attributed heading (`## End {#End kind=req}`) and its XML twin to prove scanning resumes; expect only req-r and End. Exercise the mask via a second host scan using a second four-tilde fixture with shorter tilde and mismatched backtick runs and false attributed headings immediately before/after the void line. The mask must cover the whole contiguous region, including that status, and unmask the real following heading. Test through the host even before the inspector owns tombstone decoding.

**Not in this entry.** SpecUnit tombstone wire, resolving the optional heir and checking code-edge diagnostics; those run after this prerequisite in VSDD-INSPECTORS-TOMBSTONE-CODE.

Entries that write `vibevm/vibepacks/org.vibevm.ai-native/core-ai-native/v1.0.13/crates/core-ai-native-specmap/src/mdspec/lines.rs`, `vibevm/vibepacks/org.vibevm.ai-native/rust-ai-native-lang/v1.0.13/crates/vendor/core-ai-native-specmap/src/mdspec/lines.rs`, `crates/vibe-trace/src/relations_host_tests.rs` run one after another.
