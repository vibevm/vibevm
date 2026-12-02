# VSDD-SPECDOC5-READERS-4

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** A package using only Markdown unit attributes receives the existing missing-minimum-version warning.

**Write.** `crates/vibe-check/src/checks/manifest_validity/polyglot.rs`, `crates/vibe-check/tests/polyglot_min_version.rs`, `vibevm/vibespecs/common/PROP-090-specdoc5-reversible-markdown.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-check --test polyglot_min_version specdoc5_package_min_version`

**Depends on.** `VSDD-SPECDOC5-GRAMMAR-5`

**Read first.**
- `crates/vibe-check/src/checks/manifest_validity/polyglot.rs`: has_unit_attributes and early package/version guard.
- `crates/vibe-check/tests/polyglot_min_version.rs`: findings, PACKAGE, MESSAGE, fix and project controls.
- `crates/vibe-spec/src/source_policy.rs::observe_package_policy`, `crates/vibe-facts/src/scan/declared.rs::observe_declared_document`: policy and native/ordinary discrimination.
- `crates/vibe-specdoc/src/unit_model.rs`: has_model_attributes.
- `vibevm/vibespecs/common/PROP-090-specdoc5-reversible-markdown.xml`: POLYGLOT-MIN-VERSION-MARKDOWN.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-090#POLYGLOT-MIN-VERSION-MARKDOWN`. Status: the named facts become impl/done in this entry.

**Decisions already made.**
- Warn once per package, not once per unit. Keep package/dialect-row/compatibility predicates, warning text, path, field and fix. Unparseable documents are non-evidence; generated files are excluded.
- Budget ~90 changed lines. Baseline wc -l, in Write order: 72, 75, 66. Keep Rust src files below 600 lines; scope new modules with specmark::scope!, mark public functions with #[spec(implements = fact URI)], add compiled doctests on public lib.rs items and public traits. No production unwrap/expect in gated crates. cargo fmt; clippy -D warnings; specmap.json regeneration is lead-only.

**Tests and steps.**
1. Select the package’s effective native inventory before calling has_model_attributes. For explicit sources resolve package rows (file/directory selections and overrides); accept vibe-spec with native declared media only, not CommonMark, raw or unselected examples. ExplicitEmpty/ordinary-only selects no native document; never fall back on observation error. Legacy discovery alone uses the no-follow specs-root .xml/.md walk; exclude generated outputs. Read each selected file once, dispatch by its selected native XML/Markdown media and retain early exit; preserve the independent declared dialect-row predicate.
2. Keep findings(manifest,xml) as wrapper, introduce local `fn findings_at(manifest: &str, file: &str, body: Option<&str>) -> Vec<Finding>` so tests place exact suffix. Add `specdoc5_package_min_version` using PACKAGE and common/A.md. Test label-only and relation-only sections, bare heading control, malformed heading/control and `[compatibility]` with `min_vibe_version = "1.0.14"`; assert severity Warning, path vibe.toml, existing MESSAGE, field compatibility.min_vibe_version and identical fix.
```markdown
## R {#R label="a:b"}
```
```markdown
## R {#R}
@relates:serves spec://org.acme/session-policy/common/A#R
```
With no min-version or dialect rows, put identical `## R {#R kind=req}` bytes in the selected native file, the selected ordinary CommonMark example and an unselected decoy. Assert exactly one existing warning; keep the bytes in place but remove the native selection (ordinary-only policy): zero warnings. Repeat with explicit empty sources: zero warnings. Legacy native fixture still warns.
3. Change only the named fact opening tags from `status="spec/done"` to `status="impl/done"`: `vibevm/vibespecs/common/PROP-090-specdoc5-reversible-markdown.xml`: POLYGLOT-MIN-VERSION-MARKDOWN.

**Not in this entry.** Changing publish policy, the actual release floor, or other manifest warnings.

Entries that write `crates/vibe-check/src/checks/manifest_validity/polyglot.rs`, `crates/vibe-check/tests/polyglot_min_version.rs`, `vibevm/vibespecs/common/PROP-090-specdoc5-reversible-markdown.xml` run one after another.
