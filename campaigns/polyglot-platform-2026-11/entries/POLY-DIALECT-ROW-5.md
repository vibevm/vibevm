# POLY-DIALECT-ROW-5

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe check` reports, in the cell `manifest_validity`, one Warning on `vibe.toml` with the field `compatibility.min_vibe_version`, the message "this package uses dialect sources or unit attributes but declares no [compatibility] min_vibe_version; released vibe versions before the first polyglot release refuse it" and the fix "set [compatibility] min_vibe_version to the first vibe release that reads these constructs", when the selected node is a package whose manifest has a dialect row or whose spec XML documents carry `kind`, `key`, `label` or a relation, and `min_vibe_version` is absent.

**Write.** `crates/vibe-check/src/checks/manifest_validity.rs`, `crates/vibe-check/src/checks/manifest_validity/polyglot.rs` (new), `crates/vibe-check/tests/polyglot_min_version.rs` (new), `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-check --test polyglot_min_version`

**Depends on.** POLY-DIALECT-ROW-2, POLY-MODEL-ATTRS

**Read first.**
- `crates/vibe-check/src/checks/manifest_validity.rs`: `ManifestValidityCheck::run` (the `if let Err(e) = Manifest::read(&manifest_path) { … }` block, then the lockfile check).
- `crates/vibe-check/src/lib.rs`: `Finding` (fields `check`, `severity`, `path`, `line`, `column`, `field`, `package`, `message`, `why`, `fix`), `CheckReport::push`, `check_project`, `CheckOptions`.
- `crates/vibe-core/src/manifest/document.rs`: `Manifest` fields `package` and `compatibility`; `crates/vibe-core/src/manifest/package.rs`: `Compatibility { min_vibe_version: Option<String>, requires_kinds }`.
- `crates/vibe-core/src/manifest/source_descriptor/mod.rs`: `dialect_rows(manifest)` (POLY-DIALECT-ROW-2).
- `crates/vibe-specdoc/src/unit_model.rs` (exists once POLY-MODEL-ATTRS is done): `pub fn has_model_attributes(doc: &SpecDoc) -> bool`, re-exported as `vibe_specdoc::has_model_attributes`.
- `crates/vibe-core/src/layout.rs`: `current_specs_root`, `is_generated_boot_output`.
- `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml`: POLYGLOT-PACKAGES-DECLARE-MIN-VERSION.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-081#POLYGLOT-PACKAGES-DECLARE-MIN-VERSION`. Status: it becomes impl/done in this entry (step 4); declaring the version and publishing stay the package author's and the owner's acts, which the fact describes and no code performs.

**Decisions already made.**
- The check before and after the work: no test target `polyglot_min_version` exists in `vibe-check` today, so cargo fails and the wrapper exits non-zero. After the work three tests run and pass.
- `manifest_validity.rs`: `if let Err(e) = Manifest::read(&manifest_path) { … }` becomes `match Manifest::read(&manifest_path) { Err(e) => { …the existing body unchanged… } Ok(manifest) => polyglot::check(project_root, &manifest, report), }`, and the file gains `mod polyglot;` after its `use` lines. Nothing else in the file changes.
- `crates/vibe-check/src/checks/manifest_validity/polyglot.rs`, exactly:
  ```rust
  //! A package that uses dialect sources or unit attributes declares the vibe
  //! release that reads them (PROP-081 #POLYGLOT-PACKAGES-DECLARE-MIN-VERSION).

  specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#POLYGLOT-PACKAGES-DECLARE-MIN-VERSION");

  use std::fs;
  use std::path::{Path, PathBuf};

  use specmark::spec;
  use vibe_core::manifest::Manifest;

  use crate::{CheckId, CheckReport, Finding, Severity};

  const MESSAGE: &str = "this package uses dialect sources or unit attributes but declares no [compatibility] min_vibe_version; released vibe versions before the first polyglot release refuse it";
  const FIX: &str = "set [compatibility] min_vibe_version to the first vibe release that reads these constructs";

  /// Warn when the selected package uses a construct released vibe versions refuse
  /// and declares no `min_vibe_version`.
  #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#POLYGLOT-PACKAGES-DECLARE-MIN-VERSION")]
  pub(super) fn check(project_root: &Path, manifest: &Manifest, report: &mut CheckReport) {
      if manifest.package.is_none() || manifest.compatibility.min_vibe_version.is_some() {
          return;
      }
      if vibe_core::manifest::dialect_rows(manifest).is_empty() && !has_unit_attributes(project_root) {
          return;
      }
      report.push(Finding {
          check: CheckId::ManifestValidity,
          severity: Severity::Warning,
          path: Some(PathBuf::from(Manifest::FILENAME)),
          line: None,
          column: None,
          field: Some("compatibility.min_vibe_version".to_string()),
          package: None,
          message: MESSAGE.to_string(),
          why: None,
          fix: Some(FIX.to_string()),
      });
  }

  /// Whether an XML spec document below the specs root (generated boot outputs
  /// aside, links not followed) carries a kind, a key, a label or a relation.
  /// A document that does not parse counts as carrying none.
  fn has_unit_attributes(project_root: &Path) -> bool {
      walkdir::WalkDir::new(project_root.join(vibe_core::layout::current_specs_root()))
          .follow_links(false)
          .into_iter()
          .filter_map(Result::ok)
          .filter(|entry| {
              entry.file_type().is_file()
                  && entry.path().extension().is_some_and(|extension| extension == "xml")
                  && entry
                      .path()
                      .strip_prefix(project_root)
                      .is_ok_and(|relative| !vibe_core::layout::is_generated_boot_output(relative))
          })
          .any(|entry| {
              fs::read_to_string(entry.path())
                  .ok()
                  .and_then(|text| vibe_specdoc::from_xml(&text).ok())
                  .is_some_and(|doc| vibe_specdoc::has_model_attributes(&doc))
          })
  }
  ```
- Only a node whose manifest has `[package]` is checked; a `[project]` never gets the finding. The walk runs only for a package that declares no `min_vibe_version` and has no dialect row. `vibe-check` already depends on `vibe-core`, `vibe-specdoc` and `walkdir`; no dependency is added.
- Gates: `vibe-check` is gated (no `unwrap`/`expect` in production code; the tests may); the new file starts with `specmark::scope!`; `check` has its edge; no new public item. File budget: `manifest_validity.rs` 256 lines (+4), `polyglot.rs` near 70. Run `cargo test -p vibe-check` (the existing `manifest_validity` tests stay green), `cargo fmt --all`, `cargo clippy -p vibe-check --all-targets -- -D warnings`. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Change `manifest_validity.rs` and create `manifest_validity/polyglot.rs` as decided.
2. Create `crates/vibe-check/tests/polyglot_min_version.rs` exactly:
   ```rust
   //! A polyglot package declares min_vibe_version (PROP-081 #POLYGLOT-PACKAGES-DECLARE-MIN-VERSION).

   specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#POLYGLOT-PACKAGES-DECLARE-MIN-VERSION");

   use std::fs;
   use std::path::Path;

   use vibe_check::{CheckId, CheckOptions, Finding, Severity, check_project};

   const MESSAGE: &str = "this package uses dialect sources or unit attributes but declares no [compatibility] min_vibe_version; released vibe versions before the first polyglot release refuse it";
   const PACKAGE: &str = "[package]\nname = 'session-policy'\ngroup = 'org.acme'\nkind = 'flow'\nversion = '1.0.0'\n";
   const DIALECT_ROW: &str = "\n[[package.sources]]\ndirectory = 'openspec'\nmedia = 'text/markdown'\ninterpretation = 'dialect'\nrole = 'spec'\nloading = 'scan'\ndialect = 'openspec'\nedition = '2.2'\nmount = 'openspec'\n";

   fn findings(manifest: &str, xml: Option<&str>) -> Vec<Finding> {
       let root = tempfile::tempdir().unwrap();
       fs::write(root.path().join("vibe.toml"), manifest).unwrap();
       if let Some(xml) = xml {
           let file = root.path().join("vibevm/vibespecs/common/A.xml");
           fs::create_dir_all(file.parent().unwrap()).unwrap();
           fs::write(file, xml).unwrap();
       }
       let opts = CheckOptions {
           now_unix_utc: Some(1_750_000_000),
           ..Default::default()
       };
       check_project(root.path(), &opts)
           .findings
           .into_iter()
           .filter(|finding| finding.check == CheckId::ManifestValidity && finding.message == MESSAGE)
           .collect()
   }

   fn kinded() -> &'static str {
       "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<spec xmlns=\"https://vibevm.org/spec/1\">\n  <title id=\"root\">A</title>\n  <section id=\"Idle\" title=\"Idle\" kind=\"req\">\n    <p>The system SHALL end a session.</p>\n  </section>\n</spec>\n"
   }

   #[test]
   fn a_package_with_a_dialect_row_and_no_min_version_is_warned() {
       let found = findings(&format!("{PACKAGE}{DIALECT_ROW}"), None);
       assert_eq!(found.len(), 1, "{found:?}");
       assert_eq!(found[0].severity, Severity::Warning);
       assert_eq!(found[0].path.as_deref(), Some(Path::new("vibe.toml")));
       assert_eq!(found[0].field.as_deref(), Some("compatibility.min_vibe_version"));
       assert_eq!(
           found[0].fix.as_deref(),
           Some("set [compatibility] min_vibe_version to the first vibe release that reads these constructs")
       );
       let declared = format!("{PACKAGE}{DIALECT_ROW}\n[compatibility]\nmin_vibe_version = '1.0.14'\n");
       assert!(findings(&declared, None).is_empty());
   }

   #[test]
   fn unit_attributes_in_a_spec_document_count_like_a_dialect_row() {
       assert_eq!(findings(PACKAGE, Some(kinded())).len(), 1);
       let plain = kinded().replace(" kind=\"req\"", "");
       assert!(findings(PACKAGE, Some(&plain)).is_empty());
   }

   #[test]
   fn a_project_is_never_warned() {
       let project = format!(
           "[project]\ngroup = 'org.acme'\nname = 'auth'\nversion = '1.0.0'\n{}",
           DIALECT_ROW.replace("[[package.sources]]", "[[project.sources]]")
       );
       assert!(findings(&project, Some(kinded())).is_empty());
   }
   ```
   (`tempfile` is a dev-dependency of `vibe-check`; `Finding` derives `Debug`.)
3. Run the check (3 passed), then `cargo test -p vibe-check`, `cargo fmt --all`, `cargo clippy -p vibe-check --all-targets -- -D warnings`.
4. In `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml` change `<POLYGLOT-PACKAGES-DECLARE-MIN-VERSION fact="true" status="spec/done">` to `<POLYGLOT-PACKAGES-DECLARE-MIN-VERSION fact="true" status="impl/done">` (once). Change no other byte. Commit the Write list together.

**Not in this entry.** Choosing the version number; refusing publication; checking dependencies' slots; any new cell (the finding belongs to `manifest_validity`); changing how `vibe.toml` parse errors are reported.

Entries that write `vibe-check` files (`crates/vibe-check/src/lib.rs`, `crates/vibe-check/src/checks/**`, `crates/vibe-check/tests/**`) run one after another, including the cell entries of POLY-COEXIST, POLY-MODEL, POLY-LINK and POLY-DIALECT-MIRROR.
