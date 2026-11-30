# POLY-DIALECT-MIRROR-3

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe check` has the cell `lowered_mirror` (`CheckId::LoweredMirror`, appended last): for each dialect row of the selected node it lowers and renders the source tree in memory and compares it with the mount directory; a missing directory, a missing, extra or different file gives one Warning per row (path the mount directory, message ``stale lowered mirror `{mount}`; run `vibe reinstall` ``, fix `run vibe reinstall`), a mount directory without `LOWERED.toml` gives an Error, and a row whose edition no recipe reads gives an Error at the row's directory with the message of UNSUPPORTED-EDITION-REFUSES; the cell writes nothing.

**Write.** `crates/vibe-check/Cargo.toml`, `Cargo.lock`, `crates/vibe-check/src/checks/lowered_mirror.rs` (new), `crates/vibe-check/src/checks/lowered_mirror/tests.rs` (new), `crates/vibe-check/src/checks/mod.rs`, `crates/vibe-check/src/lib.rs`, `crates/vibe-check/src/lib_tests.rs`, `crates/vibe-check/tests/check_cells_oracle.rs`, `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-check --lib checks::lowered_mirror::tests`

**Depends on.** POLY-DIALECT-MIRROR-2, POLY-DIALECT-SCAN-2, POLY-DIALECT-CLI-2, POLY-DIALECT-SLOT-2, POLY-DIALECT-ROW-5 (it also writes `vibe-check`), POLY-OPENSPEC-BASELINE

**Read first.**
- `crates/vibe-check/src/lib.rs`: `enum CheckId` (last variant `SystemPrompt` at 3bf4a7285), `CheckId::as_str`, `CheckId::all`, the `pub use checks::{…}` list, `all_checks` and its doctest `assert_eq!(checks.len(), 24);`, `Finding` (fields `check`, `severity`, `path`, `line`, `column`, `field`, `package`, `message`, `why`, `fix`).
- `crates/vibe-check/src/lib_tests.rs`: `registration_matches_the_historical_dispatch_order`; `crates/vibe-check/tests/check_cells_oracle.rs`: `each_cell_reports_its_own_check_id`, `all_checks_registers_every_cell_in_dispatch_order`, `empty_project_yields_exactly_the_manifest_validity_error` (every cell must find nothing in an empty directory).
- `crates/vibe-check/src/checks/manifest_epoch.rs`: the shape of a cell (`#[cell(seam = "Check", variant = "…")]`, `impl Check`); `crates/vibe-check/src/checks/mod.rs`: the `pub mod` and `pub use` lists; `crates/vibe-check/src/test_support.rs`: `opts`, `write_minimal_project`.
- `crates/vibe-workspace/src/install/dialect_mirror.rs` (POLY-DIALECT-MIRROR-1): `node_rows` and the generated-directory test this cell mirrors.
- `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml`: MIRROR-CHECK, UNSUPPORTED-EDITION-REFUSES, DIALECT-SOURCE-TREE, EDITION-AREA, LOWERED-TREE.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-081#MIRROR-CHECK`, and the facts that every walker, writer and comparer now satisfies: `#UNSUPPORTED-EDITION-REFUSES` (materialisation: POLY-DIALECT-SLOT-1/-2; install and reinstall: POLY-DIALECT-MIRROR-1/-2; the facts observation: POLY-DIALECT-SCAN-2; `vibe dialect check`: POLY-DIALECT-CLI-2; `vibe check`: this entry), `#EDITION-AREA` (the five walkers: materialiser, facts scan, host mirror, this cell, `vibe dialect check`, all through `capture_dialect_tree` or `vibe_dialect::source_tree`), `#LOWERED-TREE` (the two writers and the two comparers of a lowered tree), `#DIALECT-AND-EDITION` (the name grammar the row reader of POLY-DIALECT-ROW-1 enforces and the `<dialect>/<edition>` form of the recipe id) and `#DIALECT-NEVER-GUESSED` (every place that lowers starts from a dialect row; POLY-DIALECT-MIRROR-2 shows that an `openspec/` directory without a row is not lowered). Status: all six become impl/done in this entry (step 5); this is the last entry of the milestone, so every walker, writer and reader those facts name exists when it runs. `#DIALECT-SOURCE-TREE` stays `spec/done` here: its rule that a query rechecks the captured bytes before it answers also binds the `vibe change` queries of POLY-LINK-CHANGES, which lower the host's dialect sources and may land before this entry; the lead marks it at milestone close (research/OPEN-FACTS.md).

**Decisions already made.**
- The check before and after the work: no module `checks::lowered_mirror::tests` exists today, so the wrapper exits 1. After the work three tests run and pass.
- `crates/vibe-check/Cargo.toml`: add, under `[dependencies]` after `vibe-facts.workspace = true`, the comment line `# The lowered tree a dialect row derives, compared with the host mirror (PROP-081 #MIRROR-CHECK).` and `vibe-dialect.workspace = true`; commit the resulting `Cargo.lock`.
- The selected node is the project root the cell runs on; a member's rows are checked when `vibe check` is pointed at the member.
- `crates/vibe-check/src/checks/lowered_mirror.rs`, exactly:
  ```rust
  //! Check — the host mirror of each dialect row of the selected node is the
  //! tree this vibe derives (PROP-081 #MIRROR-CHECK). The cell writes nothing.

  specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#MIRROR-CHECK");

  use std::collections::BTreeMap;
  use std::fs;
  use std::path::{Path, PathBuf};

  use specmark::cell;
  use vibe_core::manifest::{Manifest, SourceDescriptor, dialect_rows, mount_directory};
  use vibe_dialect::{LOWERED_MANIFEST_FILE, render_tree};

  use crate::{Check, CheckId, CheckOptions, CheckReport, Finding, Severity};

  /// The [`CheckId::LoweredMirror`] cell.
  ///
  /// For each dialect row of the node's manifest, in manifest order: an edition
  /// no recipe reads is an Error at the row's directory; a mount directory that
  /// exists without `LOWERED.toml` is an Error at the mount directory; otherwise
  /// the source tree is lowered and rendered in memory, and any difference from
  /// the regular files of the mount directory is one Warning. A manifest that
  /// does not parse is left to `manifest_validity`.
  #[cell(seam = "Check", variant = "lowered-mirror")]
  pub struct LoweredMirrorCheck;

  fn node_rows(manifest: &Manifest) -> &[SourceDescriptor] {
      match &manifest.package {
          Some(package) => package.sources.as_deref(),
          None => manifest
              .project
              .as_ref()
              .and_then(|project| project.sources.as_deref()),
      }
      .unwrap_or(&[])
  }

  fn finding(severity: Severity, path: &str, message: String, fix: Option<&str>) -> Finding {
      Finding {
          check: CheckId::LoweredMirror,
          severity,
          path: Some(PathBuf::from(path)),
          line: None,
          column: None,
          field: None,
          package: None,
          message,
          why: None,
          fix: fix.map(str::to_string),
      }
  }

  /// Every regular file below `directory`, by `/`-separated relative path; links
  /// are not followed. `None` when a directory or a file cannot be read.
  fn regular_files(directory: &Path) -> Option<BTreeMap<String, Vec<u8>>> {
      let mut files = BTreeMap::new();
      let mut pending = vec![(directory.to_path_buf(), String::new())];
      while let Some((path, relative)) = pending.pop() {
          for entry in fs::read_dir(&path).ok()? {
              let entry = entry.ok()?;
              let kind = entry.file_type().ok()?;
              let name = entry.file_name().to_str()?.to_string();
              let child = if relative.is_empty() {
                  name
              } else {
                  format!("{relative}/{name}")
              };
              if kind.is_dir() {
                  pending.push((entry.path(), child));
              } else if kind.is_file() {
                  files.insert(child, fs::read(entry.path()).ok()?);
              }
          }
      }
      Some(files)
  }

  impl Check for LoweredMirrorCheck {
      fn id(&self) -> CheckId {
          CheckId::LoweredMirror
      }

      fn run(&self, project_root: &Path, _opts: &CheckOptions, report: &mut CheckReport) {
          let Ok(manifest) = Manifest::read(&project_root.join(Manifest::FILENAME)) else {
              return;
          };
          let rows = node_rows(&manifest);
          for (row, source) in dialect_rows(&manifest) {
              let directory = row.selector().path();
              let (Some(recipe), Some(area)) = (
                  vibe_dialect::recipe(&source.dialect, &source.edition),
                  vibe_dialect::area(&source.dialect, &source.edition),
              ) else {
                  report.push(finding(
                      Severity::Error,
                      directory,
                      format!(
                          "the source row for `{directory}` names the dialect edition `{}/{}`, which this vibe does not read; `vibe dialect list` shows the editions it reads",
                          source.dialect, source.edition
                      ),
                      None,
                  ));
                  continue;
              };
              let mount = mount_directory(&source.mount);
              let target = project_root.join(&mount);
              let on_disk = match fs::symlink_metadata(&target) {
                  Err(_) => None,
                  Ok(metadata)
                      if metadata.is_dir()
                          && fs::symlink_metadata(target.join(LOWERED_MANIFEST_FILE))
                              .is_ok_and(|file| file.is_file()) =>
                  {
                      regular_files(&target)
                  }
                  Ok(_) => {
                      report.push(finding(
                          Severity::Error,
                          &mount,
                          format!(
                              "the directory `{mount}` exists but holds no LOWERED.toml; move its files out, then run `vibe reinstall`"
                          ),
                          None,
                      ));
                      continue;
                  }
              };
              let tree = match vibe_facts::capture_dialect_tree(project_root, directory, area, rows) {
                  Ok(tree) => tree,
                  Err(error) => {
                      report.push(finding(
                          Severity::Error,
                          directory,
                          format!("cannot read the dialect source `{directory}`: {error}"),
                          None,
                      ));
                      continue;
                  }
              };
              let rendered: BTreeMap<String, Vec<u8>> =
                  render_tree(recipe.id(), directory, &tree, &recipe.lower(&tree))
                      .into_iter()
                      .map(|file| (file.path, file.bytes))
                      .collect();
              if on_disk.as_ref() != Some(&rendered) {
                  report.push(finding(
                      Severity::Warning,
                      &mount,
                      format!("stale lowered mirror `{}`; run `vibe reinstall`", source.mount),
                      Some("run vibe reinstall"),
                  ));
              }
          }
      }
  }

  #[cfg(test)]
  mod tests;
  ```
  (`{mount}` of the Warning is the mount name, as in the `lowered-stale` message; `{directory}` of the Error is the mount directory, as in CARRIED-MIRROR-UNTRUSTED. A directory or file that cannot be read makes the mirror differ, so it warns; a dialect source that cannot be read is an Error, as every file-system failure of a cell is — that message is this entry's, PROP-081 names none.)
- `checks/mod.rs`: `pub mod lowered_mirror;` and `pub use lowered_mirror::LoweredMirrorCheck;`, each in alphabetical place (after `lockfile_files`). `lib.rs`: `CheckId` gains as its last variant
  ```rust
      /// PROP-081 #MIRROR-CHECK — the host mirror of each dialect row of the
      /// selected node is the tree this vibe derives: a stale mirror warns to
      /// `vibe reinstall`; an authored mount directory or an edition no recipe
      /// reads is an error.
      LoweredMirror,
  ```
  `as_str` gains `CheckId::LoweredMirror => "lowered_mirror",`, `all()` and `all_checks()` gain `CheckId::LoweredMirror` / `Box::new(LoweredMirrorCheck)` at their end, the `pub use checks::{…}` list gains `LoweredMirrorCheck` in alphabetical place, and the doctest of `all_checks` asserts one more cell than the number it holds when this entry starts (24 at 3bf4a7285; other milestones append cells too, so read the file). New cells are appended, never inserted: the tail of every list is whatever the file holds when this entry starts, followed by the new cell.
- `lib_tests.rs` `registration_matches_the_historical_dispatch_order` and `tests/check_cells_oracle.rs` `all_checks_registers_every_cell_in_dispatch_order` append `CheckId::LoweredMirror` at the tail of their lists; `each_cell_reports_its_own_check_id` imports `LoweredMirrorCheck` and appends `(Box::new(LoweredMirrorCheck), CheckId::LoweredMirror)`. The oracle's empty-directory and minimal-project tests stay as they are: the cell finds nothing without a manifest or without a dialect row.
- Gates: `vibe-check` is gated (no `unwrap`/`expect` in production code); the cell carries its `#[cell]` manifest and is driven by `check_cells_oracle.rs` (conform `cell-has-oracle`). File budgets: `lib.rs` 522 (+~9), `lowered_mirror.rs` about 160. Run `cargo test -p vibe-check` (unit tests, the oracle and the `all_checks` doctest), `cargo fmt --all`, `cargo clippy -p vibe-check --all-targets -- -D warnings`. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. `Cargo.toml`, the cell, its registration and the two pinned lists, as decided.
2. Create `crates/vibe-check/src/checks/lowered_mirror/tests.rs` exactly:
   ```rust
   //! The cell `lowered_mirror` (PROP-081 #MIRROR-CHECK).

   specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#MIRROR-CHECK");

   use std::fs;
   use std::path::{Path, PathBuf};

   use vibe_dialect::{SourceFile, SourceTree, recipe, render_tree};

   use super::LoweredMirrorCheck;
   use crate::test_support::{opts, write_minimal_project};
   use crate::{Check, CheckId, CheckReport, Finding, Severity};

   const SPEC: &str = "# Session\n\n## Purpose\n\nSessions keep a signed-in user recognised between requests for a limited time.\n\n## Requirements\n\n### Requirement: Idle timeout\n\nThe system SHALL end a session after 15 minutes without activity.\n\n#### Scenario: Active session is kept\n\n- **WHEN** a request arrives within 15 minutes\n- **THEN** the session stays open\n";

   const ROW: &str = "\n[[project.sources]]\ndirectory = 'openspec'\nmedia = 'text/markdown'\ninterpretation = 'dialect'\nrole = 'spec'\nloading = 'scan'\ndialect = 'openspec'\nedition = '2.2'\nmount = 'openspec'\n";

   const UNREAD: &str = "\n[[project.sources]]\ndirectory = 'other'\nmedia = 'text/markdown'\ninterpretation = 'dialect'\nrole = 'spec'\nloading = 'scan'\ndialect = 'openspec'\nedition = '9.9'\nmount = 'other'\n";

   const MIRROR: &str = "vibevm/vibespecs/openspec";

   fn write(root: &Path, rel: &str, body: &[u8]) {
       let path = root.join(rel);
       fs::create_dir_all(path.parent().unwrap()).unwrap();
       fs::write(path, body).unwrap();
   }

   fn project(rows: &str) -> tempfile::TempDir {
       let root = tempfile::tempdir().unwrap();
       write(
           root.path(),
           "vibe.toml",
           format!("[project]\ngroup = 'org.acme'\nname = 'auth'\nversion = '1.0.0'\n{rows}").as_bytes(),
       );
       write(root.path(), "openspec/specs/session/spec.md", SPEC.as_bytes());
       root
   }

   /// Write the mirror exactly as `render_tree` gives it.
   fn write_mirror(root: &Path) {
       let input = SourceTree {
           files: vec![SourceFile {
               path: "specs/session/spec.md".into(),
               bytes: SPEC.as_bytes().to_vec(),
           }],
       };
       let recipe = recipe("openspec", "2.2").unwrap();
       for file in render_tree(recipe.id(), "openspec", &input, &recipe.lower(&input)) {
           write(root, &format!("{MIRROR}/{}", file.path), &file.bytes);
       }
   }

   fn findings(root: &Path) -> Vec<Finding> {
       let mut report = CheckReport::default();
       LoweredMirrorCheck.run(root, &opts(), &mut report);
       report.findings
   }

   fn assert_stale(found: &[Finding]) {
       assert_eq!(found.len(), 1, "{found:?}");
       let finding = &found[0];
       assert_eq!(finding.check, CheckId::LoweredMirror);
       assert_eq!(finding.severity, Severity::Warning);
       assert_eq!(finding.path, Some(PathBuf::from(MIRROR)));
       assert_eq!(finding.line, None);
       assert_eq!(finding.message, "stale lowered mirror `openspec`; run `vibe reinstall`");
       assert_eq!(finding.fix.as_deref(), Some("run vibe reinstall"));
   }

   #[test]
   fn a_current_mirror_and_a_node_without_dialect_rows_give_nothing() {
       let root = project(ROW);
       write_mirror(root.path());
       assert!(findings(root.path()).is_empty());
       let plain = tempfile::tempdir().unwrap();
       write_minimal_project(plain.path());
       assert!(findings(plain.path()).is_empty());
   }

   #[test]
   fn a_missing_extra_or_changed_file_gives_one_warning_per_row() {
       let missing = project(ROW);
       assert_stale(&findings(missing.path()));
       assert!(!missing.path().join(MIRROR).exists(), "the cell writes nothing");

       let extra = project(ROW);
       write_mirror(extra.path());
       write(extra.path(), &format!("{MIRROR}/stray.xml"), b"<spec/>");
       assert_stale(&findings(extra.path()));

       let changed = project(ROW);
       write_mirror(changed.path());
       fs::write(document_of(changed.path()), b"edited by hand").unwrap();
       assert_stale(&findings(changed.path()));

       let gone = project(ROW);
       write_mirror(gone.path());
       fs::remove_file(document_of(gone.path())).unwrap();
       assert_stale(&findings(gone.path()));
   }

   /// The first lowered document of the mirror.
   fn document_of(root: &Path) -> PathBuf {
       fs::read_dir(root.join(MIRROR))
           .unwrap()
           .map(|entry| entry.unwrap().path())
           .find(|path| path.extension().is_some_and(|extension| extension == "xml"))
           .unwrap()
   }

   #[test]
   fn an_authored_mount_directory_and_an_unread_edition_are_errors() {
       let authored = project(ROW);
       write(authored.path(), &format!("{MIRROR}/notes.md"), b"# Notes\n");
       let found = findings(authored.path());
       assert_eq!(found.len(), 1, "{found:?}");
       assert_eq!(found[0].severity, Severity::Error);
       assert_eq!(found[0].path, Some(PathBuf::from(MIRROR)));
       assert_eq!(
           found[0].message,
           "the directory `vibevm/vibespecs/openspec` exists but holds no LOWERED.toml; move its files out, then run `vibe reinstall`"
       );
       assert_eq!(found[0].fix, None);

       let unread = project(&format!("{ROW}{UNREAD}"));
       write_mirror(unread.path());
       let found = findings(unread.path());
       assert_eq!(found.len(), 1, "{found:?}");
       assert_eq!(found[0].severity, Severity::Error);
       assert_eq!(found[0].path, Some(PathBuf::from("other")));
       assert_eq!(
           found[0].message,
           "the source row for `other` names the dialect edition `openspec/9.9`, which this vibe does not read; `vibe dialect list` shows the editions it reads"
       );
   }
   ```
   (`CheckId` derives `PartialEq` and `Debug`, `Finding` derives `Debug`; `tempfile` is a dev-dependency of `vibe-check`. In the `changed` case a lowered document of the mirror is edited; in the `gone` case it is deleted.)
3. Run the check (3 passed), then the commands of the gates.
4. Confirm with `bash tools/cargo-test-ran.sh -p vibe-check --test check_cells_oracle` that the oracle passes with the new cell.
5. In `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml` change `status="spec/done"` to `status="impl/done"` in `<MIRROR-CHECK fact="true" status="spec/done">`, `<UNSUPPORTED-EDITION-REFUSES fact="true" status="spec/done">`, `<EDITION-AREA fact="true" status="spec/done">`, `<LOWERED-TREE fact="true" status="spec/done">`, `<DIALECT-AND-EDITION fact="true" status="spec/done">` and `<DIALECT-NEVER-GUESSED fact="true" status="spec/done">` (each once). Change no other byte. Commit the Write list together.

**Not in this entry.** Writing or repairing the mirror (POLY-DIALECT-MIRROR-1); the mirrors of other nodes than the one checked; the slot side (POLY-DIALECT-SLOT-3 and -4 judge slot currency).

Entries that write any file of `crates/vibe-check`, `Cargo.lock` or `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml` run one after another.
