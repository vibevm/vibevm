# VSDD-INSPECTORS-S3-COMPAT-3

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Comparing two release inventories reports exactly the classified versionless address transitions in byte order.

**Write.** `crates/vibe-publish/src/compat.rs`, `crates/vibe-publish/src/compat/compare.rs`, `crates/vibe-publish/tests/compat_transitions.rs`, `vibevm/vibespecs/common/PROP-089-system-inspectors-and-facade.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-publish --test compat_transitions full_transition_table`

**Depends on.** `VSDD-INSPECTORS-S3-COMPAT-2`

**Read first.**
- `crates/vibe-publish/src/compat.rs`: Release and AnchorState.
- `crates/vibe-specdoc/src/doc/unit.rs`: UnitKind::as_str.
- `vibevm/vibespecs/common/PROP-089-system-inspectors-and-facade.xml`: COMPAT-CLASSIFICATIONS and COMPAT-REPORT.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-089#COMPAT-CLASSIFICATIONS`, `spec://org.vibevm.core/vibevm/common/PROP-089#COMPAT-REPORT`. Status: `COMPAT-CLASSIFICATIONS` become impl/done in this entry.

**Decisions already made.**
- `pub fn compare(candidate:&Release,baseline:&Release)->CompatReport` is pure. CompatReport derives Serialize with ordered fields protocol,candidate,baseline,anchors; candidate/baseline are strings group/name@version. AnchorRow fields anchor,classification,kind_before,kind_after. Kind fields omitted except kind-changed, where both are present; represent unkinded as JSON null, not omission (Option<Option<String>> or manual serializer). Error count derived only from removed-without-tombstone/kind-changed.
- Baseline wc -l in Write order: new, new, new, 47. Limit diff to 500 changed lines; every authored src file below 600. No production unwrap/expect, new files specmark::scope! at the first cited fact, public functions #[spec(implements = URI)], public lib.rs items and traits compiled doctests. cargo fmt; clippy -D warnings; lead alone regenerates specmap.json.

**Tests and steps.**
1. Iterate sorted union of keys; absent→absent no row, absent→live added, absent→void removed-with-tombstone; live→absent removed-without-tombstone, live→live same kind no row else kind-changed, live→void removed-with-tombstone; void→absent removed-without-tombstone, void→live added, void→void same heir no row else removed-with-tombstone. Heir equality includes absent vs present and full URI. No redirect or verdict fields.
2. Define `CompatReport::errors(&self)->usize` and `text(&self)->String` returning one `{anchor} {classification}` line per row then `anchor-compat: candidate={candidate} baseline={baseline} errors={errors} infos={infos}` with terminal LF. Protocol vibe-anchor-compat/1. Keep ordered fields even with nested report serialization.
3. In `full_transition_table` use this fixture:
~~~~text
A absent live(req)
B absent void(-)
C live(req) absent
D live(-) live(req)
E live(req) live(req)
F live(req) void(-)
G void(-) absent
H void(-) live(-)
I void(-) void(-)
J void(-) void(#H)
K void(#H) void(-)
L void(#H) void(#J)
~~~~
Use org.acme/auth/D keys with the indicated states and version 1.1.0 vs 1.0.0, reversed input order. Assert exact ordered classifications [added,removed-with-tombstone,removed-without-tombstone,kind-changed,removed-with-tombstone,removed-without-tombstone,added,removed-with-tombstone,removed-with-tombstone,removed-with-tombstone]; D kind_before null, kind_after req. Count errors 3, infos 7; both-empty yields no rows. Run the named Check.
4. In PROP-089 replace only `status="spec/done"` with `status="impl/done"` on the opening tags `COMPAT-CLASSIFICATIONS`.

**Not in this entry.** Finding versions, writing files or choosing whether to publish.

Entries that write `vibevm/vibespecs/common/PROP-089-system-inspectors-and-facade.xml`, `crates/vibe-publish/src/compat.rs` run one after another.
