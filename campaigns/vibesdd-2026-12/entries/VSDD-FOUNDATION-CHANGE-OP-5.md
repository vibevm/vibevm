# VSDD-FOUNDATION-CHANGE-OP-5

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Native delta writers can read and recheck a selected change through the same held directory that will own their lock.

**Write.** `crates/vibe-requirements/src/change/read.rs`, `crates/vibe-requirements/src/change/model.rs`, `crates/vibe-requirements/src/change/model/held.rs`, `crates/vibe-requirements/src/change/mod.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-requirements --lib foundation_held_change_reader`

**Depends on.** `VSDD-FOUNDATION-LOCAL-CHANGE-3`

**Read first.**
- `crates/vibe-requirements/src/change/read.rs`: context, inputs and read_saved_change; reuse the declaration parser from LOCAL-CHANGE-3.
- `crates/vibe-requirements/src/change/model.rs`: read_change_model and read_payload reopen via node-relative names.
- `crates/vibe-safefs/src/file/source_read.rs`: Project::read_source_observation_in; `crates/vibe-safefs/src/project/pinned.rs`: identity and open_child_checked.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-CAS`. No status change.

**Decisions already made.**
- Keep the existing read-only entry points. Factor shared parsing/identity calculation; no second payload or change grammar. Baseline file lines (0 = new): crates/vibe-requirements/src/change/read.rs (162), crates/vibe-requirements/src/change/model.rs (225), crates/vibe-requirements/src/change/model/held.rs (0), crates/vibe-requirements/src/change/mod.rs (100). Under 500 changed lines, each src file under 600. Use specmark::scope!, spec implementation/test markers, compiled examples on public types/functions and no production unwrap/expect; cargo fmt and clippy -D warnings. Lead regenerates specmap.json.

**Tests and steps.**
1. Add a held change context: open the selected node once, derive the trusted ChangeContext from its manifest and selected.selected.as_str(), validate ChangeId and hold the existing change directory and ancestor identities. Construction reads no change.toml, role document, delta or payload. Expose a borrowed directory for exclusive lock acquisition, then a model-read method on this same context.
2. Read change.toml, role inputs, optional delta.toml and payloads relative to that held directory; retain delta absence distinctly from empty bytes. Use the logical node-relative directory for schema validation but never reopen a change input by that spelling. Immediately before publication (including the no-edit branch), walk from the original node anchor, compare directory/ancestor identities and compare delta preimage including absence, bytes and regular-file identity. Rebinding or drift refuses with no publication in either directory. This is a bounded cooperative check, not atomic CAS against an adversary.
3. In foundation_held_change_reader build valid change A and unrelated B. After holding A, move A aside and put B in its former location; a read either refuses drift or reads A only, never B. Publication recheck must refuse even if B has copied manifest/delta bytes. Check same-dir delta drift and absent→present drift independently; compare both directories’ bytes. Use a held-context test seam for deterministic rebinding on hosts that permit it and exercise the identity-mismatch branch by injected witness otherwise.
```text
change.toml
intent.md
acceptance.md
delta.toml
payload/op-001.xml
```

**Not in this entry.** Creating a lock, changing pin CLI behavior or operation authoring.

Entries that write `crates/vibe-requirements/src/change/read.rs`, `crates/vibe-requirements/src/change/model.rs`, `crates/vibe-requirements/src/change/model/held.rs`, `crates/vibe-requirements/src/change/mod.rs` run one after another.
