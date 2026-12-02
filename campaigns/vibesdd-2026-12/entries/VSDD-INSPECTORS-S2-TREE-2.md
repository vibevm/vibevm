# VSDD-INSPECTORS-S2-TREE-2

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** The boot inventory records full successor rows from every scanned tombstone with an heir.

**Write.** `crates/vibe-workspace/src/tree/model.rs`, `crates/vibe-workspace/src/tree.rs`, `crates/vibe-workspace/src/tree/v2.rs`, `crates/vibe-cli/src/commands/tree/plain.rs`, `crates/vibe-cli/src/commands/tree/tui/state.rs`, `crates/vibe-cli/src/commands/tree/tui/modes.rs`, `crates/vibe-cli/src/commands/tree/tui/flatten.rs`, `crates/vibe-cli/src/commands/tree/tui/dispatch.rs`, `crates/vibe-cli/src/commands/workspace_tui/mod.rs`, `crates/vibe-cli/src/commands/tree/tui/menu/mod.rs`, `crates/vibe-cli/src/commands/tree/tui/search/mod.rs`, `crates/vibe-cli/src/commands/tree/tui/copy/mod.rs`, `crates/vibe-workspace/src/tree/v2/tests.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-workspace --lib successor_rows_cross_coordinates`

**Depends on.** `VSDD-INSPECTORS-S2-TREE-1`, `VSDD-SPECDOC5-READERS`

**Read first.**
- `crates/vibe-workspace/src/tree.rs`: build_tree_impl, Boot literal and ordered locked packages.
- `crates/vibe-workspace/src/tree/model.rs`: Boot and Package.
- `crates/vibe-facts/src/units.rs`: Tombstone::of, including fragment expansion.
- `crates/vibe-spec/src/resolver/lookup.rs`: canonical_doc_path.
- `crates/vibe-specdoc/src/doc.rs`: SpecDoc.sections and Section.sections.
- `crates/vibe-workspace/src/vibedeps.rs`: slot_abs_path and in_place_slot_abs_path.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-089#TREE-RENAMED-ANCHORS`. Leave statuses unchanged.

**Decisions already made.**
- Add `#[serde(skip)] pub renamed_anchors: Vec<RenamedAnchor>` to Boot. RenamedAnchor derives Serialize, Debug, Eq and PartialEq with required String fields old_uri, heir_uri, document. Initialize vec![] in every existing Boot literal in Write, including the two plain.rs fixtures. Do not scan or change default v1 output. Keep tree.rs additions below 7 lines.
- Baseline wc -l in Write order: 380, 592, new, 591, 569, 438, 543, 174, 504, 458, 405, 458, new. Limit diff to 500 changed lines; every authored src file below 600. No production unwrap/expect, new files specmark::scope! at the first cited fact, public functions #[spec(implements = URI)], public lib.rs items and traits compiled doctests. cargo fmt; clippy -D warnings; lead alone regenerates specmap.json.

**Tests and steps.**
1. Declare pub mod v2 in tree.rs. Define `pub fn enrich_boot(root:&Path, tree:&mut PackageTree)->anyhow::Result<()>` in v2.rs. Enumerate the selected project and each locked installed package (including in-place) under its own coordinate; use the independently selected installed binding and read_installed_source for declared materialized resources, retaining logical source paths; no network, no symlink traversal outside a selected root; skip missing slot roots, do not manufacture successors.
2. For original native sources honor explicit admitted VibeSpec rows (explicit-empty selects none); only legacy roots without declarations use the baseline spec-document discovery path. Exclude boot/STATIC.*, boot/INDEX.md, boot contributions, change/archive spaces, projections and nested dependency trees. Include published baseline lowered docs only via the declared mount and LOWERED.toml membership; no recipe execution. Parse admitted bytes using from_xml/from_markdown, recursively visit addressable sections not fact rows. Use canonical_doc_path, Tombstone::of(section.status.as_ref(), &old_uri), yield only Some(heir). Do not require old or new kind and do not look up the heir. Sort by (old_uri,document) bytewise. Propagate unreadable/malformed selected spec documents rather than reporting an empty success.
3. In `successor_rows_cross_coordinates` use this fixture:
~~~~text
<spec xmlns="https://vibevm.org/spec/1"><title id="root">D</title><Z title="Z"><status stage="impl" state="void" ref="#B"/></Z><A title="A"><status stage="spec" state="void" ref="spec://org.other/pkg/T#X"/></A><Gone title="Gone"><status stage="spec" state="void"/></Gone></spec>
~~~~
For org.acme/auth/D assert [A,Z] with full old URIs, foreign heir unchanged and local heir spec://org.acme/auth/D#B; both document=spec://org.acme/auth/D, no Gone. Seed a valid-looking void section in generated boot/STATIC.xml and TOML boot/INDEX.md; neither yields a row or parse error. Add a declared original with an unselected decoy, a baseline member of a lowered manifest and an installed declared package with the same document name; assert only admitted rows under their own full coordinates, not neighbor files in the slot. Run the named Check.

**Not in this entry.** Renaming an anchor, rewriting links, or public v2 CLI.

Entries that write `crates/vibe-workspace/src/tree/model.rs`, `crates/vibe-workspace/src/tree.rs`, `crates/vibe-cli/src/commands/tree/plain.rs`, `crates/vibe-cli/src/commands/tree/tui/state.rs`, `crates/vibe-cli/src/commands/tree/tui/modes.rs`, `crates/vibe-cli/src/commands/tree/tui/flatten.rs`, `crates/vibe-cli/src/commands/tree/tui/dispatch.rs`, `crates/vibe-cli/src/commands/workspace_tui/mod.rs`, `crates/vibe-cli/src/commands/tree/tui/menu/mod.rs`, `crates/vibe-cli/src/commands/tree/tui/search/mod.rs`, `crates/vibe-cli/src/commands/tree/tui/copy/mod.rs`, `crates/vibe-workspace/src/tree/v2.rs` run one after another.
