# VSDD-REVIEW-DIFF-ENGINE-5

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** A historical dialect base is displayed only when its authored tree lowers with the matching edition and verifies the exact target digest.

**Write.** `crates/vibe-requirements/src/change/review/git_base.rs`, `crates/vibe-requirements/src/change/review/git_base/historical_dialect.rs`, `crates/vibe-requirements/src/change/review/git_base/historical_dialect_cases.rs`, `vibevm/vibespecs/common/PROP-087-change-review-replay-and-coverage.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-requirements --lib dialect_base_requires_historical_authored_inputs`

**Depends on.** `VSDD-REVIEW-DIFF-ENGINE-4`, `VSDD-REVIEW-REPLAY-3`

**Read first.**
- `crates/vibe-requirements/src/change/review/git_base.rs`: GitBases, ordered candidates and blob deduplication
- `crates/vibe-requirements/src/change/replay/git_tree.rs`: mode-checked object reads
- `crates/vibe-requirements/src/change/model/dialect.rs`: read_dialect_changes, SourceTree, baseline filtering and mount
- `crates/vibe-dialect/src/recipe.rs`: SourceFile, SourceTree, AreaPath and LoweringRecipe::lower
- `crates/vibe-requirements/src/change/fold_dialect_patch_cases.rs`: MANIFEST, SESSION, SHORTEN

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-087#THREE-WAY-BASE`. Status: `THREE-WAY-BASE` become impl/done in this entry.

**Decisions already made.**
- In git_base.rs declare child mod historical_dialect and #[cfg(test)] mod historical_dialect_cases (both under review/git_base/). Add a documented public GitBases::dialect(&self,source:&DialectSourceRead,workspace_prefix:&str,node:&str,document:&str,id:&str,pin:&str)->Option<String>. Search the historical authored source physical path, NOT the mount-derived XML. Read the candidate commit’s selected manifest, source row with matching mount, coordinate, edition and source directory, declared area and its inputs; require complete unambiguous admission, otherwise skip. All bytes come from that commit. Per ordered blob-OID deduplication inspect the first candidate for each authored file blob; never lower a mix of two commits.
- Baseline file lines: git_base.rs=new, historical_dialect.rs=new, historical_dialect_cases.rs=new, PROP-087-change-review-replay-and-coverage.xml=44. ≤500 changed lines, src <600. specmark::scope! first; annotate implements/verifies with cited URIs; no production unwrap/expect; doctest pub lib.rs items and public traits; cargo fmt, clippy -D warnings; lead regenerates specmap.json.

**Tests and steps.**
1. Gate normal library clippy -D warnings before report assembly. Use GitTree::entries_under, entry and bytes for held commit metadata and inputs. Use recipe()/area(), in_area and source selectors matching capture_dialect_tree; construct sorted SourceTree.files of regular admitted objects from frozen tree. Reject missing/ineligible roots, ambiguous lowering, symlink substitutions, invalid inputs or Error diagnostics relevant to the candidate. Find exactly one Space::Baseline document at the selected mount-relative logical path whose source is the candidate path; then exact id + unit_digest. Return canonical section_xml, not authored Markdown or patched output. Expose candidate lookup to report assembly.
2. Add `dialect_base_requires_historical_authored_inputs` using this literal input or assertion:
```
openspec/specs/session/spec.md
openspec/changes/shorten/specs/session/spec.md
vibevm/vibespecs/openspec/session.xml
```
3. Build a two-commit OpenSpec 2.2 fixture using listed MANIFEST and SESSION. Pin the lowered original unit; modifying working Markdown does not invalidate historical match. With historical authored file absent and only the mirrored XML matching, assert unavailable. Wrong edition, wrong digest, missing required lowering input or same prose in wrong id gives unavailable; refusing a candidate never refuses the fold.
4. In `vibevm/vibespecs/common/PROP-087-change-review-replay-and-coverage.xml` replace `status="spec/done"` by `status="impl/done"` only on the opening tags `THREE-WAY-BASE`.

**Not in this entry.** Dialect replay: ordinary dialect review alone admits historical lookup.

Entries that write `crates/vibe-requirements/src/change/review/git_base.rs`, `crates/vibe-requirements/src/change/review/git_base/historical_dialect.rs`, `crates/vibe-requirements/src/change/review/git_base/historical_dialect_cases.rs`, `vibevm/vibespecs/common/PROP-087-change-review-replay-and-coverage.xml` run one after another.
