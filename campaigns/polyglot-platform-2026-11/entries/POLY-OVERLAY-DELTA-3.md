# POLY-OVERLAY-DELTA-3

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `delta.toml` is the registered format `change-delta` (epoch 1, `schema = "none"`, `unknown_fields = "deny"`) with a corpus under `formats/corpora/change-delta/e1/` that a test reads through the real `ChangeDelta::parse_str`, and the generated `FormatId` gains `ChangeDelta`.

**Write.** `formats/REGISTRY.toml`, `formats/corpora/change-delta/e1/**`, `crates/vibe-wire/src/generated/format_id/**`, `crates/vibe-core/src/manifest/change/delta_cases.rs`, `vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-core --lib manifest::change::delta_cases::registered_delta_corpus`

**Depends on.** POLY-OVERLAY-DELTA-1

**Read first.**
- `formats/REGISTRY.toml` blocks `[format.change-work]` and `[format.change-manifest]` (the shape to copy)
- `crates/vibe-core/src/manifest/change/m_02_b_2_cases.rs` fn `registered_work_corpus_uses_the_actual_structural_reader` (the corpus test to copy)
- `crates/vibe-core/src/manifest/change/delta_cases.rs` (from POLY-OVERLAY-DELTA-1: `change()`, `DELTA`)
- `crates/vibe-wire/tests/format_registry_completeness.rs` fn `format_id_completeness` (registry and `FormatId` must agree)
- `xtask/src/codegen/mod.rs` fn `run_codegen` (it calls `find_jtd_codegen` before anything else)
- `tools/jtd-codegen/README.md` (the binary is gitignored; the install recipe is in the package it names)

**Spec.** spec://org.vibevm.core/vibevm/common/PROP-080#DELTA-FORMAT-REGISTRATION. Status: DELTA-FORMAT-REGISTRATION becomes impl/done in this entry.

**Decisions already made.**
- Hidden prerequisite: `cargo xtask codegen` needs the gitignored binary `tools/jtd-codegen/jtd-codegen` (`jtd-codegen.exe` on Windows) even for a `schema = "none"` format. `run_codegen` first calls `find_jtd_codegen` and bails when the binary is neither in `tools/jtd-codegen/` nor on `PATH`, and it regenerates every JTD tree before `emit_format_id` writes the `FormatId` enum. A fresh worktree lacks the binary: copy it from the main checkout's `tools/jtd-codegen/` or install it per `vibevm/vibepacks/org.vibevm.ai-native/jtd-codegen/v1.0.13/README.md`. Do not hand-edit `crates/vibe-wire/src/generated/format_id/`.
- Expected codegen effect: only `crates/vibe-wire/src/generated/format_id/mod.rs` and `crates/vibe-wire/src/generated/format_id/properties.rs` change, gaining the variant `ChangeDelta` (id `change-delta`, epoch 1, recoverable false, foreign parsers `Ours`) in sorted position next to `ChangeManifest` and `ChangeWork`. If codegen changes any other generated file, keep only the `format_id/` changes and report the other paths in the commit body.
- The registry block, inserted directly after the `[format.change-manifest]` block (after its `sunset = "none"` line and the blank line that follows it):
```
# The native delta document of a change (PROP-080 `#DELTA-FORMAT-REGISTRATION`):
# `<spec root>/changes/<id>/delta.toml`, read by `ChangeDelta::parse_str`.
[format.change-delta]
epoch = 1
schema = "none"
recoverable = false
foreign_parsers = "ours"
unknown_fields = "deny"
corpus = "formats/corpora/change-delta/e1"
sunset = "none"

```
- Corpus files, exact bytes, each ending with a newline:
  - `formats/corpora/change-delta/e1/valid/representative.toml`: byte-identical to the `DELTA` constant of `delta_cases.rs` (the four-operation document that starts with `# Authored overlay of the fixture change.`).
  - `formats/corpora/change-delta/e1/semantic-gap/duplicate-id.toml`:
```
schema = 1

[[operation]]
id = "op-1"
class = "remove"
target = "spec://org.fixture/alpha/common/SESSION#LEGACY-GRACE"

[[operation]]
id = "op-1"
class = "remove"
target = "spec://org.fixture/alpha/common/SESSION#LOGOUT"
```
  - `formats/corpora/change-delta/e1/semantic-gap/refused-key.toml`:
```
schema = 1

[[operation]]
id = "op-1"
class = "remove"
target = "spec://org.fixture/alpha/common/SESSION#LEGACY-GRACE"
payload = "payload/op-1.xml"
```
  - `formats/corpora/change-delta/e1/structural-invalid/unknown-key.toml`:
```
schema = 1
done = true
```
- The corpus targets use the coordinate `org.fixture/alpha`, which the test's `change()` fixture selects.
- The corpus test lives in `vibe-core` beside the reader, like the change-work corpus test. vibe-wire is not a vibe-core dependency and is not touched except by codegen.

**Tests and steps.**
1. Insert the registry block. Create the four corpus files.
2. Make sure `tools/jtd-codegen/jtd-codegen` exists in the worktree (see decisions), then run `cargo xtask codegen`. Keep the changes under `crates/vibe-wire/src/generated/format_id/`.
3. In `delta_cases.rs` add test `registered_delta_corpus_uses_the_actual_reader` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#DELTA-FORMAT-REGISTRATION")]`. Read `formats/REGISTRY.toml` from `Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")`, take `registry["format"]["change-delta"]` and assert `epoch` 1, `schema` `none`, `recoverable` false, `foreign_parsers` `ours`, `unknown_fields` `deny`, `sunset` `none`. Let `corpus = root.join(entry["corpus"].as_str().unwrap())`. Assert `std::fs::read_to_string(corpus.join("valid/representative.toml")).unwrap() == DELTA` and that it parses with `ChangeDelta::parse_str(.., &change())` into 4 operations. Then for `("semantic-gap/duplicate-id.toml", DeltaErrorKind::DuplicateId)`, `("semantic-gap/refused-key.toml", DeltaErrorKind::Field)`, `("structural-invalid/unknown-key.toml", DeltaErrorKind::Field)` assert the parse error kind.
4. In `PROP-080-overlay-operations-and-fold.xml` replace `<DELTA-FORMAT-REGISTRATION fact="true" status="spec/done">` with `<DELTA-FORMAT-REGISTRATION fact="true" status="impl/done">`.
5. Run the check, then the repository gate the check does not run: `cargo test -p vibe-wire --test format_registry_completeness` (must pass: registry and generated enum agree). Then `cargo fmt -p vibe-core` and `cargo clippy -p vibe-core --all-targets -- -D warnings`. Commit registry, corpus, generated code, test and spec together.

**Not in this entry.** A JTD schema, a vibe-wire reader or test, `formats/vocabularies.json`, the closure format (POLY-OVERLAY-CLOSE-1), and any change to `delta.rs`.

Entries that write `formats/REGISTRY.toml`, `crates/vibe-wire/src/generated/format_id/**`, `delta_cases.rs` or `PROP-080-overlay-operations-and-fold.xml` run one after another.
