# VSDD-PROCESS-BOOTSTRAP-2

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** A flow bootstrap manifest validates every target and its optional registered default process before filesystem access.

**Write.** `crates/vibe-core/src/manifest/package.rs`, `crates/vibe-core/src/manifest/package/bootstrap.rs`, `crates/vibe-core/src/manifest/document.rs`, `crates/vibe-core/src/manifest/package/visibility.rs`, `crates/vibe-core/src/manifest/package/visibility/conversion.rs`, `crates/vibe-core/src/manifest/mod.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-core --lib flow_bootstrap_manifest_normalizes_target_components`

**Depends on.** `VSDD-PROCESS-BOOTSTRAP-1`

**Read first.**
- `crates/vibe-core/src/manifest/package/process.rs`: ProcessDecl and process_name_is_valid
- `crates/vibe-core/src/manifest/package/visibility/conversion.rs`: both TryFrom directions
- `crates/vibe-core/src/manifest/package/visibility.rs`: ManifestWire
- `crates/vibe-core/src/manifest/document.rs`: Manifest
- `crates/vibe-core/src/manifest/declarant_path.rs`: declarant_path
- `crates/vibe-safefs/src/component.rs`: identity_key (NFC, full case fold, NFC)
- `vibevm/vibespecs/common/PROP-088-authored-processes-gates-and-bootstrap.xml`: BOOTSTRAP-MANIFEST

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-088#BOOTSTRAP-MANIFEST`.

**Decisions already made.**
- BootstrapDecl {pub files:Vec<BootstrapFile>, pub default_process:Option<String>}; BootstrapFile {pub source:String,pub target:String}. Derive Debug, Clone, PartialEq, Eq, serde Serialize/Deserialize, deny_unknown_fields on both. files required, empty array valid; default_process optional/omit None. Manifest and ManifestWire bootstrap: Option<BootstrapDecl>, default/skip None; top level only.
- Baseline wc -l (0 = new): package.rs=584, bootstrap.rs=0, document.rs=598, visibility.rs=440, conversion.rs=219, mod.rs=281. Keep every src file <600 lines and this patch ≤500 changed lines. New Rust files: first item `specmark::scope!` for the first URI above; public functions `#[specmark::spec(implements = URI)]`; tests `#[specmark::verifies(URI)]`, using literal URIs. Compiled docs for public lib.rs items/public traits, no production unwrap/expect, cargo fmt, clippy -D warnings. Lead regenerates specmap.json.

**Tests and steps.**
1. Put a compiled construction/round-trip example on each of BootstrapDecl and BootstrapFile. Run `cargo test -p vibe-core --doc` and `cargo xtask conform check`. Export both types through package.rs and manifest/mod.rs, carry field in both complete conversions. Validate kind=flow and require any default to occur among this manifest’s process declarations. No default inferred from installed packages. Error format `invalid bootstrap declaration: {field}` using bootstrap.files, bootstrap.default_process, or package.kind.
2. For each source and target use declarant_path on its original string. For target comparisons split on `/`, NFC/full non-Turkic case fold/NFC each segment using the dependencies already present in core. Build a trie: at each parent map the folded key to its first raw spelling, child node and terminal bit. Reject differing raw spellings for the same key even when descendant leaves differ. Reject an already terminal prefix, a duplicate terminal, and a new terminal with descendants. Repeated sources are valid. Defer source existence and on-disk aliases to preflight; core must not depend on safefs.
3. Add `flow_bootstrap_manifest_normalizes_target_components` with the following fixture and assertions:
```toml
[package]
group="org.demo"
name="starter"
kind="flow"
version="1.0.0"
[[process]]
name="desk"
path="desk.toml"
[bootstrap]
default_process="desk"
files=[{source="s",target="a/b"},{source="s",target="a/c"}]
```
Round-trip the same-spelling siblings exactly in order. Reject `a/b` + `A/c`, `café/b` + `cafe\u0301/c` (use an actual combining acute), and `straße/b` + `strasse/c` in both row orders on every host. Change a/c to A/B, a, a/b/c, ../x, C:x, x//y, CON or a trailing-dot name: refuse. Missing files, unknown key, nonflow kind or unregistered default refuse; omitted default emits no key.

**Not in this entry.** Reading installed bytes or creating targets.

Entries that write crates/vibe-core/src/manifest/package.rs run one after another. Entries that write crates/vibe-core/src/manifest/package/bootstrap.rs run one after another. Entries that write crates/vibe-core/src/manifest/document.rs run one after another. Entries that write crates/vibe-core/src/manifest/package/visibility.rs run one after another. Entries that write crates/vibe-core/src/manifest/package/visibility/conversion.rs run one after another. Entries that write crates/vibe-core/src/manifest/mod.rs run one after another.
