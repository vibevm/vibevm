# VSDD-FOUNDATION-CHANGE-OP-2

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** The op command appends one form-validated payload-free remove, rename or move and reports only its present fields.

**Write.** `crates/vibe-core/src/manifest/change/delta/author.rs`, `crates/vibe-core/src/manifest/change/delta.rs`, `crates/vibe-core/src/manifest/change/mod.rs`, `crates/vibe-requirements/src/change/mod.rs`, `crates/vibe-requirements/src/change/op.rs`, `crates/vibe-cli/src/cli/change.rs`, `crates/vibe-cli/src/cli/change/op.rs`, `crates/vibe-cli/src/commands/change/mod.rs`, `crates/vibe-cli/src/commands/change/op.rs`, `crates/vibe-cli/tests/foundation_change_op.rs`, `vibevm/vibespecs/common/PROP-086-native-sdd-foundation.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test foundation_change_op foundation_op_structural`

**Depends on.** `VSDD-FOUNDATION-CHANGE-OP-1`, `VSDD-FOUNDATION-LOCAL-CHANGE-2`

**Read first.**
- `crates/vibe-core/src/manifest/change/delta.rs`: Operation, BasePin, ChangeDelta::parse_str.
- `crates/vibe-cli/src/cli/change.rs`: ChangeSubcommand.
- `crates/vibe-cli/src/commands/change/mod.rs`: run and selected.
- `crates/vibe-cli/src/commands/change/pin.rs`: guarded native branch from preceding entry.
- `crates/vibe-requirements/src/change/model.rs`: read_change_model and ChangeModel.
- `crates/vibe-safefs/src/file/staged.rs`: prepare_in, commit_new and commit_replace.
- `crates/vibe-requirements/src/change/mod.rs`: change reexports.
- `crates/vibe-dialect/src/diagnostic.rs`: sort_diagnostics.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-PAYLOAD-AND-OPID`, `spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-REMOVE`, `spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-RENAME`, `spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-MOVE`, `spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-REPORT`. Status: `PROP-086#CHANGE-OP-REMOVE`, `PROP-086#CHANGE-OP-RENAME`, `PROP-086#CHANGE-OP-MOVE` becomes impl/done in this entry.

**Decisions already made.**
- Serialize the ordered serde struct directly (serde_json::to_string_pretty and one stdout write). Context::emit_json stamps extra envelope keys and is not suitable for this closed wire report.
- One core pure API append_delta_operation(before: Option<&str>, change: &ChangeManifest, op: &Operation) -> Result<String,DeltaError> inserts one operation and validates the whole candidate with ChangeDelta::parse_str. Inspect toml_edit spans, never reserialize the incumbent. For absent key or array-of-tables append a new [[operation]] block; for a root operation array insert a TOML-escaped inline table before its closing bracket, accounting for an empty array, existing elements, optional trailing comma and comments. Insert separators outside comments, not inside quoted text. Preserve every preimage byte outside the insertions and preserve whether an existing file ends in LF. Start an absent delta with schema = 1. No base on unpinned operations. Use change reexports because delta and pin modules currently private. No fork of key/target validation. Scope additional I/O in vibe_requirements::change::op; CLI parses, selects workspace, renders.
- Baseline file lines (0 = new): crates/vibe-core/src/manifest/change/delta/author.rs (0), crates/vibe-core/src/manifest/change/delta.rs (563), crates/vibe-core/src/manifest/change/mod.rs (422), crates/vibe-requirements/src/change/mod.rs (100), crates/vibe-requirements/src/change/op.rs (0), crates/vibe-cli/src/cli/change.rs (58), crates/vibe-cli/src/cli/change/op.rs (0), crates/vibe-cli/src/commands/change/mod.rs (200), crates/vibe-cli/src/commands/change/op.rs (0), crates/vibe-cli/tests/foundation_change_op.rs (0). Keep src files under 600 lines; maximum 500 changed lines. No production unwrap/expect in gated crates; start each new Rust module with specmark::scope! at the first fact above, annotate public functions with #[spec(implements = URI)] and tests with verifies. Compiled doctests for public lib.rs items and public traits; cargo fmt, clippy -D warnings; lead regenerates specmap.json.

**Tests and steps.**
1. Add ChangeSubcommand::Op(ChangeOpArgs) with typed nested structural verbs. Put --change REQUIRED, --op-id optional, --path default dot on each subcommand via flattened ChangeOpCommon. Global --json remains global. remove: --target required plus optional reason, heir; rename: --target and --to-key required (no --to-title); move: --target, --parent required, may be fragmentless same document. No state/fold checks. Route in exhaustive commands/change/mod.rs; top-level Change already has progress fallback.
2. Implement op::append(selected:&SelectedWorkspace,id:&str,explicit:Option<&str>,op:Operation) -> ChangeOpReport with operation id initially empty. Resolve native id only, acquire same change lock before reading source model; use OP-5’s held reader, retain original delta_text and recheck the same held directory identity before publish. Allocate the smallest unused positive decimal N, pad to min width 3 incl op-1000+, not max+1. Validate explicit id through candidate reader; duplicate maps to target-exists (message includes duplicate-id), invalid form unsupported-construct with underlying reason. Write only under held change. Prepare full manifest; recheck preimage including absence then commit_new for absent, commit_replace for present. Drift/contention diagnostics and fix match native pin. Keep locked helper append_locked for later payload/--pin extension; never mint a second guard.
3. ChangeOpReport derives Serialize with protocol, change, operation, diagnostics in order. Operation is an object containing id,class,target,parent,base,to_key,reason,heir,payload only when present, class lowercase, base via as_wire(). A refusal before a validated op exists emits operation={} and exactly one Error with actionable fix; later refusal may include validated candidate fields. No JTD/registry. Text success prints operation id, errors on stderr. JSON no extra output, exit 1 on error.
4. Test foundation_op_structural using isolated UserScratch fresh local change from preceding entry. Starting absent delta, run each command with ops specified below, read back via real model, check field omissions and no payload dir. Snapshot before invalid id, duplicate --op-id, cross-coordinate target, cross-doc move, unknown --to-title, bad heir and contended op. Include operation = [], a nonempty inline-table array, multiline array with comments and trailing comma, and an array-of-tables with/without final LF. Assert unchanged existing token slices/comments, matching EOF-newline state, one appended operation, and reparsed row order. Force hole op-002 and a preloaded 001..999 sequence to observe reuse and op-1000 without shelling out 999 times.
```text
remove --target spec://local.demo/demo/rules#A --reason obsolete --heir spec://local.demo/demo/rules#B
rename --target spec://local.demo/demo/rules#C --to-key NEW
move --target spec://local.demo/demo/rules#D --parent spec://local.demo/demo/rules
```
5. Change only the start-tag status from spec/done to impl/done on `PROP-086#CHANGE-OP-REMOVE`, `PROP-086#CHANGE-OP-RENAME`, `PROP-086#CHANGE-OP-MOVE` in the listed PROP files.

**Not in this entry.** Payload classes and explicit pinning.

Entries that write `crates/vibe-core/src/manifest/change/delta/author.rs`, `crates/vibe-core/src/manifest/change/delta.rs`, `crates/vibe-core/src/manifest/change/mod.rs`, `crates/vibe-requirements/src/change/mod.rs`, `crates/vibe-requirements/src/change/op.rs`, `crates/vibe-cli/src/cli/change.rs`, `crates/vibe-cli/src/cli/change/op.rs`, `crates/vibe-cli/src/commands/change/mod.rs`, `crates/vibe-cli/src/commands/change/op.rs`, `crates/vibe-cli/tests/foundation_change_op.rs`, `vibevm/vibespecs/common/PROP-086-native-sdd-foundation.xml` run one after another.
