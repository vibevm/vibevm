# VSDD-INSPECTORS-S3-COMPAT-1

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Release inventory retains plain, kinded and void native sections while excluding fact, change and dependency addresses.

**Write.** `crates/vibe-publish/src/lib.rs`, `crates/vibe-publish/src/compat.rs`, `crates/vibe-publish/src/compat/inventory.rs`, `crates/vibe-publish/tests/compat_inventory.rs`, `crates/vibe-publish/Cargo.toml`, `Cargo.lock`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-publish --test compat_inventory native_public_sections`

**Depends on.** `VSDD-SPECDOC5-READERS`

**Read first.**
- `crates/vibe-spec/src/source_policy.rs`: observe_package_policy.
- `crates/vibe-spec/src/source_policy/inventory.rs`: capture_native_inventory and captured bytes.
- `crates/vibe-specdoc/src/doc.rs`: SpecDoc and Section.
- `crates/vibe-spec/src/resolver/lookup.rs`: canonical_doc_path.
- `crates/vibe-facts/src/units.rs`: Tombstone::of, collect_units collects all addressable sections (including plain), unlike the kind-filtered CLI report.
- `crates/vibe-publish/Cargo.toml`: workspace dependencies.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-089#COMPAT-CLASSIFICATIONS`. Leave statuses unchanged.

**Decisions already made.**
- In compat.rs define `Release { coordinate:String, version:semver::Version, anchors:BTreeMap<String,AnchorState> }` and `AnchorState::{Live(Option<UnitKind>),Void(Option<String>)}`; absent is a missing map key. Provide inventory(root:&Path) for original packages plus an installed inventory entry point taking the independently selected FileResolver binding and locked identity, not just a path. No title-as-section, no collecting blocks/facts, no generated lane/slot traversal. Duplicate key or unreadable participating document refuses, never quietly drops a unit.
- Baseline wc -l in Write order: 578, new, new, new, 42, 8596. Limit diff to 500 changed lines; every authored src file below 600. No production unwrap/expect, new files specmark::scope! at the first cited fact, public functions #[spec(implements = URI)], public lib.rs items and traits compiled doctests. cargo fmt; clippy -D warnings; lead alone regenerates specmap.json.

**Tests and steps.**
1. Export pub mod compat in lib.rs; add vibe-spec, vibe-specdoc and vibe-facts under dependencies with `.workspace = true` unless that exact line is already there. Refresh Cargo.lock using Cargo, no hand edits.
2. Read manifest via Manifest::read/require_package, never infer coordinate from dirname. For original roots distinguish absent source policy (legacy baseline native discovery under the package’s selected specs root), explicit empty (zero native), and explicit nonempty (observe_package_policy/capture_native_inventory, only admitted VibeSpec rows). Never fall back after explicit-policy failure. For installed declared slots verify bound coordinate/version and enumerate binding.outputs(), read corresponding native bytes via read_installed_source using logical source_path; do not capture originals, follow an original hint, or infer admission from the slot name. Legacy installed slots use only the locked selected package’s legacy baseline inventory, never bypass a required binding. In all cases filter out changes, closed/archive space, derived boot outputs and deps. Parse XML/MD to the same SpecDoc, then call vibe_facts::units::collect_units with the full document address prefix and logical document path; reuse returned address, optional kind and tombstone, not another section walker. `insert_document(release:&mut Release,path:&str,doc:&SpecDoc)->anyhow::Result<()>` builds versionless keys from canonical path and exact IDs. Classify returned tombstone before kind. Do not compare two releases yet.
3. In `native_public_sections` use this fixture:
~~~~text
<spec xmlns="https://vibevm.org/spec/1"><title id="root">D</title><Plain title="P"><p><F fact="true">Text</F></p></Plain><Old title="O"><status stage="impl" state="void" ref="#Plain"/></Old></spec>
~~~~
In org.acme/auth@1.2.0, D.xml yields exactly D#Old → Void(Some(spec://org.acme/auth/D#Plain)), D#Plain → Live(None). F and root absent. Add a req section to a second document and change/dep copies of D; assert just the package baseline req is added. Repeat the legacy native baseline with equivalent D.md. Explicit-empty with D.xml on disk yields zero; explicit-original selects only its declared D.xml; an installed-only bound baseline yields the same keys with its original unavailable, while stale/missing required binding refuses. Run the named Check.

**Not in this entry.** Looking up previous versions, lowering dialects, or enforcing a publish gate.

Entries that write `crates/vibe-publish/src/lib.rs`, `crates/vibe-publish/Cargo.toml`, `Cargo.lock`, `crates/vibe-publish/src/compat.rs`, `crates/vibe-publish/src/compat/inventory.rs` run one after another.
