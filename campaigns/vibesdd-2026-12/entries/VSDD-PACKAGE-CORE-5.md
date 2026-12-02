# VSDD-PACKAGE-CORE-5

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** The shipped sample is visible to the scanner only when deliberately placed under a specs root.

**Write.** `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.14/examples/sample.xml`, `crates/vibe-cli/tests/vibesdd_example_isolation.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test vibesdd_example_isolation sample_is_outside_scanned_roots -- --exact`

**Depends on.** `VSDD-PACKAGE-CORE-4`

**Read first.**
- `crates/vibe-cli/tests/vibesdd_package/support.rs`: `init_package`, `registry`.
- `crates/vibe-facts/src/scan.rs`: `collect_spec_documents` under `current_specs_root`.
- `crates/vibe-cli/tests/cli_units.rs`: `addresses`.
- `vibevm/vibespecs/common/PROP-091-vibesdd-flow-package.xml`: VIBESDD-BOOTSTRAP.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-BOOTSTRAP`. Partial verification; SKILLS-6 owns the status.

**Decisions already made.**
- Both files 0 lines; target 85 changed lines. Test-only Rust, `specmark::scope!` first, verifies edge to VIBESDD-BOOTSTRAP. No public API, implements change, production unwrap/expect or src growth. Cargo fmt, clippy -D warnings, 600-line src limit, existing doctests; lead regenerates specmap.json.

**Tests and steps.**
1. Write package-root `examples/sample.xml` exactly (final LF):
```xml
<?xml version="1.0" encoding="UTF-8"?>
<spec xmlns="https://vibevm.org/spec/1">
  <title id="root">Example only</title>
  <SAMPLE-ONLY title="Example timeout" kind="req" key="Example timeout">
    <p>A sample client times out after ten seconds.</p>
  </SAMPLE-ONLY>
</spec>
```
2. In `sample_is_outside_scanned_roots` import the support module by path and use `init_package(&registry())`; compare installed package-root example bytes with the authored sample, and require no sample copy under the consumer specs root. Run both `--json units` and `--json requirements` each with `--limit 256 --address-prefix PREFIX` for `spec://org.vibevm.world/vibesdd/` and `spec://org.fixture/demo/`. Require successful, untruncated reports, no address ending `#SAMPLE-ONLY`.
3. In a separate scratch `org.fixture/demo`, run `spec new sample.xml --title Sample`, then set that control's document to the same example bytes. For both APIs require `spec://org.fixture/demo/sample#SAMPLE-ONLY` in the scoped results. Do not copy the positive control into the negative consumer.

**Not in this entry.** No new scanner, sample norm in bootstrap, shared-helper expansion or fact promotion.
