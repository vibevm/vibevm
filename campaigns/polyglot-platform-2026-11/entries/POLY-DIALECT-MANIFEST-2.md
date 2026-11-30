# POLY-DIALECT-MANIFEST-2

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `LOWERED.toml` is the registered format `lowered-manifest` (epoch 1, `schema = "none"`, recoverable, `foreign_parsers = "ours"`, `unknown_fields = "deny"`, corpus `formats/corpora/lowered-manifest/e1`), the generated `FormatId` has its variant, and the corpus files `valid`, `structural-invalid` and `semantic-gap` are read by `LoweredManifest::parse` with the expected result.

**Write.** `formats/REGISTRY.toml`, `formats/corpora/lowered-manifest/e1/valid/representative.toml` (new), `formats/corpora/lowered-manifest/e1/structural-invalid/unknown-key.toml` (new), `formats/corpora/lowered-manifest/e1/semantic-gap/change-on-baseline.toml` (new), `formats/corpora/lowered-manifest/e1/semantic-gap/unsorted-documents.toml` (new), `crates/vibe-wire/src/generated/**`, `crates/vibe-dialect/tests/lowered_manifest_corpus.rs` (new), `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-dialect --test lowered_manifest_corpus`

**Depends on.** POLY-DIALECT-MANIFEST-1

**Read first.**
- `formats/REGISTRY.toml`: the header comment (per-record keys), the section `# ── Derived workspace state ──` with `[format.slot-record]` and `[format.boot-artifact-transaction]`, and `[format.change-work]` (a `schema = "none"` record with a corpus and `unknown_fields = "deny"`).
- `formats/corpora/change-work/e1/` (its `valid`, `semantic-gap`, `structural-invalid` files) and `crates/vibe-core/src/manifest/change/m_02_b_2_cases.rs` (the test near its end that reads `REGISTRY.toml` and the corpus with the real reader): the pattern this entry copies.
- `xtask/src/codegen/mod.rs`: `run_codegen` calls `find_jtd_codegen` before anything else, so `cargo xtask codegen` needs the binary even for a `schema = "none"` format; `xtask/src/codegen/format_id.rs`: `FormatId` is emitted from the registry in the same run.
- `crates/vibe-wire/tests/format_registry_completeness.rs`: `format_id_completeness` (registry and `FormatId` must agree).
- `crates/vibe-dialect/src/manifest.rs` and `src/manifest/tests.rs` (POLY-DIALECT-MANIFEST-1): `LoweredManifest::parse`, `ManifestError`, the text `EXPECTED`.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-081#LOWERED-MANIFEST-FORMAT-REGISTRATION`. Status: it becomes impl/done in this entry (step 5).

**Decisions already made.**
- The check before and after the work: no test target `lowered_manifest_corpus` exists today, so cargo fails and the wrapper exits non-zero. After the work two tests run and pass.
- Registry block, inserted directly after the `[format.boot-artifact-transaction]` block (after its `sunset = "none"` line and the blank line that follows it), exactly:
  ```toml
  # `vibevm/vibespecs/<mount>/LOWERED.toml`, the manifest of the lowered tree of a
  # dialect source (PROP-081 `#LOWERED-MANIFEST`). Derived data: deleting it and
  # lowering again rebuilds it without a human, so it is recoverable.
  [format.lowered-manifest]
  epoch = 1
  schema = "none"
  recoverable = true
  foreign_parsers = "ours"
  unknown_fields = "deny"
  corpus = "formats/corpora/lowered-manifest/e1"
  sunset = "none"

  ```
- Hidden prerequisite: `cargo xtask codegen` needs the gitignored binary `tools/jtd-codegen/jtd-codegen` (`jtd-codegen.exe` on Windows) in the worktree. If it is missing, copy it from the main checkout's `tools/jtd-codegen/` or install it per `tools/jtd-codegen/README.md` (which points at `vibevm/vibepacks/org.vibevm.ai-native/jtd-codegen/v1.0.13/README.md`). The run regenerates every generated tree; the only expected change is the new variant `LoweredManifest` (id `lowered-manifest`) in `crates/vibe-wire/src/generated/format_id/`. Keep exactly what it writes under `crates/vibe-wire/src/generated/`; if anything else under `generated/` changes, the run used a different binary, and the failure note names it.
- Corpus files (exact bytes, each ending with one line feed):
  - `valid/representative.toml`: the text of the constant `EXPECTED` of `crates/vibe-dialect/src/manifest/tests.rs`, byte for byte (two documents, `007-remember-me/spec` then `session`).
  - `structural-invalid/unknown-key.toml`:
    ```toml
    schema = 1
    recipe = "openspec/2.2#1"
    converter_recipe = "specdoc/4"
    source_directory = "openspec"

    [[document]]
    path = "session"
    space = "baseline"
    source = "specs/session/spec.md"
    source_sha256 = "sha256:1111111111111111111111111111111111111111111111111111111111111111"
    output_sha256 = "sha256:2222222222222222222222222222222222222222222222222222222222222222"

    [[document.unit]]
    id = "Idle_timeout"
    start_line = 9
    end_line = 21
    weight = 2
    ```
  - `semantic-gap/change-on-baseline.toml`: the same text without the line `weight = 2`, and with the line `change = "remember-me"` inserted directly after `space = "baseline"`.
  - `semantic-gap/unsorted-documents.toml`: the same text without the line `weight = 2`, followed by:
    ```toml

    [[document]]
    path = "alpha"
    space = "baseline"
    source = "specs/alpha/spec.md"
    source_sha256 = "sha256:1111111111111111111111111111111111111111111111111111111111111111"
    output_sha256 = "sha256:2222222222222222222222222222222222222222222222222222222222222222"
    ```
- `wire-diff` (self-check) requires every named corpus home to exist; it does after this entry. With `public = false` in `formats/EPOCHS.toml` the new corpus is reported, not refused; no break note is needed.
- Gates: `crates/vibe-wire` is exempt from conform (generated code); the new test file starts with `specmark::scope!`. Run `cargo test -p vibe-wire --test format_registry_completeness`, `cargo xtask check-codegen`, `cargo fmt --all`, `cargo clippy -p vibe-dialect --all-targets -- -D warnings`. `cargo xtask check-codegen` runs the codegen again and then `git diff --exit-code` over the generated directories, which compares the working tree with the index: stage the regenerated files first (`git add formats/REGISTRY.toml crates/vibe-wire/src/generated`), or it fails on the very change this entry makes. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Insert the registry block; create the four corpus files.
2. Run `cargo xtask codegen` (with the binary in place) and keep the result under `crates/vibe-wire/src/generated/`.
3. Create `crates/vibe-dialect/tests/lowered_manifest_corpus.rs` exactly:
   ```rust
   //! The registered format lowered-manifest and its corpus, read by the real
   //! reader (PROP-081 #LOWERED-MANIFEST-FORMAT-REGISTRATION).

   specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#LOWERED-MANIFEST-FORMAT-REGISTRATION");

   use std::path::{Path, PathBuf};

   use vibe_dialect::{LoweredManifest, ManifestError};

   fn repo() -> PathBuf {
       PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
   }

   fn read(path: &Path) -> String {
       std::fs::read_to_string(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
   }

   #[test]
   fn the_registry_names_the_format_and_its_corpus() {
       let registry: toml::Table = toml::from_str(&read(&repo().join("formats/REGISTRY.toml"))).unwrap();
       let entry = &registry["format"]["lowered-manifest"];
       assert_eq!(entry["epoch"].as_integer(), Some(1));
       assert_eq!(entry["schema"].as_str(), Some("none"));
       assert_eq!(entry["recoverable"].as_bool(), Some(true));
       assert_eq!(entry["foreign_parsers"].as_str(), Some("ours"));
       assert_eq!(entry["unknown_fields"].as_str(), Some("deny"));
       assert_eq!(entry["corpus"].as_str(), Some("formats/corpora/lowered-manifest/e1"));
       assert_eq!(entry["sunset"].as_str(), Some("none"));
   }

   #[test]
   fn the_corpus_is_read_by_the_real_reader() {
       let corpus = repo().join("formats/corpora/lowered-manifest/e1");
       let text = read(&corpus.join("valid/representative.toml"));
       let manifest = LoweredManifest::parse(&text).unwrap();
       assert_eq!(manifest.documents.len(), 2);
       assert_eq!(manifest.to_toml(), text);
       let invalid = |key: &str, reason: &'static str| ManifestError::InvalidValue {
           key: key.to_string(),
           reason,
       };
       for (file, error) in [
           (
               "structural-invalid/unknown-key.toml",
               ManifestError::UnknownKey("document.unit.weight".to_string()),
           ),
           (
               "semantic-gap/change-on-baseline.toml",
               invalid(
                   "document.change",
                   "must be present exactly when `space` is `change` or `closed`",
               ),
           ),
           (
               "semantic-gap/unsorted-documents.toml",
               invalid("document.path", "must be sorted in byte order and occur once"),
           ),
       ] {
           assert_eq!(LoweredManifest::parse(&read(&corpus.join(file))), Err(error), "{file}");
       }
   }
   ```
4. Run the check (2 passed), then `cargo test -p vibe-wire --test format_registry_completeness`, `git add formats/REGISTRY.toml crates/vibe-wire/src/generated`, `cargo xtask check-codegen` (exit 0: the staged generated files are what the codegen writes), `cargo fmt --all`, `cargo clippy -p vibe-dialect --all-targets -- -D warnings`.
5. In `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml` change `<LOWERED-MANIFEST-FORMAT-REGISTRATION fact="true" status="spec/done">` to `<LOWERED-MANIFEST-FORMAT-REGISTRATION fact="true" status="impl/done">` (once). Change no other byte. Commit the Write list together.

**Not in this entry.** A JTD schema or a serde type in `vibe-wire` for the format; a dependency of `vibe-dialect` on `vibe-wire`; any reader outside `vibe-dialect`; a break note under `formats/breaks/`.

Entries that write `formats/REGISTRY.toml`, `crates/vibe-wire/src/generated/**` or `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml` run one after another, including the format-registering entries of POLY-OVERLAY and POLY-OPENSPEC.
