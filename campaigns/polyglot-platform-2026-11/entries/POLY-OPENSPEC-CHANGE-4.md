# POLY-OPENSPEC-CHANGE-4

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** Every entry of a REMOVED section (a requirement header or a bullet naming one, with its optional `**Reason**:` line) becomes a `remove` operation and every FROM/TO pair of a RENAMED section becomes a `rename` operation with its `to_key`, in the source order of the entries and ordered by capability path across delta specs; an unpaired FROM or TO line is an Error `unsupported-construct`, and a name repeated within REMOVED, FROM or TO names is an Error `duplicate-key` that gives no operation.

**Write.** `crates/vibe-dialect/src/openspec/change/delta.rs`, `crates/vibe-dialect/tests/openspec_removals.rs` (new), `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-dialect --test openspec_removals`

**Depends on.** POLY-OPENSPEC-CHANGE-3

**Read first.**
- `crates/vibe-dialect/src/openspec/change/delta.rs` (CHANGE-3): `read_delta_spec` and its walk over the sections, `DeltaKind`, `DeltaEntry`, `EntryKind`, `operation_id`, the invalid-key and duplicate-key messages.
- `crates/vibe-dialect/src/openspec/lex.rs`: `Lexed::requirement_header`, `heading_title`; `baseline/requirement.rs`: `last_text_line`; `openspec/mod.rs`: `diagnostic`.
- `crates/vibe-dialect/tests/openspec_deltas.rs` (CHANGE-3): the test helpers to copy.
- `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml` section `<deltas>`: DELTA-REMOVED, DELTA-RENAMED, DELTA-OPERATION-IDS, DELTA-OPERATION-ORDER, OPERATION-FIELDS-OF-THIS-EDITION; `<rules>`: RULE-DUPLICATE-KEY, RULE-UNPAIRED-RENAME; `<archive>`: ARCHIVE-ORDER (archives reuse these operations).

**Spec.** spec://org.vibevm.core/vibevm/common/PROP-082#DELTA-REMOVED, spec://org.vibevm.core/vibevm/common/PROP-082#DELTA-RENAMED, spec://org.vibevm.core/vibevm/common/PROP-082#DELTA-OPERATION-IDS, spec://org.vibevm.core/vibevm/common/PROP-082#DELTA-OPERATION-ORDER, spec://org.vibevm.core/vibevm/common/PROP-082#RULE-UNPAIRED-RENAME, spec://org.vibevm.core/vibevm/common/PROP-082#RULE-DUPLICATE-KEY. Status: these six facts become impl/done in this entry (step 6).

**Decisions already made.**
- New public items in `change/delta.rs`:
  - `pub fn captured_name(rest: &str) -> Option<String>`: the tail `\s*(.+?)`?\s*$` of the two patterns below, applied to the text after `Requirement:`. `None` when `rest` is empty. Otherwise let `u` be `rest` with leading and trailing whitespace removed; the capture is `u` without one final `` ` `` when `u` is longer than one character and ends with `` ` ``, else `u` (an all-whitespace `rest` gives the empty capture); the result is `heading_title(capture)`.
  - `pub fn removed_bullet_key(line: &str) -> Option<String>`, the bullet form of DELTA-REMOVED ``^\s*[-*+]\s*`?###\s*Requirement:\s*(.+?)`?\s*$``: optional leading whitespace; one of `-`, `*`, `+`; optional whitespace; an optional `` ` ``; `###`; optional whitespace; `Requirement:` in exactly this case; then `captured_name` of the rest. "Optional whitespace" is zero or more characters for which `char::is_whitespace` is true, the `\s*` of the pattern.
  - `#[derive(Debug, Clone, PartialEq, Eq)] pub enum RenameLine { From(String), To(String) }` and `pub fn renamed_line(line: &str) -> Option<RenameLine>`, the patterns of DELTA-RENAMED: optional leading whitespace; an optional `-`, `*` or `+`; optional whitespace; `FROM:` or `TO:` (exactly this case); optional whitespace; an optional `` ` ``; `###`; optional whitespace; `Requirement:`; then `captured_name` of the rest.
  - `pub fn reason_of(line: &str) -> Option<String>`: `^\*\*Reason\*\*:\s*(.+)$`: the line starts with `**Reason**:`; the rest with leading whitespace removed must not be empty; the result is that text with every run of whitespace replaced by one space and trimmed.
- `read_delta_spec` handles `Removed` and `Renamed` sections in the same walk as CHANGE-3, so the operations of one delta spec stay in the file order of their entries; all REMOVED sections share one set of seen keys, all RENAMED sections one set of FROM names and one of TO names.
- One REMOVED section: its entries are the unmasked lines `i` in `heading + 1..end` with `lexed.requirement_header(i)` (that key) or `removed_bullet_key(line)` (that key). The explanation of an entry is the lines after it up to the next entry or `end`; `last` is `last_text_line(i..next)`. Key checks as for ADDED (CHANGE-3): `Purpose`/`Requirements` or a key `encode_title` refuses give the matching `invalid-key` Error over `i..last` and no operation; a key seen in an earlier REMOVED entry gives the Error `duplicate-key` with `format!("requirement `{k}` is named twice in `{title}`")` over `i..last` and no operation. Otherwise the reason is `reason_of` of the first unmasked explanation line that gives `Some`, and the operation is `LoweredOperation { id: operation_id(OperationClass::Remove, capability, &k), class: OperationClass::Remove, document: capability, target: encode_title(&k), parent: None, base: None, to_key: None, reason, heir: None, payload: None, source, start_line: line i, end_line: last }` with one `DeltaEntry` of kind `Removed` (OPERATION-FIELDS-OF-THIS-EDITION: the entry line and the last line of its explanation that is not blank).
- One RENAMED section: its unmasked lines in order. `From(name)` at line `i`: when a pair is open, its FROM line is unpaired; the pair `(i, name)` opens. `To(name)` at line `i`: when a pair is open, it closes as `(from line, from name, i, name)`; otherwise line `i` is unpaired. At the end of the section an open pair leaves its FROM line unpaired. Every unpaired line gives an Error `unsupported-construct` on that line with the message `this RENAMED line has no partner; a `FROM:` line must be followed by a `TO:` line` (RULE-UNPAIRED-RENAME). A closed pair `(j, f, i, t)`: when `f` or else `t` is `Purpose`/`Requirements` or refused by `encode_title`, the matching `invalid-key` Error for that name over `j..i` and no operation; when `f` equals an earlier FROM name, an Error `duplicate-key` over `j..i` with `format!("requirement `{f}` is named twice in `{title} FROM`")`; when `t` equals an earlier TO name, the same with `format!("requirement `{t}` is named twice in `{title} TO`")`; either duplicate gives no operation (both are reported when both hold). Otherwise `LoweredOperation { id: operation_id(OperationClass::Rename, capability, &f), class: OperationClass::Rename, document: capability, target: encode_title(&f), parent: None, base: None, to_key: Some(t), reason: None, heir: None, payload: None, source, start_line: line j, end_line: line i }` and two `DeltaEntry`s, `RenamedFrom` with `f` and `RenamedTo` with `t`, both over `j..i`. Only a closed pair that gives an operation records its names as seen.
- Lines of these sections that are neither entries nor FROM/TO lines give nothing here (POLY-OPENSPEC-CHANGE-5 reports unapplied content).
- Gates: no `unwrap`/`expect` in production code; `change/delta.rs` ends near 460 lines; `openspec_removals.rs` near 150; no file over 600. `cargo test -p vibe-dialect` stays green. `cargo clippy -p vibe-dialect --all-targets -- -D warnings` and `cargo fmt --all --check` must pass. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Add the four functions and the REMOVED and RENAMED handling to `change/delta.rs`, with `#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#DELTA-REMOVED")]` on `removed_bullet_key` and `reason_of`, and `#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#DELTA-RENAMED")]` on `renamed_line`.
2. Create `crates/vibe-dialect/tests/openspec_removals.rs` starting with `//! REMOVED and RENAMED entries of the recipe openspec/2.2 (PROP-082 section 5).` and `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#DELTA-REMOVED");`, using the same imports and helpers as `openspec_deltas.rs`, the 21-line `SESSION` constant, and the constant `RETIRE` (a raw string, these 19 lines plus one final LF):
   ```
   ## RENAMED Requirements

   - FROM: `### Requirement: Idle timeout`
   - TO: `### Requirement: Session timeout`
   - TO: `### Requirement: Orphan`
   FROM: ### Requirement: Lonely start

   ## REMOVED Requirements

   ### Requirement: Legacy grace
   **Reason**: Replaced by   the idle   timeout.
   - `### Requirement: Old login`
   Some explanation.
   - ### Requirement: Legacy grace

   ## RENAMED Requirements

   * FROM: ### Requirement: Idle timeout
   * TO: ### Requirement: Other name
   ```
3. Test `removals_and_renames_become_operations`: lower `[("specs/session/spec.md", SESSION), ("changes/retire/specs/session/spec.md", RETIRE), ("changes/retire/specs/auth/spec.md", "## REMOVED Requirements\n- `### Requirement: Token`\n")]`. The change `retire` has exactly four operations, in this order, as `(id, class, document, target, to_key, reason, start_line, end_line)`: `("op-remove-38b32f1a2e69", Remove, "auth", "Token", None, None, 2, 2)`, `("op-rename-617b4267f15a", Rename, "session", "Idle_timeout", Some("Session timeout"), None, 3, 4)`, `("op-remove-1234aabb2b39", Remove, "session", "Legacy_grace", None, Some("Replaced by the idle timeout."), 10, 11)`, `("op-remove-08ca750abcc8", Remove, "session", "Old_login", None, None, 12, 13)`; every one has `parent == None`, `heir == None`, `payload == None`, `base == None`. The diagnostics are exactly, in this order, all with file `changes/retire/specs/session/spec.md`: `(Error, "unsupported-construct", 5, 5)` and `(Error, "unsupported-construct", 6, 6)`, both with the message ``this RENAMED line has no partner; a `FROM:` line must be followed by a `TO:` line``; `(Error, "duplicate-key", 14, 14)` with ``requirement `Legacy grace` is named twice in `REMOVED Requirements` ``; `(Error, "duplicate-key", 18, 19)` with ``requirement `Idle timeout` is named twice in `RENAMED Requirements FROM` ``.
4. Test `entry_patterns`: `removed_bullet_key("- `### Requirement: Old login`") == Some("Old login".into())`; `removed_bullet_key("* ###Requirement:X") == Some("X".into())`; `removed_bullet_key("- ### requirement: X")` and `removed_bullet_key("### Requirement: X")` are `None`; `renamed_line("FROM: ### Requirement: Lonely start") == Some(RenameLine::From("Lonely start".into()))`; `renamed_line("- TO: `### Requirement: Session timeout`") == Some(RenameLine::To("Session timeout".into()))`; `renamed_line("- from: ### Requirement: X")` is `None`; `reason_of("**Reason**:  a \t b ") == Some("a b".into())`; `reason_of("**Reason**:")` is `None`; `captured_name("") == None` and `captured_name(" `") == Some("`".into())`.
5. Run the check, `cargo test -p vibe-dialect`, `cargo clippy -p vibe-dialect --all-targets -- -D warnings` and `cargo fmt --all --check`.
6. In `PROP-082-openspec-dialect.xml` replace `status="spec/done"` by `status="impl/done"` in the opening tags of exactly: `DELTA-REMOVED`, `DELTA-RENAMED`, `DELTA-OPERATION-IDS`, `DELTA-OPERATION-ORDER`, `RULE-UNPAIRED-RENAME`, `RULE-DUPLICATE-KEY` (each reads `<NAME fact="true" status="spec/done">`). Change no other byte.

**Not in this entry.** Heirs of removals (OPEN-REMOVAL-HEIR is open: no `**Heir**:` line is read), delta documents and unapplied content (POLY-OPENSPEC-CHANGE-5), pins, near misses and conflicts (POLY-OPENSPEC-CHANGE-6), tombstones (POLY-OPENSPEC-ARCHIVE-2).

Entries that write `crates/vibe-dialect/src/openspec/change/delta.rs` or `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml` run one after another.
