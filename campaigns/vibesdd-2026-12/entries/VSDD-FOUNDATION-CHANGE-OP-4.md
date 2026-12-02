# VSDD-FOUNDATION-CHANGE-OP-4

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Explicit --pin appends the new op and its observed base together in the sole manifest publication and prints vibe-change-op/1.

**Write.** `vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml`, `crates/vibe-cli/src/cli/change/op.rs`, `crates/vibe-cli/src/commands/change/op.rs`, `crates/vibe-requirements/src/change/op.rs`, `crates/vibe-requirements/src/change/op/pin.rs`, `crates/vibe-cli/tests/foundation_op_pin.rs`, `vibevm/vibespecs/common/PROP-086-native-sdd-foundation.xml`, `crates/vibe-core/src/manifest/change/delta/pin.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test foundation_op_pin foundation_op_append_and_pin && bash tools/cargo-test-ran.sh -p vibe-requirements --lib foundation_atomic_pin_op && bash tools/cargo-test-ran.sh -p vibe-cli --test foundation_numbered_change foundation_numbered_observation`

**Depends on.** `VSDD-FOUNDATION-CHANGE-OP-3`, `VSDD-FOUNDATION-SPEC-FMT-4`

**Read first.**
- `crates/vibe-core/src/manifest/change/delta/pin.rs`: plan_delta_pins(text,change,pins) and DeltaPinPlan.after.
- `crates/vibe-requirements/src/change/freshness.rs`: pin_report computes pins for an operation slice.
- `crates/vibe-requirements/src/change/model/documents.rs`: read_documents.
- `crates/vibe-requirements/src/change/op.rs`: single publication under guard.
- `crates/vibe-cli/src/cli/change/op.rs`: common flags.
- `crates/vibe-cli/tests/cli_change_pin.rs`: Overlay and warning cases.
- `crates/vibe-dialect/src/diagnostic.rs`: diagnostic code constants.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-COMMAND`, `spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-CAS`, `spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-PIN`, `spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-REPORT`, `spec://org.vibevm.core/vibevm/common/PROP-086#FOUNDATION-CODES`, `spec://org.vibevm.core/vibevm/common/PROP-080#FRESHNESS-DEFAULT-IS-NOT-FRESH`, `spec://org.vibevm.core/vibevm/common/PROP-080#PIN-COMMAND`. Status: `PROP-086#CHANGE-OP-COMMAND`, `PROP-086#CHANGE-OP-CAS`, `PROP-086#CHANGE-OP-PIN`, `PROP-086#CHANGE-OP-REPORT`, `PROP-086#FOUNDATION-CODES`, `PROP-080#FRESHNESS-DEFAULT-IS-NOT-FRESH`, `PROP-080#PIN-COMMAND` become impl/done in this entry.

**Decisions already made.**
- One optional bool pin, no default pin and no subprocess. plan_delta_pins is public via vibe_core::manifest::change::plan_delta_pins; delta::pin is private. Extend its existing token replay for operation arrays of inline tables (plan_delta_pins currently only accepts Item::as_array_of_tables). Replace an existing base value span or insert a comma-separated base at the correct inline-table boundary; preserve incumbent bytes, trivia and EOF. Test op --pin plus native refresh on this form as well as array-of-tables. Call it for the newly appended op only, never on a proposed duplicate or the full set of existing unpinned operations. No --refresh on the constructor.
- Baseline file lines (0 = new): vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml (266), crates/vibe-cli/src/cli/change/op.rs (0), crates/vibe-cli/src/commands/change/op.rs (0), crates/vibe-requirements/src/change/op.rs (0), crates/vibe-requirements/src/change/op/pin.rs (0), crates/vibe-cli/tests/foundation_op_pin.rs (0), crates/vibe-core/src/manifest/change/delta/pin.rs (165). Keep src files under 600 lines; maximum 500 changed lines. No production unwrap/expect in gated crates; start each new Rust module with specmark::scope! at the first fact above, annotate public functions with #[spec(implements = URI)] and tests with verifies. Compiled doctests for public lib.rs items and public traits; cargo fmt, clippy -D warnings; lead regenerates specmap.json.

**Tests and steps.**
1. Add --pin to ChangeOpCommon (propagate to append). While lock held, validate assembled manifest/payload, read current documents including new target; use pin_report(change, std::slice::from_ref(&op), &docs, false). Convert its single after value to DeltaPin {operation:&op.id, base}, call plan_delta_pins on the full candidate text with just that pin; use plan.after as the only manifest staged for publication. For absent observation use empty slice and keep warning; do not write base="". Derive wire operation row by re-reading final in-memory candidate, preserving operation class/key ordering and sorting diagnostic envelopes. Missing live unit -> warning target-missing (except required --from-current); taken add -> warning target-exists; neither becomes a failed append. On contention, payload collision, read or publish error exit 1 with Error/fix; sole report/object even on refusal. No pin flag -> leave all bases untouched.
2. Test foundation_op_append_and_pin across all six classes with UserScratch ephemeral project, local change, live target and absent add target. Start with an unpinned pre-existing op with human comment and immutable payload; assert only new op base changes, bytes of prefix remain identical, add gets absent, other classes get live unit_digest. Include unpinned no-flag control, warning-without-base cases and --from-current refusal. In foundation_atomic_pin_op in the requirements library, run the actual pin and op transactions on independent held contexts with two barriers (entered, release), not a precreated lock or an environment hook. Pause the winning holder immediately before manifest commit: manifest still original, final payload already present if required; after release manifest contains final base, no transient append. Hold lock in one writer and try native pin --refresh and second op in another, then invert with an actual native pin/refresh that has a pending edit holding its own pre-commit hook while op contends. Assert loser returns concurrent-manifest-edit before releasing winner, same payload/preimage and winner lock still present; join winner and verify the sole final manifest. CLI tests in foundation_op_pin cover reports separately. Against both XML and Markdown numbered sources from OP-6 test live replace --pin gets unit_digest, taken add --pin warns without absent, and genuinely absent add gets absent; run native pin and refresh against the same addresses before promoting either PIN fact. Verify all result keys, status, stderr and parse a single JSON document. Fixture target and report example below.
```text
{"protocol":"vibe-change-op/1","change":"local-demo","operation":{"id":"op-002","class":"add","target":"spec://local.demo/demo/rules#B","parent":"spec://local.demo/demo/rules","base":"absent","payload":"payload/op-002.xml"},"diagnostics":[]}
```
3. Change only the start-tag status from spec/done to impl/done on `PROP-086#CHANGE-OP-COMMAND`, `PROP-086#CHANGE-OP-CAS`, `PROP-086#CHANGE-OP-PIN`, `PROP-086#CHANGE-OP-REPORT`, `PROP-086#FOUNDATION-CODES`, `PROP-080#FRESHNESS-DEFAULT-IS-NOT-FRESH`, `PROP-080#PIN-COMMAND` in the listed PROP files.

**Not in this entry.** Pinning old operations, a second manifest rename, implicit refresh or checking fold state.

Entries that write `vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml`, `crates/vibe-cli/src/cli/change/op.rs`, `crates/vibe-cli/src/commands/change/op.rs`, `crates/vibe-requirements/src/change/op.rs`, `crates/vibe-requirements/src/change/op/pin.rs`, `crates/vibe-cli/tests/foundation_op_pin.rs`, `vibevm/vibespecs/common/PROP-086-native-sdd-foundation.xml`, `crates/vibe-core/src/manifest/change/delta/pin.rs` run one after another.
