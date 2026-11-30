# POLY-OPENSPEC-CHANGE-6

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** The recipe `openspec/2.2` fills the `base` of each operation of an open change from the pin in `changes/<name>/vibe-change.toml` with the same capability, class and key (`absent`, or `sha256:` and 64 hex digits), leaves it empty when the file is absent, refused or computed by another recipe, and reports unmatched pins, near-miss names, contradictory entries of one delta spec, legacy bullet deltas and `skip_specs` beside delta specs with the codes and severities of PROP-082.

**Write.** `crates/vibe-dialect/src/openspec/mod.rs`, `crates/vibe-dialect/src/openspec/change.rs`, `crates/vibe-dialect/src/openspec/change/pins.rs` (new), `crates/vibe-dialect/src/openspec/rules.rs`, `crates/vibe-dialect/tests/openspec_pins_and_conflicts.rs` (new), `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-dialect --test openspec_pins_and_conflicts`

**Depends on.** POLY-OPENSPEC-CHANGE-5, POLY-OPENSPEC-CHANGE-1

**Read first.**
- `crates/vibe-core/src/manifest/change/pins.rs` (POLY-OPENSPEC-CHANGE-1): `ChangePins::parse_str`, `Pin { capability, class, key, base }`, `PinsError` (its `Display`), `PINS_FILE`; `delta.rs` of the same directory: `BasePin::as_wire`, `OperationClass::as_str`.
- `crates/vibe-dialect/src/openspec/change.rs`: `OpenChange`, `delta_specs`, `lower_open_change`, `flag_line`; `change/delta.rs`: `DeltaSpec`, `DeltaEntry`, `EntryKind` (a `RenamedTo` entry follows the `RenamedFrom` entry of its pair); `openspec/mod.rs`: `RECIPE_ID`, `lower`, `diagnostic`; `openspec/rules.rs`.
- `crates/vibe-dialect/src/openspec/baseline.rs`: `BaselineDocument`, `CapabilitySpec::requirements` (their `key`s are the current requirement keys).
- `crates/vibe-specdoc/src/names.rs`: `encode_title`.
- `crates/vibe-dialect/src/diagnostic.rs`: `NEAR_MISS_KEY`, `CONFLICTING_OPERATIONS`, `UNSUPPORTED_CONSTRUCT`.
- `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml` section `<pins>`: PINS-FILE, PIN-MATCHING, PINS-RECIPE, PINS-READ-REFUSALS; `<rules>`: RULE-NEAR-MISS-KEY, RULE-DELTA-CONFLICTS; `<unsupported>`: UNSUPPORTED-LIST, UNSUPPORTED-LEGACY-DELTAS, UNSUPPORTED-SKIP-SPECS; `<deltas>`: OPERATION-FIELDS-OF-THIS-EDITION; `<changes>`: CHANGE-METADATA-FILE, CHANGE-OTHER-FILES.

**Spec.** spec://org.vibevm.core/vibevm/common/PROP-082#PIN-MATCHING, spec://org.vibevm.core/vibevm/common/PROP-082#PINS-RECIPE, spec://org.vibevm.core/vibevm/common/PROP-082#PINS-READ-REFUSALS, spec://org.vibevm.core/vibevm/common/PROP-082#RULE-NEAR-MISS-KEY, spec://org.vibevm.core/vibevm/common/PROP-082#RULE-DELTA-CONFLICTS, spec://org.vibevm.core/vibevm/common/PROP-082#UNSUPPORTED-LEGACY-DELTAS, spec://org.vibevm.core/vibevm/common/PROP-082#UNSUPPORTED-SKIP-SPECS, spec://org.vibevm.core/vibevm/common/PROP-082#UNSUPPORTED-LIST, spec://org.vibevm.core/vibevm/common/PROP-082#DELTA-ADDED, spec://org.vibevm.core/vibevm/common/PROP-082#DELTA-MODIFIED, spec://org.vibevm.core/vibevm/common/PROP-082#OPERATION-FIELDS-OF-THIS-EDITION, spec://org.vibevm.core/vibevm/common/PROP-082#CHANGE-OTHER-FILES, spec://org.vibevm.core/vibevm/common/PROP-082#FENCE-MASKING, spec://org.vibevm.core/vibevm/common/PROP-082#PATTERN-MEANING, spec://org.vibevm.core/vibevm/common/PROP-082#CHANGE-METADATA-FILE. Status: these fifteen facts become impl/done in this entry (step 5). PINS-FILE, PINS-ABSENT-MEANS-UNKNOWN and RULES-SCOPE also speak of writing pins and of the fold; they stay spec/done for POLY-WRITEBACK.

**Decisions already made.**
- New file `change/pins.rs` (declared `pub mod pins;` in `change.rs`), starting with `//! The pins of an open change matched to its operations (PROP-082 section 7).` and `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#PIN-MATCHING");`, with `pub fn apply_pins(change: &OpenChange<'_>, operations: &mut [LoweredOperation], diagnostics: &mut Vec<Diagnostic>)`:
  - The file is `format!("{}/{}", change.directory, PINS_FILE)`. Absent: nothing (every `base` stays `None`).
  - Not UTF-8: an Error `unsupported-construct` on that file without lines, `this pins file is not valid UTF-8, so every operation of the change is unpinned`; no base is set.
  - `ChangePins::parse_str` refuses: an Error `unsupported-construct` on that file without lines, `format!("this pins file is refused, so every operation of the change is unpinned: {error}")` with the `Display` of the `PinsError`; no base is set (PINS-READ-REFUSALS).
  - `pins.recipe != RECIPE_ID.to_string()`: a Warning `unsupported-construct` on that file without lines, `format!("pins of change `{name}` were computed by `{old}`; check the change, then run `vibe change pin {name} --refresh`")` (PINS-RECIPE); no base is set and no pin is matched.
  - Otherwise every pin belongs to the operation with `op.document == pin.capability`, `op.class == pin.class` and `encode_title(&pin.key)` equal to `Ok(op.target)` (the key of a `rename` is its FROM name, whose id is the target); that operation gets `base = pin.base.as_wire().map(str::to_string)`. A pin that belongs to no operation gives an Info `unsupported-construct` on that file without lines, `format!("the pin of `{class}` `{key}` in `{capability}` belongs to no operation of the change and is ignored")` with `class.as_str()`.
- `rules.rs` gains these items; `near_miss_rules` carries `#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#RULE-NEAR-MISS-KEY")]` and `conflict_rules` carries `#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#RULE-DELTA-CONFLICTS")]`:
  - `pub fn fold_name(name: &str) -> String`: `name.to_lowercase()` with every run of `char::is_whitespace` characters replaced by one space.
  - `pub fn near_miss_rules(source: &str, entries: &[DeltaEntry], keys: &[String]) -> Vec<Diagnostic>`: `keys` are the requirement keys of the current capability spec of the delta spec's capability path (empty when it has none). For each entry in order: the candidate keys are `keys`, except that for a `RenamedTo` entry the key equal to the name of the `RenamedFrom` entry directly before it is left out. When the name equals no candidate but `fold_name(name)` equals `fold_name` of a candidate, the first such candidate in `keys` order is `existing` and the entry gets an Error `near-miss-key` over its lines with `format!("requirement name `{name}` differs from the existing requirement `{existing}` only in case or spacing; names are compared exactly")`.
  - `pub fn conflict_rules(source: &str, entries: &[DeltaEntry]) -> Vec<Diagnostic>`: for every pair of entries `a` before `b` in `entries`, at most one diagnostic, for the first relation of this list that holds in either order, with the labels `ADDED`, `MODIFIED`, `REMOVED`, `RENAMED FROM`, `RENAMED TO` of the two kinds written in the order of the relation: (1) ADDED, MODIFIED; (2) ADDED, REMOVED; (3) MODIFIED, REMOVED; (4) MODIFIED, RENAMED FROM; (5) ADDED, RENAMED TO; (6) REMOVED, RENAMED FROM with equal `fold_name`; (7) MODIFIED, RENAMED TO; (8) REMOVED, RENAMED TO; (9) ADDED, RENAMED FROM; (10) RENAMED TO, RENAMED FROM of two different pairs (entries of one pair have the same `start_line` and `end_line`). All relations except (6) compare the names exactly. The diagnostic is an Error `conflicting-operations` from the smaller `start_line` to the greater `end_line` of the two, with `format!("`{first}` and `{second}` of this delta spec both name requirement `{key}`; one change cannot do both")`, where `key` is the name of the entry of the first label.
- `change.rs`: `lower_open_change` takes the extra parameter `keys: &BTreeMap<String, Vec<String>>` (capability path to the keys of its current capability spec), built in `openspec/mod.rs` from the `BaselineDocument`s before the changes are lowered. For each delta spec it appends `rules::near_miss_rules(&spec.source, &spec.entries, keys.get(&spec.capability).map(Vec::as_slice).unwrap_or(&[]))` and `rules::conflict_rules(&spec.source, &spec.entries)`; after all delta specs it calls `pins::apply_pins(change, &mut operations, diagnostics)` before building the `LoweredChange`. Two more checks of the change:
  - UNSUPPORTED-LEGACY-DELTAS: when the change has no operation and `<directory>/proposal.md` exists and is UTF-8, the first unmasked line of it with `^\s*-\s*\*\*([^*:]+)(?::\*\*|\*\*:)\s*(.+)$` (optional leading whitespace, `-`, optional whitespace, `**`, one or more characters other than `*` and `:`, then `:**` or `**:`, then a rest of the line that is not empty, whatever its characters (`\s*(.+)$` matches every non-empty rest, even a single space); "optional whitespace" is zero or more `char::is_whitespace` characters, the `\s*` of the pattern) gives an Error `unsupported-construct` on that line, `proposal.md lists changes as bullets; vibe does not derive operations from them; write delta specs below specs/`.
  - UNSUPPORTED-SKIP-SPECS: when `flag_line(<lines of .openspec.yaml>, "skip_specs")` is `Some(n)` and the change has at least one delta spec file (any file with a capability path below its `specs/`), an Error `unsupported-construct` on `<directory>/.openspec.yaml` line `n`, `format!("change `{name}` sets skip_specs but has delta specs; remove one of the two")`.
- Why three more facts become done here, with no further code: `skip_specs` is the third and last key of `.openspec.yaml` that CHANGE-METADATA-FILE names (the other two are read since POLY-OPENSPEC-CHANGE-2); and with the pins, the legacy bullets of `proposal.md` and the `skip_specs` line, this entry adds the last line patterns that sections 3 to 7 and 12 of PROP-082 give the recipe, each read through the `Lexed` methods or on unmasked lines, while TASK-LINES alone reads `tasks.md` without masking (FENCE-MASKING, PATTERN-MEANING). This entry changes no reader of an earlier entry.
- Gates: no `unwrap`/`expect` in production code; `change/pins.rs` ends near 100 lines, `rules.rs` near 230, `change.rs` near 370; no file over 600. `cargo test -p vibe-dialect` stays green. `cargo clippy -p vibe-dialect --all-targets -- -D warnings` and `cargo fmt --all --check` must pass. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Create `change/pins.rs`, add the two rules and `fold_name` to `rules.rs`, and wire them, the legacy check and the `skip_specs` check into `change.rs` and `mod.rs`.
2. Create `crates/vibe-dialect/tests/openspec_pins_and_conflicts.rs` starting with `//! Pins, near misses and conflicts of the recipe openspec/2.2 (PROP-082 sections 7, 8 and 12).` and `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#PIN-MATCHING");`, with the helpers of `openspec_deltas.rs` and its `SESSION` and `SHORTEN` constants, and `const DIGEST: &str = "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";` (64 times `a`). The constant `PINNED` (raw string, plus one final LF):
   ```
   schema = 1
   recipe = "openspec/2.2#1"

   [[pin]]
   capability = "session"
   class = "add"
   key = "Ghost"
   base = "absent"

   [[pin]]
   capability = "session"
   class = "replace"
   key = "Idle timeout"
   base = "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
   ```
   `OLD_RECIPE` is `PINNED` with `openspec/2.2#1` replaced by `openspec/1.9#3`. `NEAR` (8 lines plus one LF):
   ```
   ## MODIFIED Requirements
   ### Requirement: Idle Timeout
   The system SHALL time out.
   #### Scenario: S
   - ok
   ## RENAMED Requirements
   - FROM: ### Requirement: Idle  timeout
   - TO: ### Requirement: idle timeout
   ```
   (line 7 has two spaces between `Idle` and `timeout`). `CONFLICT` (9 lines plus one LF):
   ```
   ## RENAMED Requirements
   - FROM: ### Requirement: Idle timeout
   - TO: ### Requirement: Session timeout

   ## MODIFIED Requirements
   ### Requirement: Session timeout
   The system SHALL end a session after 5 minutes.
   #### Scenario: S
   - ok
   ```
3. Test `pins_fill_bases_and_rules_report_names`: lower `[("specs/session/spec.md", SESSION), ("changes/pinned/specs/session/spec.md", SHORTEN), ("changes/pinned/vibe-change.toml", PINNED), ("changes/old-recipe/specs/session/spec.md", SHORTEN), ("changes/old-recipe/vibe-change.toml", OLD_RECIPE), ("changes/broken-pins/specs/session/spec.md", SHORTEN), ("changes/broken-pins/vibe-change.toml", "schema = 2\nrecipe = \"openspec/2.2#1\"\n"), ("changes/near/specs/session/spec.md", NEAR), ("changes/conflict/specs/session/spec.md", CONFLICT), ("changes/legacy/proposal.md", "# Proposal\n\n- **Session**: shorten the idle timeout\n"), ("changes/skipper/.openspec.yaml", "skip_specs: true\n"), ("changes/skipper/specs/session/spec.md", SHORTEN)]`. The operation `op-replace-617b4267f15a` of `pinned` has `base == Some(DIGEST.to_string())`; those of `old-recipe`, `broken-pins` and `skipper` have `base == None`. The diagnostics are exactly, in this order, as `(file, severity, code, start_line, end_line)`: `("changes/broken-pins/vibe-change.toml", Error, "unsupported-construct", None, None)` whose message starts with `this pins file is refused, so every operation of the change is unpinned: ` and contains `unknown-epoch`; `("changes/conflict/specs/session/spec.md", Error, "conflicting-operations", Some(2), Some(9))` with ``` `MODIFIED` and `RENAMED TO` of this delta spec both name requirement `Session timeout`; one change cannot do both ```; `("changes/legacy/proposal.md", Error, "unsupported-construct", Some(3), Some(3))` with `proposal.md lists changes as bullets; vibe does not derive operations from them; write delta specs below specs/`; `("changes/near/specs/session/spec.md", Error, "near-miss-key", Some(2), Some(5))` with ``requirement name `Idle Timeout` differs from the existing requirement `Idle timeout` only in case or spacing; names are compared exactly``; `("changes/near/specs/session/spec.md", Error, "near-miss-key", Some(7), Some(8))` with the same text for the name `Idle  timeout` (two spaces); `("changes/near/specs/session/spec.md", Error, "near-miss-key", Some(7), Some(8))` with the same text for the name `idle timeout`; `("changes/old-recipe/vibe-change.toml", Warning, "unsupported-construct", None, None)` with ``pins of change `old-recipe` were computed by `openspec/1.9#3`; check the change, then run `vibe change pin old-recipe --refresh` ``; `("changes/pinned/vibe-change.toml", Info, "unsupported-construct", None, None)` with ``the pin of `add` `Ghost` in `session` belongs to no operation of the change and is ignored``; `("changes/skipper/.openspec.yaml", Error, "unsupported-construct", Some(1), Some(1))` with ``change `skipper` sets skip_specs but has delta specs; remove one of the two``.
4. Test `conflict_relations`: through `vibe_dialect::openspec::rules::conflict_rules` with hand-built `DeltaEntry` lists (`start_line == end_line == ` the index): `[Added "A", Modified "A"]` gives one diagnostic whose message starts with `` `ADDED` and `MODIFIED` ``; `[Removed "Old Name", RenamedFrom "old  name" (lines 5..6), RenamedTo "New" (lines 5..6)]` gives one with `` `REMOVED` and `RENAMED FROM` ``; `[RenamedFrom "A" (1..2), RenamedTo "B" (1..2), RenamedFrom "B" (3..4), RenamedTo "C" (3..4)]` gives one with `` `RENAMED TO` and `RENAMED FROM` `` naming `B`; `[Added "A", Removed "B"]` gives none; and `fold_name("Idle  Timeout") == "idle timeout"`. Then run the check, `cargo test -p vibe-dialect`, `cargo clippy -p vibe-dialect --all-targets -- -D warnings` and `cargo fmt --all --check`.
5. In `PROP-082-openspec-dialect.xml` replace `status="spec/done"` by `status="impl/done"` in the opening tags of exactly these fifteen facts: `PIN-MATCHING`, `PINS-RECIPE`, `PINS-READ-REFUSALS`, `RULE-NEAR-MISS-KEY`, `RULE-DELTA-CONFLICTS`, `UNSUPPORTED-LEGACY-DELTAS`, `UNSUPPORTED-SKIP-SPECS`, `UNSUPPORTED-LIST`, `DELTA-ADDED`, `DELTA-MODIFIED`, `OPERATION-FIELDS-OF-THIS-EDITION`, `CHANGE-OTHER-FILES`, `FENCE-MASKING`, `PATTERN-MEANING`, `CHANGE-METADATA-FILE` (each reads `<NAME fact="true" status="spec/done">`). Change no other byte.

**Not in this entry.** Writing pins (`vibe change pin`, POLY-WRITEBACK-PINS), freshness and the fold's refusals, archived changes (POLY-OPENSPEC-ARCHIVE-1, where near misses are not reported), OPEN-RENAME-AND-MODIFY (the refusal stays).

Entries that write `crates/vibe-dialect/src/openspec/mod.rs`, `crates/vibe-dialect/src/openspec/change.rs`, `crates/vibe-dialect/src/openspec/rules.rs` or `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml` run one after another.
