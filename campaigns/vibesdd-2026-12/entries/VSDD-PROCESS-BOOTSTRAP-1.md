# VSDD-PROCESS-BOOTSTRAP-1

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** A flow manifest round-trips named process file declarations without selecting a process.

**Write.** `crates/vibe-core/src/manifest/mod.rs`, `crates/vibe-core/src/manifest/document.rs`, `crates/vibe-core/src/manifest/document/constructors.rs`, `crates/vibe-core/src/manifest/package.rs`, `crates/vibe-core/src/manifest/package/process.rs`, `crates/vibe-core/src/manifest/package/visibility.rs`, `crates/vibe-core/src/manifest/package/visibility/conversion.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-core --lib flow_process_manifest_roundtrips_closed_rows`

**Depends on.** none

**Read first.**
- crates/vibe-core/src/manifest/document.rs: Manifest, new_project, new_package, is_package, is_workspace_root
- crates/vibe-core/src/manifest/package.rs: child module and re-export block
- crates/vibe-core/src/manifest/mod.rs: public package re-exports
- crates/vibe-core/src/manifest/package/visibility.rs: ManifestWire.skills
- crates/vibe-core/src/manifest/package/visibility/conversion.rs: both TryFrom directions
- crates/vibe-core/src/manifest/declarant_path.rs: declarant_path and declarant_path_component

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-FILE`, `spec://org.vibevm.core/vibevm/common/PROP-088#BOOTSTRAP-MANIFEST`.

**Decisions already made.**
- Both declarations are TOP-LEVEL manifest keys, not fields of PackageMeta/PackageMetaWire. The existing document.rs has only two lines of headroom. New children host code, not a second TOML parser. No filesystem reads in Manifest::parse_str.
- Baseline lines (0 = new): `crates/vibe-core/src/manifest/mod.rs` (281), `crates/vibe-core/src/manifest/document.rs` (598), `crates/vibe-core/src/manifest/document/constructors.rs` (0), `crates/vibe-core/src/manifest/package.rs` (584), `crates/vibe-core/src/manifest/package/process.rs` (0), `crates/vibe-core/src/manifest/package/visibility.rs` (440), `crates/vibe-core/src/manifest/package/visibility/conversion.rs` (219). Keep every src file below 600 lines; total patch at most 500 changed lines. New Rust files start with `specmark::scope!` for the first fact above; mark public functions with `#[specmark::spec(implements = URI)]` and new tests with `#[specmark::verifies(URI)]` using that full literal URI. Compiled docs on public lib.rs items and public traits; no production unwrap/expect; clippy -D warnings and cargo fmt. The lead regenerates specmap.json.

**Tests and steps.**
1. Move the contiguous new_project, new_package, is_package and is_workspace_root inherent methods from document.rs unchanged to document/constructors.rs inside an impl Manifest; import their existing types from super and declare mod constructors in document.rs.
2. In package/process.rs declare ProcessDecl { pub name: String, pub path: String } (Debug, Clone, PartialEq, Eq, serde Serialize/Deserialize, deny_unknown_fields). Put a compiled construction example on ProcessDecl itself and run `cargo test -p vibe-core --doc` and `cargo xtask conform check`. Re-export via package.rs and manifest/mod.rs. Add pub processes: Vec<ProcessDecl> to Manifest; add processes to ManifestWire with serde rename=process, default and skip_serializing_if=Vec::is_empty (mirror skills). Transfer in both complete conversions.
3. Add public process_name_is_valid(&str) -> bool in package/process.rs and re-export it. Require 1..=64 lowercase ASCII letters, digits or hyphens AND declarant_path_component success. Validate nonempty declarations in BOTH conversions, requiring package.kind == PackageKind::Flow, distinct exact names, and declarant_path(Path::new(&row.path)) success after raw slash component checks. Errors: `invalid process declaration: {field}` with field `package.kind`, `process.name` or `process.path`. Never add a process setting to a consumer during installation.
4. Add `flow_process_manifest_roundtrips_closed_rows` with this literal fixture and assertions:
```toml
[package]
group="org.demo"
name="starter"
kind="flow"
version="1.0.0"
[[process]]
name="desk"
path="process/desk.toml"
```
Assert parse → serialize → parse preserves the one row and no project. Repeat with duplicate name, `con`, `../desk.toml`, `a//b`, `C:desk`, unknown row field and kind `tool`: each refuses. With no declaration serialize without `process`.

**Not in this entry.** Opening package files or implementing the bootstrap table.

Entries that write crates/vibe-core/src/manifest/mod.rs run one after another. Entries that write crates/vibe-core/src/manifest/document.rs run one after another. Entries that write crates/vibe-core/src/manifest/document/constructors.rs run one after another. Entries that write crates/vibe-core/src/manifest/package.rs run one after another. Entries that write crates/vibe-core/src/manifest/package/process.rs run one after another. Entries that write crates/vibe-core/src/manifest/package/visibility.rs run one after another. Entries that write crates/vibe-core/src/manifest/package/visibility/conversion.rs run one after another.
