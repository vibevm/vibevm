# VSDD-PROCESS-AUTHORED-5

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Only flow slots recorded in the workspace lock supply installed process registrations.

**Write.** `crates/vibe-workspace/src/lib.rs`, `crates/vibe-workspace/src/installed_flows.rs`, `crates/vibe-core/src/manifest/lockfile/io.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-workspace --lib installed_flow_reader_ignores_stray_slots`

**Depends on.** `VSDD-PROCESS-BOOTSTRAP-1`

**Read first.**
- `crates/vibe-workspace/src/lib.rs`: Workspace::lockfile_path, vibedeps_root
- `crates/vibe-workspace/src/extension_world.rs`: slot_root materialization branches
- `crates/vibe-workspace/src/vibedeps.rs`: slot_rel_path and in_place_slot_rel_path
- `crates/vibe-workspace/src/extension_world/test_support.rs`: lock, locked row builder
- `crates/vibe-safefs/src/file/source_read.rs`: read_source_bytes_in
- `crates/vibe-core/src/manifest/lockfile.rs`: Lockfile.packages
- `crates/vibe-core/src/manifest/lockfile/io.rs`: Lockfile::parse_str and admit

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-FILE`, `spec://org.vibevm.core/vibevm/common/PROP-088#PROCESS-RESOLUTION`.

**Decisions already made.**
- New public module installed_flows; InstalledFlow { pub coordinate:String, pub root:vibe_safefs::Pinned, pub manifest:Manifest }. Public fn installed_flows(workspace:&vibe_safefs::Project) -> anyhow::Result<Vec<InstalledFlow>>. Read workspace root, never ambient registry or project-selected node lock. No install or repair.
- Baseline wc -l (0 = new): lib.rs=405, installed_flows.rs=0, manifest/lockfile/io.rs=78. Keep every src file <600 lines and this patch ≤500 changed lines. New Rust files: first item `specmark::scope!` for the first URI above; public functions `#[specmark::spec(implements = URI)]`; tests `#[specmark::verifies(URI)]`, using literal URIs. Compiled docs for public lib.rs items/public traits, no production unwrap/expect, cargo fmt, clippy -D warnings. Lead regenerates specmap.json.

**Tests and steps.**
1. Read `vibe.lock` via read_source_bytes, absent => empty, errors propagate. In vibe-core manifest/lockfile/io.rs replace Lockfile::admit’s duplicate (group,name) debug assertion with a fallible BTreeSet insertion check returning `Error::InvalidLockfile { reason: "duplicate lock package: {group}/{name}" }` (interpolate the duplicate coordinate). Preserve all other admission checks. Call Lockfile::parse_str on UTF-8. Filter locked kind Flow before opening slots. For Copy/Hardlink use slot_rel_path, InPlace use in_place_slot_rel_path; both return workspace-relative paths already including current_vibedeps_root; do not prefix it again. Walk dir components from the held workspace root, do not reopen by ambient path. Require slot/vibe.toml regular and readable; parse Manifest and check kind, group, name and version against lock, otherwise error `installed flow identity mismatch: {coordinate}`. Return group/name as coordinate, in lock order.
2. Declare pub mod installed_flows with compiled module example. Test with temporary held workspace and locked-row construction following test_support (copy helper locally, private there).
3. Add `installed_flow_reader_ignores_stray_slots` using this fixture:
```toml
[package]
group="org.demo"
name="starter"
version="1.0.0"
kind="flow"
[[process]]
name="desk"
path="desk.toml"
```
No lock => no flow even with slot. Set the starter lock row explicitly to PackageKind::Flow. Add a distinct Tool row with no slot and a stray unregistered flow slot: only starter returned, no open of the Tool slot. Duplicate a lock identity: the reader returns InvalidLockfile in both debug and release, before opening any slot; also run the named check with `--release`. Two distinct Flow identities declaring desk are legal registrations, both returned in lock order; only selection rejects ambiguity. Wrong locked version in manifest or symlink in slot ancestry refuses. Cover InPlace slot spelling separately.

**Not in this entry.** Reading process bodies or copying starter files.

Entries that write crates/vibe-workspace/src/lib.rs run one after another. Entries that write crates/vibe-workspace/src/installed_flows.rs run one after another. Entries that write crates/vibe-core/src/manifest/lockfile/io.rs run one after another.
