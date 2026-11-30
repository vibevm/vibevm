# POLY-OPENSPEC-ARCHIVE-2

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** Lowering a capability spec with the recipe `openspec/2.2` appends, last in its `Requirements` section (or last at the top level when it has none) and sorted by id, one tombstone per old requirement name that the archived changes renamed or removed, replayed in archive order: a section with the old id, key and title, no kind, whose only child is a `void` status naming the new id (`#<id>`) for a rename or carrying the reason for a removal; a name whose id a live section has gets none.

**Write.** `crates/vibe-dialect/src/openspec/mod.rs`, `crates/vibe-dialect/src/openspec/archive.rs`, `crates/vibe-dialect/tests/openspec_tombstones.rs` (new), `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml`, `vibevm/vibespecs/common/PROP-079-dialect-names-and-addresses.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-dialect --test openspec_tombstones`

**Depends on.** POLY-OPENSPEC-ARCHIVE-1

**Read first.**
- `crates/vibe-dialect/src/openspec/archive.rs` (ARCHIVE-1); `openspec/mod.rs`: `lower` (the baseline documents are converted to `LoweredDocument`s after the archived changes are lowered), `BaselineDocument` in `baseline.rs`.
- `crates/vibe-dialect/src/recipe.rs`: `LoweredChange`, `LoweredOperation` (`class`, `document`, `target`, `to_key`, `reason`), `Space`.
- `crates/vibe-specdoc/src/doc.rs`: `SpecDoc`, `Section`, `StatusEl { stage, state, action, actionstage, audience, comment, r#ref }` (`stage: progress_core::model::Stage`, `state: progress_core::model::State`, `audience: Vec<Audience>`); `crates/progress-core/src/model.rs`: `Stage::Spec`, `State::Void`; `crates/vibe-specdoc/src/xml_support.rs`: `status_from_attrs` (a status `comment` or `ref` holding `"`, CR or LF is refused by the reader; `ref` is not parsed as an address, so `#Session_timeout` reads back).
- `crates/vibe-specdoc/src/names.rs`: `encode_title`, `decode_title`.
- `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml` section `<archive>`: ARCHIVE-ORDER, TOMBSTONES-FROM-ARCHIVE, TOMBSTONE-SECTIONS and the example after it; REQUIREMENTS-SECTION in `<baseline>`; `PROP-079-dialect-names-and-addresses.xml` section `<tombstones>`.

**Spec.** spec://org.vibevm.core/vibevm/common/PROP-082#ARCHIVE-ORDER, spec://org.vibevm.core/vibevm/common/PROP-082#TOMBSTONES-FROM-ARCHIVE, spec://org.vibevm.core/vibevm/common/PROP-082#REQUIREMENTS-SECTION, spec://org.vibevm.core/vibevm/common/PROP-082#TOMBSTONE-SECTIONS, spec://org.vibevm.core/vibevm/common/PROP-079#TOMBSTONE-FORM, spec://org.vibevm.core/vibevm/common/PROP-079#TOMBSTONE-RENAME-THEN-REMOVAL, spec://org.vibevm.core/vibevm/common/PROP-079#TOMBSTONE-LIVE-UNIT-WINS, spec://org.vibevm.core/vibevm/common/PROP-079#TOMBSTONE-PLACEMENT, spec://org.vibevm.core/vibevm/common/PROP-079#TOMBSTONE-CHILDREN-NOT-COVERED, spec://org.vibevm.core/vibevm/common/PROP-079#TOMBSTONE-IS-DERIVED. Status: ARCHIVE-ORDER, TOMBSTONES-FROM-ARCHIVE and REQUIREMENTS-SECTION of PROP-082 and the six PROP-079 facts named become impl/done in this entry (step 6). Three facts stay spec/done. TOMBSTONE-SECTIONS (PROP-082): its text still gives a rename tombstone the `ref` `<doc>#<encode_title(b)>` and a removal tombstone the reason verbatim, while the planner decided `#<id>` (PROP-079 TOMBSTONE-RENAME as amended) and this entry replaces `"` in the reason; the planner amends that text. TOMBSTONE-RENAME (PROP-079): its other half, every reader resolving `#<id>` against the tombstone's own document, is the work of POLY-LINK-STATE. TOMBSTONE-REMOVAL (PROP-079): a reason holding `"` is not carried verbatim, and a removal that names an heir exists only in a native fold (POLY-OVERLAY).

**Decisions already made.**
- The `ref` of a rename tombstone is `#` followed by `encode_title(b)`: the heir is in the same document, and a lowered document always names such an heir in this short form, because a recipe knows neither the coordinate nor the mount (planner decision of 2026-11-30, PROP-079 TOMBSTONE-RENAME as amended, PROP-081 RECIPE-TYPES). Every reader resolves `#<id>` against the address of the tombstone's own document (POLY-LINK-STATE-1); this entry writes no full address.
- The `comment` of a removal tombstone is the reason with every `"` replaced by `'`, because the XML reader refuses a status attribute holding `"` (`status_from_attrs`), and every lowered document must read back equal (PROP-081 LOWERED-DOCUMENT-ROUND-TRIP). A reason holds no CR or LF (DELTA-REMOVED collapses whitespace). This replacement is an open question for the planner (TOMBSTONE-SECTIONS and TOMBSTONE-REMOVAL ask for the reason itself); it is the default until the planner answers.
- The void status is built directly (planner decision of 2026-11-30: `vibe-dialect` depends on `progress-core`; POLY-DIALECT-CRATE-1 declares `progress-core.workspace = true`, so this entry edits no `Cargo.toml`). `archive.rs` imports `use progress_core::model::{Stage, State};` and `use vibe_specdoc::doc::{Section, SpecDoc, StatusEl};` and has the private function
  ```rust
  /// The only child of a tombstone: stage `spec`, state `void` (PROP-079 TOMBSTONE-FORM).
  fn tombstone_status(comment: Option<String>, heir: Option<String>) -> StatusEl {
      StatusEl {
          stage: Stage::Spec,
          state: State::Void,
          action: None,
          actionstage: None,
          audience: Vec::new(),
          comment,
          r#ref: heir,
      }
  }
  ```
  No XML template is parsed and production code calls no `from_xml`.
- New public items in `archive.rs`:
  - `#[derive(Debug, Clone, PartialEq, Eq)] pub enum Fate { RenamedTo(String), Removed(Option<String>) }`.
  - `pub fn fates(capability: &str, changes: &[LoweredChange]) -> BTreeMap<String, Fate>`, with `#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#TOMBSTONES-FROM-ARCHIVE")]`: the changes of space `Closed` in byte order of their names (ARCHIVE-ORDER); in each, first its `Rename` operations with `document == capability` in their order, then its `Remove` operations with that document in their order. The old name of an operation is `decode_title(&op.target)` (an operation whose target does not decode is skipped). A rename from `a` to `b` (`b` is `to_key`): every name whose fate is `RenamedTo(a)` gets `RenamedTo(b)`, and `a` gets `RenamedTo(b)`. A remove of `a` with reason `r`: every name whose fate is `RenamedTo(a)`, and `a`, get `Removed(r)`. Other classes change nothing.
  - `pub fn add_tombstones(doc: &mut SpecDoc, fates: &BTreeMap<String, Fate>)`, with `#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#TOMBSTONE-SECTIONS")]`: for every name with a fate, `id = encode_title(name)` (a refused name gives nothing); a name whose id is already the id of a section of the document, at any depth, gives nothing (TOMBSTONE-LIVE-UNIT-WINS). Each tombstone is `Section { id: Some(id), title: name, key: Some(name), status: Some(tombstone_status(comment, heir)), ..Default::default() }`: for `RenamedTo(b)` the heir `format!("#{}", encode_title(b))` (none when `b` is refused) and no comment; for `Removed(r)` no heir and the comment `r` with `"` replaced by `'`. The tombstones are sorted by id in byte order and appended to the `sections` of the top-level section whose id is `Requirements`, or, when there is none, to `doc.sections`.
- `openspec/mod.rs`: directly before the baseline documents are converted, `for document in &mut baseline { let fates = archive::fates(&document.capability, &lowered.changes); archive::add_tombstones(&mut document.spec.doc, &fates); }` (variable names as in the existing code). Only baseline documents get tombstones; `units` stay as they are (a tombstone has no `UnitOrigin`).
- Gates: no `unwrap`/`expect` in production code; `archive.rs` ends near 250 lines, `openspec_tombstones.rs` near 200; no file over 600. `cargo test -p vibe-dialect` stays green. `cargo clippy -p vibe-dialect --all-targets -- -D warnings` and `cargo fmt --all --check` must pass. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Add `Fate`, `fates`, `add_tombstones` and `tombstone_status` to `archive.rs`; wire them into `lower`.
2. Create `crates/vibe-dialect/tests/openspec_tombstones.rs` starting with `//! Tombstones derived from the archive by the recipe openspec/2.2 (PROP-082 section 6).` and `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#TOMBSTONES-FROM-ARCHIVE");`, with the helpers of `openspec_deltas.rs`. `SESSION_RENAMED` is the 21-line `SESSION` constant with its line 9 reading `### Requirement: Session timeout`.
3. Test `tombstones_follow_the_archive`: lower `[("specs/session/spec.md", SESSION_RENAMED), ("specs/auth/spec.md", "# Auth\n\n## Purpose\n\nAuthentication keeps track of who the user is across every request.\n"), ("changes/archive/2026-01-01-early/specs/session/spec.md", "## REMOVED Requirements\n### Requirement: Session timeout\n**Reason**: An older requirement of this name.\n"), ("changes/archive/2026-11-30-rename-idle-timeout/specs/session/spec.md", "## RENAMED Requirements\n- FROM: `### Requirement: Idle timeout`\n- TO: `### Requirement: Session timeout`\n"), ("changes/archive/2026-12-01-retire/specs/session/spec.md", "## REMOVED Requirements\n### Requirement: Legacy grace\n**Reason**: Replaced by \"Session timeout\".\n### Requirement: Remember me\n"), ("changes/archive/2026-12-02-chain/specs/session/spec.md", "## RENAMED Requirements\n- FROM: ### Requirement: Old name\n- TO: ### Requirement: Older name\n"), ("changes/archive/2026-12-03-chain/specs/session/spec.md", "## RENAMED Requirements\n- FROM: ### Requirement: Older name\n- TO: ### Requirement: Session timeout\n"), ("changes/archive/2026-12-04-auth/specs/auth/spec.md", "## RENAMED Requirements\n- FROM: ### Requirement: Token\n- TO: ### Requirement: Session token\n"), ("changes/archive/2026-12-05-auth/specs/auth/spec.md", "## REMOVED Requirements\n### Requirement: Session token\n**Reason**: No tokens any more.\n")]`. `to_xml` of the document `session` equals exactly (one final LF; `&apos;` is how the writer escapes `'` in an attribute), and it reads back equal with `from_xml`:
   ```
   <?xml version="1.0" encoding="UTF-8"?>
   <spec xmlns="https://vibevm.org/spec/1">
     <title>Session</title>
     <Purpose title="Purpose" label="openspec:purpose">
       <p>Sessions keep a user signed in between requests and end when the user is away.</p>
     </Purpose>
     <Requirements title="Requirements">
       <Session_timeout title="Session timeout" kind="req" key="Session timeout">
         <p>The system SHALL end a session after 15 minutes without activity.</p>
         <Session_timeout-s-Active_session_is_kept title="Active session is kept" kind="scenario" key="Active session is kept">
           <list ordered="false">
             <item>**WHEN** a request arrives within 15 minutes</item>
             <item>**THEN** the session stays open</item>
           </list>
         </Session_timeout-s-Active_session_is_kept>
         <Session_timeout-s-Session_ends_when_idle title="Session ends when idle" kind="scenario" key="Session ends when idle">
           <list ordered="false">
             <item>**WHEN** no request arrives for 15 minutes</item>
             <item>**THEN** the session is closed</item>
           </list>
         </Session_timeout-s-Session_ends_when_idle>
       </Session_timeout>
       <Idle_timeout title="Idle timeout" key="Idle timeout">
         <status stage="spec" state="void" ref="#Session_timeout"/>
       </Idle_timeout>
       <Legacy_grace title="Legacy grace" key="Legacy grace">
         <status stage="spec" state="void" comment="Replaced by &apos;Session timeout&apos;."/>
       </Legacy_grace>
       <Old_name title="Old name" key="Old name">
         <status stage="spec" state="void" ref="#Session_timeout"/>
       </Old_name>
       <Older_name title="Older name" key="Older name">
         <status stage="spec" state="void" ref="#Session_timeout"/>
       </Older_name>
       <Remember_me title="Remember me" key="Remember me">
         <status stage="spec" state="void"/>
       </Remember_me>
     </Requirements>
   </spec>
   ```
   Its `units` are still `[("Purpose", 3, 5), ("Requirements", 7, 21), ("Session_timeout", 9, 21), ("Session_timeout-s-Active_session_is_kept", 13, 16), ("Session_timeout-s-Session_ends_when_idle", 18, 21)]`. `to_xml` of the document `auth` equals exactly (one final LF):
   ```
   <?xml version="1.0" encoding="UTF-8"?>
   <spec xmlns="https://vibevm.org/spec/1">
     <title>Auth</title>
     <Purpose title="Purpose" label="openspec:purpose">
       <p>Authentication keeps track of who the user is across every request.</p>
     </Purpose>
     <Session_token title="Session token" key="Session token">
       <status stage="spec" state="void" comment="No tokens any more."/>
     </Session_token>
     <Token title="Token" key="Token">
       <status stage="spec" state="void" comment="No tokens any more."/>
     </Token>
   </spec>
   ```
   The closed document `changes/archive/2026-11-30-rename-idle-timeout/session` has no section.
4. Test `fates_replay_in_archive_order`: through `vibe_dialect::openspec::archive::fates` on the `changes` of the same lowering: for `session` the map is `{"Idle timeout": RenamedTo("Session timeout"), "Legacy grace": Removed(Some("Replaced by \"Session timeout\".")), "Old name": RenamedTo("Session timeout"), "Older name": RenamedTo("Session timeout"), "Remember me": Removed(None), "Session timeout": Removed(Some("An older requirement of this name."))}`; for `auth` it is `{"Session token": Removed(Some("No tokens any more.")), "Token": Removed(Some("No tokens any more."))}`.
5. Run the check, `cargo test -p vibe-dialect`, `cargo clippy -p vibe-dialect --all-targets -- -D warnings` and `cargo fmt --all --check`.
6. In `PROP-082-openspec-dialect.xml` replace `status="spec/done"` by `status="impl/done"` in the opening tags of exactly `ARCHIVE-ORDER`, `TOMBSTONES-FROM-ARCHIVE`, `REQUIREMENTS-SECTION`; in `PROP-079-dialect-names-and-addresses.xml` in exactly `TOMBSTONE-FORM`, `TOMBSTONE-RENAME-THEN-REMOVAL`, `TOMBSTONE-LIVE-UNIT-WINS`, `TOMBSTONE-PLACEMENT`, `TOMBSTONE-CHILDREN-NOT-COVERED`, `TOMBSTONE-IS-DERIVED` (each reads `<NAME fact="true" status="spec/done">`). Change no other byte.

**Not in this entry.** Completing `#<id>` into a full address (a reader's job, POLY-LINK), tombstones of scenarios (TOMBSTONE-CHILDREN-NOT-COVERED), tombstones written by a native fold (POLY-OVERLAY), heirs of removals (OPEN-REMOVAL-HEIR), and any change of the text of TOMBSTONE-SECTIONS, TOMBSTONE-RENAME or TOMBSTONE-REMOVAL.

Entries that write `crates/vibe-dialect/src/openspec/mod.rs`, `crates/vibe-dialect/src/openspec/archive.rs`, `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml` or `vibevm/vibespecs/common/PROP-079-dialect-names-and-addresses.xml` run one after another.
