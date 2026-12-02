# VSDD-INSPECTORS-S1-WHERE-2

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** A contribution hit exposes an editable source only when its coordinate and canonical authoring location are established.

**Write.** `crates/vibe-workspace/src/where_ctx.rs`, `crates/vibe-workspace/src/where_ctx/sources.rs`, `crates/vibe-workspace/src/where_ctx/sources_tests.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-workspace --lib where_never_returns_materialization`

**Depends on.** `VSDD-INSPECTORS-S1-WHERE-1`

**Read first.**
- `crates/vibe-workspace/src/tree/model.rs`: Package, Source and Project.
- `crates/vibe-workspace/src/vibedeps.rs`: slot_rel_path / in_place_slot_rel_path.
- `crates/vibe-core/src/user_project.rs`: admit_root.
- `crates/vibe-cli/src/commands/tree/layers.rs`: collect and layer_name.
- `crates/vibe-cli/src/commands/user_override.rs`: observed_root, user_enabled and read/select admission.
- `crates/vibe-facts/src/scan/declared/walk.rs`: observe_declared_source.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-089#WHERE-EDITABLE-SOURCE`. Leave statuses unchanged.

**Decisions already made.**
- Define `pub struct Origin {pub package:Option<String>,pub version:Option<String>,pub layer:Option<String>,pub editable_source_path:Option<String>}` and `pub fn origin(root:&Path, layer:&str, coordinate:Option<&str>, source:&Path)->Origin`. Paths on wire are absolute canonical forward-slash paths; missing data is null, never a guess. Native transformed/decompiled/generated views have no editable path unless their recorded author source is proven. Resolve against the supplied admitted layer root, not cwd. No creating or repairing mappings.
- Baseline wc -l in Write order: new, new, new. Limit diff to 500 changed lines; every authored src file below 600. No production unwrap/expect, new files specmark::scope! at the first cited fact, public functions #[spec(implements = URI)], public lib.rs items and traits compiled doctests. cargo fmt; clippy -D warnings; lead alone regenerates specmap.json.

**Tests and steps.**
1. For authored sources verify containment, no escaping symlinks, and exclude generated boot files, dependencies/materializations, cache, projections and lowered mount files. A proven project/personal/override relative author path under its root is editable. For lowered docs project the declared dialect origin only when proven by its recorded provenance.
2. For a dependency look up the locked coordinate/version from the slot identity, and match an existing canonical version directory under current_packages_root or a known local source recorded by the lock. Verify package manifest coordinate/version, append only the validated within-package relative source; if it is missing, mismatched or a generated copy leave path null while retaining known ownership. Never return the slot itself.
3. In `where_never_returns_materialization` use this fixture:
~~~~text
vibevm/vibedeps/org.acme.rules/1.2.0/vibevm/vibespecs/boot/rules.md
vibevm/vibepacks/org.acme/rules/v1.2.0/vibevm/vibespecs/boot/rules.md
~~~~
Use these two files and a matching kind=flow manifest and lock. Hit has package org.acme/rules, version 1.2.0, layer dependency, second path. Remove canonical file: path null. Also test real authored project, admitted personal and override paths and an escaping symlink (Unix). Run the named Check.

**Not in this entry.** Searching lane text or enabling a layer.

Entries that write `crates/vibe-workspace/src/where_ctx.rs` run one after another.
