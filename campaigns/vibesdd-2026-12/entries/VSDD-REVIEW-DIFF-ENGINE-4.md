# VSDD-REVIEW-DIFF-ENGINE-4

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** A digest pin resolves only to the first matching historical native section in the bounded local Git search.

**Write.** `crates/vibe-requirements/src/change/review/git_base.rs`, `crates/vibe-requirements/src/change/review/mod.rs`, `crates/vibe-requirements/src/change/review/git_base_cases.rs`, `crates/vibe-requirements/src/change/replay/git_tree.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-requirements --lib native_git_base_matches_target_digest_and_stops_at_fifty`

**Depends on.** `VSDD-REVIEW-REPLAY-2`, `VSDD-REVIEW-DIFF-ENGINE-3`, `VSDD-REVIEW-REPLAY-3`

**Read first.**
- `crates/vibe-requirements/src/change/replay/git_tree.rs`: held GitTree and blob-OID loader
- `crates/vibe-requirements/src/change/evaluation.rs`: HeldEvaluation
- `crates/vibe-requirements/src/change/model/documents.rs`: find_section, path and form
- `crates/vibe-specdoc/src/unit_digest.rs`: unit_digest
- `crates/vibe-specdoc/src/xml_out.rs`: section_xml

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-087#THREE-WAY-BASE`. No promotion here.

**Decisions already made.**
- Define public review::GitBases (re-export the type from review/mod.rs; document the public capture and native lookup methods, gate with cargo clippy -p vibe-requirements --lib -- -D warnings) with private state { repo:PathBuf, head:Option<String>, merge_base:Option<String> }; GitBases::capture(repo:&Path,target_oid:Option<&str>)->Self captures HEAD once, computes merge-base of verified OIDs once. pub fn native(&self,input:&HeldEvaluation,document:&str,id:&str,pin:&str)->Option<String> takes logical document plus the held native path candidates produced by evaluation, literal id and digest. Use repository-relative layout candidates (workspace prefix + nested node + physical path, exactly once), even when baseline.documents lacks the logical key. Prioritize HEAD then merge base across candidates, then at most fifty path-touching commits in total via one literal-pathspec log; at each revision admit the unique eligible physical form, skipping ambiguous mappings. No Git/no digest/no match returns None; callers distinguish absent pin from unavailable digest.
- Baseline file lines: git_base.rs=new, mod.rs=new, git_base_cases.rs=new, git_tree.rs=new. ≤500 changed lines, src <600. specmark::scope! first; annotate implements/verifies with cited URIs; no production unwrap/expect; doctest pub lib.rs items and public traits; cargo fmt, clippy -D warnings; lead regenerates specmap.json.

**Tests and steps.**
1. Use direct read-only Git argv as in GitTree; enumerate HEAD, optional merge base, then `git --literal-pathspecs log -n 50 --format=%H <held-head> -- <path>` in native Git order, never walk fifty further on deduplication. Use frozen GitTree entry metadata before bytes for each candidate path; skip missing, symlink or nonblob, deduplicate by blob OID before parsing; parse corresponding XML or Markdown, match exact id AND unit_digest, return section_xml on first match. No current bytes as fallback. Factor candidate commit/blob iteration for the dialect extension without changing frozen replay target or fetching.
2. Add `native_git_base_matches_target_digest_and_stops_at_fifty` using this literal input or assertion:
```
<A title="A" kind="req"><p>old</p></A>
<A title="A" kind="req"><p>new</p></A>
```
3. In a temp repo commit a spec wrapping old, then new; capture at new. Assert old digest yields old section, never new or another id with identical prose; non-Git, nonexistent path and mismatching digest yield None. Build an ancestry with 51 distinct path changes and duplicate blob contents: oldest outside the fifty is unavailable unless merge-base points there. Mutate HEAD after capture and assert result independent of ref movement. Add an end-to-end evaluate(native:id,against=target) fixture below repo/workspace/member with the document absent in the target but present at its admitted physical path on HEAD. Pass the held input directly to GitBases::native, not a path chosen by the test. Feed result through diff: absent mode AND resolved-git with the pinned text. Repeat in report assembly. Count candidate OID yields and blob reads with private test helper to verify dedup/order.

**Not in this entry.** Dialect lowering or using the display base to change the fold outcome.

Entries that write `crates/vibe-requirements/src/change/review/git_base.rs`, `crates/vibe-requirements/src/change/review/mod.rs`, `crates/vibe-requirements/src/change/review/git_base_cases.rs`, `crates/vibe-requirements/src/change/replay/git_tree.rs` run one after another.
