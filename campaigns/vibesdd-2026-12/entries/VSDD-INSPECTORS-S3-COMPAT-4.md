# VSDD-INSPECTORS-S3-COMPAT-4

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Local baseline lookup selects the greatest lower semantic version and never substitutes another release for an explicit target.

**Write.** `crates/vibe-publish/src/compat.rs`, `crates/vibe-publish/src/compat/baseline.rs`, `crates/vibe-publish/tests/compat_baseline.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-publish --test compat_baseline local_baseline_selection`

**Depends on.** `VSDD-INSPECTORS-S3-COMPAT-3`

**Read first.**
- `crates/vibe-publish/src/compat.rs`: inventory.
- `crates/vibe-registry/src/local_registry.rs`: LocalRegistry::new enables active templates; disable them for both listing and resolution.
- `crates/vibe-registry/src/store.rs`: store_root, list_versions, lookup.
- `crates/vibe-workspace/src/vibedeps.rs`: slot_rel_path and slot_abs_path format.
- `vibevm/vibespecs/common/PROP-089-system-inspectors-and-facade.xml`: COMPAT-COMMAND.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-089#COMPAT-COMMAND`. Leave statuses unchanged.

**Decisions already made.**
- `pub fn local_baseline(candidate:&Release, against:Option<&str>, local_roots:&[PathBuf], slot_root:&Path)->anyhow::Result<Release>`. Bare semver denotes an exact version, every other explicit value a filesystem path relative to invocation cwd. Read directory/manifest, verify coordinate and selected version; a missing/unreadable/mismatched explicit target never triggers lower-version fallback. Lookup refusal stable text `replay-target-not-found: previous release unavailable`.
- Baseline wc -l in Write order: new, new, new. Limit diff to 500 changed lines; every authored src file below 600. No production unwrap/expect, new files specmark::scope! at the first cited fact, public functions #[spec(implements = URI)], public lib.rs items and traits compiled doctests. cargo fmt; clippy -D warnings; lead alone regenerates specmap.json.

**Tests and steps.**
1. For version queries enumerate concrete versions in known directory-layout local registries (use .with_templates(None) on every LocalRegistry instance before list_versions or resolve), read-only machine store and installed slots in that precedence; gather versions, select the maximum strictly lower semver for implicit, exact for explicit. Never initialize/cache/fetch a missing root; no index refresh, recipes, temp checkout or remote API. For same-version duplicates use first source in stated order. Candidate inventory is never its own implicit previous release.
2. Load ONLY selected release (for an installed selection pass its independently verified binding/lock identity to the COMPAT-1 installed reader, not its path as an original), check group/name and version against the advertised identity. If selected bytes are broken refuse rather than downgrade. Empty implicit inventory refuses. Return the complete independently captured baseline inventory.
3. In `local_baseline_selection` use this fixture:
~~~~text
org.acme/auth@1.9.0
org.acme/auth@1.10.0
org.acme/auth@2.0.0
org.other/auth@1.11.0
~~~~
Candidate 2.0.0, isolated fixture (no real home): expect 1.10.0 implicitly; exact 1.9.0 and explicit matching path work; missing version, wrong-coordinate explicit path, unreadable explicit path and empty roots each refuse without a report. Make a template advertise a higher template-only version: implicit selection still returns the highest concrete lower version and explicit template-only lookup refuses. Test an installed-only baseline; compare pre/post file sets and bytes in settings, cache/store and registry and assert no materialized template directory. Run the named Check.

**Not in this entry.** Finding hosted publisher tags or interpreting network URLs as local paths.

Entries that write `crates/vibe-publish/src/compat.rs` run one after another.
