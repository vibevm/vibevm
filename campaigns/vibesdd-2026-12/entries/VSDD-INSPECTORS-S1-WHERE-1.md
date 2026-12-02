# VSDD-INSPECTORS-S1-WHERE-1

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** The where report preserves ambiguity and total occurrence count even when only one sorted hit is returned.

**Write.** `crates/vibe-workspace/src/lib.rs`, `crates/vibe-workspace/src/where_ctx.rs`, `crates/vibe-workspace/src/where_ctx/report.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-workspace --lib where_counts_before_limit`

**Depends on.** none

**Read first.**
- `vibevm/vibespecs/common/PROP-089-system-inspectors-and-facade.xml`: WHERE-HIT-REPORT and WHERE-PHRASE-MODE.
- `crates/vibe-workspace/src/tree/model.rs`: existing optional report fields.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-089#WHERE-HIT-REPORT`. Leave statuses unchanged.

**Decisions already made.**
- Public types re-exported from where_ctx: `WhereReport {protocol:&'static str,state:&'static str,hits:Vec<WhereHit>,total_matching:usize,truncated:bool}` and `WhereHit {spec_uri:Option<String>,package:Option<String>,version:Option<String>,layer:Option<String>,editable_source_path:Option<String>,lane_offset:Option<u64>,snippet:String}` in that order. No skip attributes; derive Ord for hit, serde Serialize for both. Do not deduplicate equal occurrences.
- Baseline wc -l in Write order: 405, new, new. Limit diff to 500 changed lines; every authored src file below 600. No production unwrap/expect, new files specmark::scope! at the first cited fact, public functions #[spec(implements = URI)], public lib.rs items and traits compiled doctests. cargo fmt; clippy -D warnings; lead alone regenerates specmap.json.

**Tests and steps.**
1. Define `pub fn finish(mut hits:Vec<WhereHit>,limit:u16)->anyhow::Result<WhereReport>`; refuse outside 1..=256 with `limit must be between 1 and 256`. Sort using derived Ord, count before truncating, derive state not-found/unique/ambiguous for 0/1/many; truncated means pre-limit count exceeds limit. Default for callers 50.
2. In `where_counts_before_limit` use this fixture:
~~~~text
{"spec_uri":null,"package":null,"version":null,"layer":null,"editable_source_path":null,"lane_offset":2,"snippet":"A"}
~~~~
Construct three hits with offsets 10, 2 and null in input order. At limit 1 the null row survives, total_matching=3, truncated=true, state ambiguous. Exercise equal hits, numeric order, single and zero cases and limits 0/1/256/257. Run the named Check.

**Not in this entry.** Reading files or adding commands.

Entries that write `crates/vibe-workspace/src/lib.rs`, `crates/vibe-workspace/src/where_ctx.rs` run one after another.
