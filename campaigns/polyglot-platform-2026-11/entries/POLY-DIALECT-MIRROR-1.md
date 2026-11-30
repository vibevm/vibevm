# POLY-DIALECT-MIRROR-1

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** Every boot regeneration of a workspace (`regenerate_boot_from_traced_prepared` and `regenerate_boot_from_bound_native`, behind `vibe install`, `vibe reinstall` and every other command that regenerates boot) first calls `install::dialect_mirror::write_host_mirrors`, which checks and renders every dialect row of every node before it writes anything (refusing an edition no recipe reads and a mount directory without `LOWERED.toml`), then makes each mount directory hold exactly the files `render_tree` gives: absent or different files are written, equal files are left alone, every other regular file and every directory that became empty are deleted; a row with Error diagnostics prints one line on standard error.

**Write.** `crates/vibe-workspace/src/install/dialect_mirror.rs` (new), `crates/vibe-workspace/src/install/dialect_mirror/tests.rs` (new), `crates/vibe-workspace/src/install.rs`, `crates/vibe-workspace/src/install/bootgen.rs`, `crates/vibe-workspace/src/install/bootgen/native_managed.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-workspace --lib install::dialect_mirror::tests`

**Depends on.** POLY-DIALECT-SLOT-1, POLY-DIALECT-SCAN-1, POLY-DIALECT-TREE-1, POLY-OPENSPEC-BASELINE

**Read first.**
- `crates/vibe-workspace/src/install/bootgen.rs`: `regenerate_boot_from_traced_prepared` (its first statement `super::source_admission::validate_source_admission(workspace, resolution, spec_format)?;`).
- `crates/vibe-workspace/src/install/bootgen/native_managed.rs`: `regenerate_boot_from_bound_native` (the statement `super::super::source_admission::validate_source_admission(workspace, resolution, spec_format)?;`).
- `crates/vibe-workspace/src/install.rs`: the module list (`mod source_admission;` …).
- `crates/vibe-workspace/src/lib.rs`: `Workspace::iter_nodes() -> impl Iterator<Item = (&str, &Manifest)>`, `Workspace::node_abs_path(rel)`; `src/discovery.rs`: `Workspace::discover`; `src/errors.rs`: `WorkspaceError::Io { path, reason }`, `WorkspaceError::SpecMaterialization { path, reason }`; `src/safe_file.rs`: `preflight_absent_or_regular`, `read_optional`.
- `crates/vibe-workspace/src/vibedeps/derived/dialect.rs` (POLY-DIALECT-SLOT-1): the refusal texts of `lower_slot`, which this file repeats for the host.
- `crates/vibe-facts/src/scan/dialect.rs`: `capture_dialect_tree` (the one host walker); `crates/vibe-dialect/src/tree.rs`: `render_tree`, `RenderedFile`, `LOWERED_MANIFEST_FILE`.
- `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml`: HOST-MIRROR-WRITE, UNSUPPORTED-EDITION-REFUSES, CARRIED-MIRROR-UNTRUSTED (its second message); `vibevm/vibespecs/common/PROP-079-dialect-names-and-addresses.xml`: MOUNT-DIRECTORY-IS-GENERATED.

**Spec.** In part `spec://org.vibevm.core/vibevm/common/PROP-081#HOST-MIRROR-WRITE` (the writer and its place before boot regeneration; the command-level test and the status edit are POLY-DIALECT-MIRROR-2) and `spec://org.vibevm.core/vibevm/common/PROP-079#MOUNT-DIRECTORY-IS-GENERATED` (the host side). No status changes here.

**Decisions already made.**
- The check before and after the work: no module `install::dialect_mirror::tests` exists today, so the wrapper exits 1. After the work four tests run and pass.
- Which node: HOST-MIRROR-WRITE writes the mirror of every dialect row of every workspace node that `vibe install` and `vibe reinstall` regenerate (for a single-project workspace, the selected node). Boot regeneration receives a `Workspace` and regenerates every node of it, so the mirror is written for every node of `workspace.iter_nodes()`, in that order (a standalone project has one node, the selected one). Each node's rows are taken in manifest order.
- Where: in `install.rs` add `mod dialect_mirror;` after `mod source_admission;`. In `regenerate_boot_from_traced_prepared`, directly after its `validate_source_admission` statement, add `super::dialect_mirror::write_host_mirrors(workspace)?;`; in `regenerate_boot_from_bound_native`, directly after its `validate_source_admission` statement, add `super::super::dialect_mirror::write_host_mirrors(workspace)?;`. Every caller of boot regeneration (install, reinstall, update, uninstall, init) therefore writes the mirror first; a later failure of boot regeneration does not roll the mirror back (it is derived from the sources as they are).
- `crates/vibe-workspace/src/install/dialect_mirror.rs`, exactly:
  ```rust
  //! The host mirror (PROP-081 #HOST-MIRROR-WRITE): the lowered tree of every
  //! dialect row of the workspace's nodes, written before boot regeneration.

  specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#HOST-MIRROR-WRITE");

  use std::collections::BTreeSet;
  use std::fs;
  use std::path::{Path, PathBuf};

  use specmark::spec;
  use vibe_core::manifest::{Manifest, SourceDescriptor, dialect_rows, mount_directory};
  use vibe_dialect::{LOWERED_MANIFEST_FILE, RenderedFile, Severity, render_tree};

  use crate::{Workspace, WorkspaceError, safe_file};

  /// One row's rendered tree, prepared before anything is written.
  struct Mirror {
      /// The declared directory of the row, as its manifest writes it.
      directory: String,
      /// The mount directory, absolute.
      target: PathBuf,
      files: Vec<RenderedFile>,
      /// How many diagnostics of severity Error the lowering reported.
      errors: usize,
  }

  fn refused(path: &Path, reason: String) -> WorkspaceError {
      WorkspaceError::SpecMaterialization {
          path: path.to_path_buf(),
          reason,
      }
  }

  fn io(path: &Path, error: impl std::fmt::Display) -> WorkspaceError {
      WorkspaceError::Io {
          path: path.to_path_buf(),
          reason: error.to_string(),
      }
  }

  /// The source rows of a node: `[[package.sources]]` of a package, else
  /// `[[project.sources]]`.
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

  /// Write the mirror of every dialect row of every node of `workspace`. Every
  /// row is checked, captured, lowered and rendered first, so a refusal writes
  /// nothing; then each mount directory is made to hold exactly its rendered files.
  #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#HOST-MIRROR-WRITE")]
  pub(crate) fn write_host_mirrors(workspace: &Workspace) -> Result<(), WorkspaceError> {
      let mut mirrors = Vec::new();
      for (relative, manifest) in workspace.iter_nodes() {
          let root = workspace.node_abs_path(relative);
          let rows = node_rows(manifest);
          for (row, source) in dialect_rows(manifest) {
              let directory = row.selector().path();
              let (Some(recipe), Some(area)) = (
                  vibe_dialect::recipe(&source.dialect, &source.edition),
                  vibe_dialect::area(&source.dialect, &source.edition),
              ) else {
                  return Err(refused(
                      &root,
                      format!(
                          "unsupported-edition: the source row for `{directory}` names the dialect edition `{}/{}`, which this vibe does not read; `vibe dialect list` shows the editions it reads; violates REQ spec://org.vibevm.core/vibevm/common/PROP-081#UNSUPPORTED-EDITION-REFUSES",
                          source.dialect, source.edition
                      ),
                  ));
              };
              let mount = mount_directory(&source.mount);
              let target = root.join(&mount);
              let generated = match fs::symlink_metadata(&target) {
                  Err(error) if error.kind() == std::io::ErrorKind::NotFound => true,
                  Err(error) => return Err(io(&target, error)),
                  Ok(metadata) => {
                      metadata.is_dir()
                          && fs::symlink_metadata(target.join(LOWERED_MANIFEST_FILE))
                              .is_ok_and(|file| file.is_file())
                  }
              };
              if !generated {
                  return Err(refused(
                      &target,
                      format!(
                          "the directory `{mount}` exists but holds no LOWERED.toml; vibe writes a lowered tree only into a directory it generated; violates REQ spec://org.vibevm.core/vibevm/common/PROP-081#HOST-MIRROR-WRITE"
                      ),
                  ));
              }
              let tree = vibe_facts::capture_dialect_tree(&root, directory, area, rows)
                  .map_err(|error| io(&root.join(directory), error))?;
              let lowered = recipe.lower(&tree);
              let errors = lowered
                  .diagnostics
                  .iter()
                  .filter(|diagnostic| diagnostic.severity == Severity::Error)
                  .count();
              mirrors.push(Mirror {
                  directory: directory.to_string(),
                  target,
                  files: render_tree(recipe.id(), directory, &tree, &lowered),
                  errors,
              });
          }
      }
      for mirror in &mirrors {
          write_mirror(mirror)?;
          if mirror.errors > 0 {
              eprintln!(
                  "dialect source `{}`: {} error diagnostics; run `vibe dialect check`",
                  mirror.directory, mirror.errors
              );
          }
      }
      Ok(())
  }

  /// Make the mount directory hold exactly the rendered files: write a file that
  /// is absent or differs, leave equal bytes untouched, then delete every other
  /// regular file and every directory inside that became empty.
  fn write_mirror(mirror: &Mirror) -> Result<(), WorkspaceError> {
      fs::create_dir_all(&mirror.target).map_err(|error| io(&mirror.target, error))?;
      let mut keep = BTreeSet::new();
      for file in &mirror.files {
          let path = mirror.target.join(&file.path);
          if let Some(parent) = path.parent() {
              fs::create_dir_all(parent).map_err(|error| io(parent, error))?;
          }
          safe_file::preflight_absent_or_regular(&path).map_err(|error| io(&path, error))?;
          let current = safe_file::read_optional(&path).map_err(|error| io(&path, error))?;
          if current.as_deref() != Some(file.bytes.as_slice()) {
              fs::write(&path, &file.bytes).map_err(|error| io(&path, error))?;
          }
          keep.insert(path);
      }
      let mut directories = Vec::new();
      let mut pending = vec![mirror.target.clone()];
      while let Some(directory) = pending.pop() {
          for entry in fs::read_dir(&directory).map_err(|error| io(&directory, error))? {
              let entry = entry.map_err(|error| io(&directory, error))?;
              let kind = entry.file_type().map_err(|error| io(&directory, error))?;
              let path = entry.path();
              if kind.is_dir() {
                  directories.push(path.clone());
                  pending.push(path);
              } else if kind.is_file() && !keep.contains(&path) {
                  fs::remove_file(&path).map_err(|error| io(&path, error))?;
              }
          }
      }
      directories.sort_by_key(|directory| std::cmp::Reverse(directory.components().count()));
      for directory in directories {
          let mut entries = fs::read_dir(&directory).map_err(|error| io(&directory, error))?;
          if entries.next().is_none() {
              fs::remove_dir(&directory).map_err(|error| io(&directory, error))?;
          }
      }
      Ok(())
  }

  #[cfg(test)]
  mod tests;
  ```
  (`DirEntry::file_type` does not follow links, so a link inside the directory is neither entered nor deleted, and the cell `lowered_mirror` of POLY-DIALECT-MIRROR-3 compares regular files only. The message of a row with Error diagnostics is the line of HOST-MIRROR-WRITE without the closing code-span padding.)
- A mount directory of a row that is no longer in the manifest is never visited: only the rows of the manifest are read.
- Gates: gated crate (no `unwrap`/`expect` in production code); `eprintln!` in a library has a precedent in `crates/vibe-workspace/src/bins/build.rs`. File budgets: `install.rs` 459 (+1), `bootgen.rs` 465 (+1), `native_managed.rs` 283 (+1), `dialect_mirror.rs` about 175. Run `cargo test -p vibe-workspace --lib install` (the install and boot tests stay green: their projects have no dialect row), `cargo fmt --all`, `cargo clippy -p vibe-workspace --all-targets -- -D warnings`. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Create `dialect_mirror.rs` and the hooks as decided.
2. Create `crates/vibe-workspace/src/install/dialect_mirror/tests.rs` exactly:
   ```rust
   //! The host mirror (PROP-081 #HOST-MIRROR-WRITE).

   specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#HOST-MIRROR-WRITE");

   use std::fs;
   use std::path::Path;

   use vibe_dialect::{SourceFile, SourceTree, recipe, render_tree};

   use super::write_host_mirrors;
   use crate::{Workspace, WorkspaceError};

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

   fn mirror(root: &Path) -> Result<(), WorkspaceError> {
       write_host_mirrors(&Workspace::discover(root).unwrap())
   }

   /// What `render_tree` gives for the fixture, by path inside the mount directory.
   fn rendered() -> Vec<(String, Vec<u8>)> {
       let input = SourceTree {
           files: vec![SourceFile {
               path: "specs/session/spec.md".into(),
               bytes: SPEC.as_bytes().to_vec(),
           }],
       };
       let recipe = recipe("openspec", "2.2").unwrap();
       render_tree(recipe.id(), "openspec", &input, &recipe.lower(&input))
           .into_iter()
           .map(|file| (file.path, file.bytes))
           .collect()
   }

   /// Every regular file below `directory`, by `/`-separated relative path, sorted.
   fn files_below(directory: &Path) -> Vec<(String, Vec<u8>)> {
       fn walk(base: &Path, at: &Path, out: &mut Vec<(String, Vec<u8>)>) {
           for entry in fs::read_dir(at).unwrap() {
               let path = entry.unwrap().path();
               if path.is_dir() {
                   walk(base, &path, out);
               } else {
                   let relative: Vec<String> = path
                       .strip_prefix(base)
                       .unwrap()
                       .components()
                       .map(|part| part.as_os_str().to_string_lossy().into_owned())
                       .collect();
                   out.push((relative.join("/"), fs::read(&path).unwrap()));
               }
           }
       }
       let mut out = Vec::new();
       walk(directory, directory, &mut out);
       out.sort();
       out
   }

   #[test]
   fn the_mirror_holds_exactly_the_rendered_tree() {
       let root = project(ROW);
       mirror(root.path()).unwrap();
       let mount = root.path().join(MIRROR);
       assert_eq!(files_below(&mount), rendered());
       let document = rendered()
           .into_iter()
           .find(|(path, _)| path.ends_with(".xml"))
           .unwrap()
           .0;
       write(root.path(), &format!("{MIRROR}/{document}"), b"edited by hand");
       write(root.path(), &format!("{MIRROR}/stray.xml"), b"<spec/>");
       write(root.path(), &format!("{MIRROR}/old/deeper/stray.xml"), b"<spec/>");
       fs::create_dir_all(mount.join("old/empty")).unwrap();
       mirror(root.path()).unwrap();
       assert_eq!(files_below(&mount), rendered());
       assert!(!mount.join("old").exists());
   }

   #[test]
   fn a_mirror_whose_row_was_removed_is_left_as_it_is() {
       let root = project(ROW);
       mirror(root.path()).unwrap();
       write(
           root.path(),
           "vibe.toml",
           b"[project]\ngroup = 'org.acme'\nname = 'auth'\nversion = '1.0.0'\n",
       );
       write(root.path(), &format!("{MIRROR}/stray.xml"), b"<spec/>");
       mirror(root.path()).unwrap();
       assert!(root.path().join(MIRROR).join("stray.xml").exists());
   }

   #[test]
   fn an_edition_no_recipe_reads_refuses_before_anything_is_written() {
       let root = project(&format!("{ROW}{UNREAD}"));
       let error = mirror(root.path()).unwrap_err().to_string();
       assert!(
           error.contains("unsupported-edition: the source row for `other` names the dialect edition `openspec/9.9`, which this vibe does not read"),
           "{error}"
       );
       assert!(!root.path().join(MIRROR).exists());
   }

   #[test]
   fn an_authored_mount_directory_refuses_and_is_left_alone() {
       let root = project(ROW);
       write(root.path(), &format!("{MIRROR}/notes.md"), b"# Notes\n");
       let error = mirror(root.path()).unwrap_err().to_string();
       assert!(
           error.contains("the directory `vibevm/vibespecs/openspec` exists but holds no LOWERED.toml; vibe writes a lowered tree only into a directory it generated"),
           "{error}"
       );
       assert_eq!(
           files_below(&root.path().join(MIRROR)),
           [("notes.md".to_string(), b"# Notes\n".to_vec())]
       );
   }
   ```
   (`vibe-workspace` has `tempfile` as a dev-dependency and `vibe-dialect` as a dependency since POLY-DIALECT-SLOT-1.)
3. Run the check (4 passed), then the commands of the gates. Commit the Write list together.

**Not in this entry.** The command-level tests of `vibe install` and `vibe reinstall`, the ignore rules and the status edits (POLY-DIALECT-MIRROR-2); the cell `lowered_mirror` (POLY-DIALECT-MIRROR-3); a rollback of the mirror; deleting the mount directory of a removed row.

Entries that write `crates/vibe-workspace/src/install.rs`, `crates/vibe-workspace/src/install/bootgen.rs` or `crates/vibe-workspace/src/install/bootgen/native_managed.rs` run one after another.
