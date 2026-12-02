# VSDD-FOUNDATION-CHANGE-OP-3

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Add, retext and replace each publish exactly one canonical payload with the appended operation or leave neither behind.

**Write.** `crates/vibe-cli/src/cli/change/op.rs`, `crates/vibe-cli/src/commands/change/op.rs`, `crates/vibe-requirements/src/change/op.rs`, `crates/vibe-requirements/src/change/op/payload.rs`, `crates/vibe-cli/tests/foundation_op_payload.rs`, `vibevm/vibespecs/common/PROP-086-native-sdd-foundation.xml`, `crates/vibe-requirements/src/change/model.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test foundation_op_payload foundation_payload_classes && bash tools/cargo-test-ran.sh -p vibe-requirements --lib foundation_payload_transaction`

**Depends on.** `VSDD-FOUNDATION-CHANGE-OP-2`, `VSDD-FOUNDATION-CHANGE-OP-6`, `VSDD-SPECDOC5-GRAMMAR`

**Read first.**
- `crates/vibe-cli/src/cli/change/op.rs`: ChangeOpCommon.
- `crates/vibe-requirements/src/change/op.rs`: append_locked.
- `crates/vibe-specdoc/src/doc.rs`: Section, Unit, BlockNode::plain.
- `crates/vibe-specdoc/src/doc/unit.rs`: UnitKind, is_unit_key, is_unit_label, RelationVerb, Relation.
- `crates/vibe-requirements/src/change/model/documents.rs`: read_documents collects only model.operations.
- `crates/vibe-requirements/src/change/model.rs`: live_unit and read_payload.
- `crates/vibe-safefs/src/file/staged.rs`: owned publication receipts.
- `crates/vibe-core/src/manifest/change/delta.rs`: DELTA-PAYLOAD and Operation.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-ADD`, `spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-RETEXT`, `spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-REPLACE`, `spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-PAYLOAD-AND-OPID`, `spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-CAS`. Status: `PROP-086#CHANGE-OP-ADD`, `PROP-086#CHANGE-OP-RETEXT`, `PROP-086#CHANGE-OP-REPLACE`, `PROP-086#CHANGE-OP-PAYLOAD-AND-OPID` becomes impl/done in this entry.

**Decisions already made.**
- Use PayloadInput enum Add/Retext/Replace supplying title, kind, key, ordered labels/relations, body or parsed payload as required; extend append call with Option<PayloadInput>. Require kind from UnitKind::parse (all six); is_unit_key, is_unit_label per token; labels Vec<String>, never multiple XML attributes. Parse relates via split_once(=), RelationVerb::parse, spec URI with nonempty fragment; preserve order and duplicates. Generate one paragraph per nonempty blank-line-delimited body paragraph using BlockNode::plain(Block::Paragraph(Unit {fact:None,text})); no raw XML interpolation. Missing body -> empty blocks. Normalize CRLF before splitting. --body-file and --payload-file are read-only UTF-8 input files, not write destinations.
- Baseline file lines (0 = new): crates/vibe-cli/src/cli/change/op.rs (0), crates/vibe-cli/src/commands/change/op.rs (0), crates/vibe-requirements/src/change/op.rs (0), crates/vibe-requirements/src/change/op/payload.rs (0), crates/vibe-cli/tests/foundation_op_payload.rs (0), crates/vibe-requirements/src/change/model.rs (225). Keep src files under 600 lines; maximum 500 changed lines. No production unwrap/expect in gated crates; start each new Rust module with specmark::scope! at the first fact above, annotate public functions with #[spec(implements = URI)] and tests with verifies. Compiled doctests for public lib.rs items and public traits; cargo fmt, clippy -D warnings; lead regenerates specmap.json.

**Tests and steps.**
1. Add typed add (--target --parent --title required; optional --kind --key repeat --label, --body or --body-file, repeat --relates); retext (target + optional body alternative only); replace (target, --from-current, optional title/kind/key/labels and body alternative or --payload-file). Reject combining --payload-file with any other payload flag including --from-current, or multiple body sources. --from-current obtains a live unit by reading the candidate operation target, not just pre-existing model.operations: include new op in an in-memory model before OP-6’s shared physical-source read_documents; do not reconstruct a filename from the address. Missing/tombstone -> Error target-missing with fix "select a live target or omit --from-current". Clone complete unit; overlay only explicitly supplied fields; body replaces only blocks, labels replace old vector. Blank replace without current uses empty title, id=target fragment. Retext has only id, empty title/body or specified blocks; no children or metadata. Factor the retained-byte validator from model.rs::read_payload and call it on file input before staging. Refuse document status, nonempty preamble, zero or multiple sections, mismatched id and class-invalid shape; optional document title is allowed and replace preserves nested children. Write as SpecDoc with title/status None, no preamble, sections=[unit] through to_xml.
2. Derive payload path from allocated operation ID, not numeric suffix: payload/op-001.xml. Under guard preflight single final filename; any occupant incl byte-identical orphan -> target-exists. Prepare complete manifest and payload exclusively before publication; final preimage recheck, commit_new payload, retain receipt until single manifest commit. An uncommitted payload is an owned staging file under the delta guard (PROP-086#CHANGE-OP-CAS). If the manifest was not published, remove only that still-owned payload using retained identity and a bounded held-directory recheck (file/owned.rs, proof.rs), then only a proved empty directory created here; do not infer ownership of a foreign name from matching bytes. Distinguish an error carrying a published manifest receipt: a referenced payload must not be rolled back. Foreign/moved files, symlinks, orphan and old manifest remain untouched. Include a deterministic private before-manifest-commit callback for rollback tests. No intermediate manifest publication.
3. Test foundation_payload_classes with UserScratch local project, baseline XML below. Add --label a:b --label c:d --label a:b and two ordered --relates; inspect exact single label attribute plus parsed vector. Assert no and one label retain pre-/5 bytes and digests (existing zero/one writer), check retext --body-file preserves fold metadata and children, replace --from-current overrides body but keeps child, file replace validates whole subtree, and missing target has target-missing. CLI cases cover same-byte orphan collision and each payload-file refusal above with snapshot unchanged, plus allowed document title. For both numbered XML and Markdown created by spec new, replace --from-current via its canonical address must clone the actual live section (compare unit_digest before overrides). In foundation_payload_transaction library tests beside append_locked invoke the real private callback between payload and manifest publication: force refusal, assert retained preimage and owned cleanup, swap a same-byte foreign payload and prove it survives. Assert a still-owned uncommitted payload is removed under the guard, a foreign same-byte occupant is retained, and any actual cleanup I/O failure names the residue rather than claiming removal. Losing writer never removes the held lock. Split test functions with shared prefix foundation_payload_classes.
```text
<spec xmlns="https://vibevm.org/spec/1"><title id="root">Rules</title><section id="A" title="Alpha" kind="req"><section id="CHILD" title="Child" kind="scenario"></section></section></spec>
label="a:b c:d a:b"
payload/op-001.xml
```
4. Change only the start-tag status from spec/done to impl/done on `PROP-086#CHANGE-OP-ADD`, `PROP-086#CHANGE-OP-RETEXT`, `PROP-086#CHANGE-OP-REPLACE`, `PROP-086#CHANGE-OP-PAYLOAD-AND-OPID` in the listed PROP files.

**Not in this entry.** Explicit pinning, changing fold applicability rules or introducing an XML label writer.

Entries that write `crates/vibe-cli/src/cli/change/op.rs`, `crates/vibe-cli/src/commands/change/op.rs`, `crates/vibe-requirements/src/change/op.rs`, `crates/vibe-requirements/src/change/op/payload.rs`, `crates/vibe-cli/tests/foundation_op_payload.rs`, `vibevm/vibespecs/common/PROP-086-native-sdd-foundation.xml`, `crates/vibe-requirements/src/change/model.rs` run one after another.
