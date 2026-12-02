# VSDD-FOUNDATION-SPEC-NEW-1

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** The shared spec target admission returns an editable native path and refuses physical or canonical-address collisions before creation.

**Write.** `crates/vibe-cli/src/commands/mod.rs`, `crates/vibe-cli/src/commands/spec/mod.rs`, `crates/vibe-cli/src/commands/spec/target.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe foundation_spec_admission`

**Depends on.** `VSDD-FOUNDATION-PREP-1`

**Read first.**
- `crates/vibe-spec/src/source_policy.rs`: observe_package_policy, mode and source_rows.
- `crates/vibe-spec/src/source_policy/host.rs`: candidates.
- `crates/vibe-spec/src/source_policy/inventory.rs`: inventory_matches and generated outputs.
- `crates/vibe-spec/src/resolver/lookup.rs`: canonical_doc_path.
- `crates/vibe-safefs/src/project/pinned.rs`: open_child_checked.
- `crates/vibe-safefs/src/project/enumerate.rs`: child_names.
- `crates/vibe-cli/src/commands/change/home.rs`: selected coordinate and context spec_root.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-NEW-COMMAND`, `spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-NEW-CREATE-ONLY`. No status change.

**Decisions already made.**
- Implement commands::spec::target::admit(project: &Path, relative: &str, create: bool) -> Result<SpecTarget, vibe_dialect::Diagnostic>; SpecTarget retains Project, selected root and held root directory, normalized components, node-relative source path, specs-relative report path, coordinate, canonical address, form. Same admission used by fmt. Stage private code with narrowly scoped dead_code allowance until callers land; no disconnected top-level command.
- Baseline file lines (0 = new): crates/vibe-cli/src/commands/mod.rs (127), crates/vibe-cli/src/commands/spec/mod.rs (0), crates/vibe-cli/src/commands/spec/target.rs (0). Keep src files under 600 lines; maximum 500 changed lines. No production unwrap/expect in gated crates; start each new Rust module with specmark::scope! at the first fact above, annotate public functions with #[spec(implements = URI)] and tests with verifies. Compiled doctests for public lib.rs items and public traits; cargo fmt, clippy -D warnings; lead regenerates specmap.json.

**Tests and steps.**
1. Validate raw slash-separated UTF-8 before Path conversion: reject empty, dot, dot-dot, absolute, drive/UNC/backslash, #, nonportable components; use declarant_path and safefs portable component validation. Require lowercase .md/.xml. Before Workspace::discover_selected canonicalizes its start, absolutize the caller’s original --path lexically against cwd (dot allowed, no symlink-resolving normalization or stripping an unverified ancestor), open/walk it from the filesystem anchor with Project::open, and retain the root and ancestry identities. After discovery require that the selected root names that same directory and that the original spelling still identifies the held chain; refuse drift rather than switching handles. Derive ChangeContext::for_node and group/name from the held project manifest. Walk each existing component no-follow including specs root and final name; never canonicalize-then-write or use ambient exists. For create allow absent suffix only; existing symlink is unsafe, a regular occupant gives target-exists. Non-create requires regular source.
2. Use observe_package_policy and select_source_rows against node-relative path for Explicit; require Descriptor with VibeSpec and no dialect. Reject ExplicitEmpty, unclassified, ambiguities, materialized slot records, generated boot outputs, change payloads and dialect mount/mirror addresses. Legacy means native under current trusted specs root; no implicit permission to edit derived/ or dependency trees. No --spec-root switch. For create enumerate resolver candidates in the logical document directory across all resolver root spellings and exact-file descriptors, including explicit declared files outside canonical tree; apply policy to candidate paths, compare canonical_doc_path for each. Ignore absence of proposed path, not unreadable candidate trees. Do not use capture_native_inventory alone: an exact declaration for a not-yet-created file fails that inventory. Address = spec:// plus group/name plus slash plus canonical_doc_path of node-relative source, never raw file stem.
3. Test foundation_spec_admission using isolated root below, ordinary legacy and explicit empty policy, regular occupant, twin and numbered alias, and symlinks at specs root, parent and leaf. Separately test a link used as --path itself and a link strictly above its last component; both refuse before discovery can hide the spelling, including when pointing inside the workspace. UserScratch only for CLI processes. Require target-exists for occupied logical names, unsupported-construct for invalid path or policy; no filesystem changes. Use actionable fix "use an unoccupied editable native spec path". Fixture paths shown in order: existing, proposed, proposed.
```text
[project]
group="local.demo"
name="demo"
version="1.0.0"
vibevm/vibespecs/common/PROP-017-older.md
common/PROP-017-newer.xml
common/PROP-017-older.xml
```

**Not in this entry.** Creating files or policy changes for other commands.

Entries that write `crates/vibe-cli/src/commands/mod.rs`, `crates/vibe-cli/src/commands/spec/mod.rs`, `crates/vibe-cli/src/commands/spec/target.rs` run one after another.
