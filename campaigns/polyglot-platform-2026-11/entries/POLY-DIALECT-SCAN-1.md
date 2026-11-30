# POLY-DIALECT-SCAN-1

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe_facts::capture_dialect_tree(node_root, directory, area, node_rows)` walks the declared directory of one dialect row of a node on disk through the held source read of the node (`vibe_safefs`: listing, no-follow directory opens and no-follow file reads, never plain `std::fs` for a listing or a byte), entering only the directories `vibe_dialect::may_enter` allows and never a mount directory, leaving every symbolic link out of the tree without following it, reading every regular file of the area once and no other file, and returns the sorted `SourceTree` that `vibe_dialect::source_tree` keeps; an absent declared directory gives an empty tree.

**Write.** `crates/vibe-facts/Cargo.toml`, `Cargo.lock`, `crates/vibe-facts/src/scan/dialect.rs` (new), `crates/vibe-facts/src/scan.rs`, `crates/vibe-facts/src/lib.rs`, `crates/vibe-facts/tests/dialect_tree.rs` (new)

**Check.** `bash tools/cargo-test-ran.sh -p vibe-facts --test dialect_tree`

**Depends on.** POLY-DIALECT-CRATE-2

**Read first.**
- `crates/vibe-facts/src/scan.rs`: the module lines at the end of the file (`mod installed;`, `pub use installed::observe_installed_source;`, `mod host;`).
- `crates/vibe-facts/src/lib.rs`: `pub use scan::{ … };` and `RegistryError::Io { path, source }` (`source` is a `std::io::Error`).
- `crates/vibe-dialect/src/recipe.rs` (POLY-DIALECT-CRATE-2): `AreaPath`, `SourceFile`, `SourceTree`, `may_enter`, `in_area`, `source_tree` (it applies `in_area`, the mount-directory rule and the generated-boot-output rule to node paths and sorts).
- `crates/vibe-workspace/src/vibedeps/source_policy/inventory.rs`: `walk`, the house held walk this walker follows (`child_names`, the kind from `fs::symlink_metadata` of the entry below the held directory, `open_child`, links left out).
- `crates/vibe-safefs/src/project.rs`: `Project::open` (an absolute root, each component opened no-follow), `Project::root_path`, `Project::dir_if_present` (`Ok(None)` only for absence).
- `crates/vibe-safefs/src/project/enumerate.rs`: `Project::child_names` (a non-UTF-8 name refuses).
- `crates/vibe-safefs/src/project/pinned.rs`: `Pinned::open_child` (no-follow; a link refuses), `Pinned::join`, `Pinned::path`.
- `crates/vibe-safefs/src/file/source_read.rs`: `Project::read_source_bytes_in` (no-follow, two agreeing passes, `Ok(None)` for absence).

**Spec.** In part `spec://org.vibevm.core/vibevm/common/PROP-081#DIALECT-SOURCE-TREE` and `#EDITION-AREA` (the walker of the host side; the slot side comes with POLY-DIALECT-SLOT-1 and -2; POLY-DIALECT-MIRROR-3 flips both facts). No status changes here.

**Decisions already made.**
- The check before and after the work: no test target `dialect_tree` exists in `vibe-facts` today, so cargo fails and the wrapper exits non-zero. After the work four tests run and pass (the link test is `#[cfg(unix)]`, so three on a host without symbolic links).
- This one function is the host walker of PROP-081: the dialect branch of the facts scan, the host mirror, the cell `lowered_mirror` and `vibe dialect check` all call it, so none of them has a walking rule of its own. It captures the bytes through the held source read of the node, as PROP-081 #DIALECT-SOURCE-TREE requires (planner decision of 2026-11-30): `vibe_safefs` lists and reads, no link is followed, and each file of the area is read once. A query that must answer from unchanged bytes rechecks through the same held root: POLY-DIALECT-SCAN-2 calls the private `hold` once and `capture_in` twice (capture, then a digest-only recheck whose bytes are never lowered).
- `crates/vibe-facts/Cargo.toml`: add `vibe-dialect.workspace = true` under `[dependencies]`, with the comment line `# Dialect editions: the area of an edition and the tree a recipe reads (PROP-081).` directly above it. Building updates `Cargo.lock`; commit it.
- `crates/vibe-facts/src/scan/dialect.rs`, exactly (POLY-DIALECT-SCAN-2 appends the dialect branch of the observation to this file and calls the private `hold` and `capture_in` for its capture and its recheck):
  ````rust
  //! The dialect branch of the source scan (PROP-081 #SOURCE-SCAN-DIALECT-BRANCH):
  //! the source tree of a dialect row of a node on disk, captured through the
  //! held source read of the node (PROP-081 #DIALECT-SOURCE-TREE).

  specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#DIALECT-SOURCE-TREE");

  use std::fs;
  use std::path::Path;

  use specmark::spec;
  use vibe_core::manifest::SourceDescriptor;
  use vibe_dialect::{AreaPath, SourceFile, SourceTree};
  use vibe_safefs::{Pinned, Project};

  use crate::RegistryError;

  /// A refusal of the held source read, as the scan's I/O error.
  fn held(path: &Path, error: impl std::fmt::Display) -> RegistryError {
      RegistryError::Io {
          path: path.to_path_buf(),
          source: std::io::Error::other(format!("{error:#}")),
      }
  }

  /// Hold the root of a node for no-follow reads: canonicalised, as the
  /// materialiser's held walk does, then opened with `vibe_safefs::Project::open`.
  fn hold(node_root: &Path) -> Result<Project, RegistryError> {
      let physical = node_root.canonicalize().map_err(|source| RegistryError::Io {
          path: node_root.to_path_buf(),
          source,
      })?;
      Project::open(&physical).map_err(|error| held(node_root, error))
  }

  /// The source tree of one dialect row of the node at `node_root`, captured
  /// through the held source read of the node: directories are listed with
  /// `Project::child_names` and entered with the no-follow `Pinned::open_child`,
  /// files are read with `Project::read_source_bytes_in`, and a link is never
  /// followed and never read. The walk starts at the declared `directory` (`.`
  /// for the node root), enters only the directories `vibe_dialect::may_enter`
  /// allows and no mount directory of `node_rows`, reads once each regular file
  /// that `vibe_dialect::in_area` admits and no other file, and keeps what
  /// `vibe_dialect::source_tree` keeps. An absent declared directory gives an
  /// empty tree.
  ///
  /// ```
  /// let root = tempfile::tempdir().unwrap();
  /// let tree = vibe_facts::capture_dialect_tree(root.path(), "openspec", &[vibe_dialect::AreaPath::All], &[]).unwrap();
  /// assert!(tree.files.is_empty());
  /// ```
  #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#DIALECT-SOURCE-TREE")]
  pub fn capture_dialect_tree(
      node_root: &Path,
      directory: &str,
      area: &[AreaPath],
      node_rows: &[SourceDescriptor],
  ) -> Result<SourceTree, RegistryError> {
      capture_in(&hold(node_root)?, directory, area, node_rows)
  }

  /// [`capture_dialect_tree`] through a root the caller already holds, so that a
  /// query captures and rechecks through one held read.
  fn capture_in(
      project: &Project,
      directory: &str,
      area: &[AreaPath],
      node_rows: &[SourceDescriptor],
  ) -> Result<SourceTree, RegistryError> {
      let components: Vec<&str> = if directory == "." {
          Vec::new()
      } else {
          directory.split('/').collect()
      };
      let base = project
          .dir_if_present(&components)
          .map_err(|error| held(&project.root_path().join(directory), error))?;
      let mut files = Vec::new();
      if let Some(base) = base {
          let walk = Walk { project, directory, area, node_rows };
          walk.visit(&base, "", &mut files)?;
      }
      Ok(vibe_dialect::source_tree(directory, area, node_rows, files))
  }

  struct Walk<'a> {
      project: &'a Project,
      directory: &'a str,
      area: &'a [AreaPath],
      node_rows: &'a [SourceDescriptor],
  }

  impl Walk<'_> {
      /// The node path of a path relative to the declared directory.
      fn node_path(&self, relative: &str) -> String {
          if self.directory == "." {
              relative.to_string()
          } else {
              format!("{}/{relative}", self.directory)
          }
      }

      fn visit(&self, holder: &Pinned, relative: &str, files: &mut Vec<SourceFile>) -> Result<(), RegistryError> {
          let names = self
              .project
              .child_names(holder)
              .map_err(|error| held(holder.path(), error))?;
          for name in names {
              let child = if relative.is_empty() {
                  name.clone()
              } else {
                  format!("{relative}/{name}")
              };
              let enter = vibe_dialect::may_enter(self.area, &child)
                  && !vibe_core::manifest::in_mount_directory(self.node_rows, &self.node_path(&child));
              let read = vibe_dialect::in_area(self.area, &child);
              if !enter && !read {
                  continue;
              }
              let path = holder.join(&name);
              // The kind of the entry itself, never of what a link names; no byte is read here.
              let kind = fs::symlink_metadata(&path)
                  .map_err(|source| RegistryError::Io { path: path.clone(), source })?
                  .file_type();
              if kind.is_dir() && enter {
                  let next = holder.open_child(&name).map_err(|error| held(&path, error))?;
                  self.visit(&next, &child, files)?;
              } else if kind.is_file() && read {
                  let bytes = self
                      .project
                      .read_source_bytes_in(holder, &name)
                      .map_err(|error| held(&path, error))?;
                  if let Some(bytes) = bytes {
                      files.push(SourceFile {
                          path: self.node_path(&child),
                          bytes,
                      });
                  }
              }
          }
          Ok(())
      }
  }
  ````
  (Every listing and every read goes through the held root: `child_names` lists the held directory, `open_child` opens a child directory no-follow, and `read_source_bytes_in` reads a regular file no-follow in two agreeing passes, so a link inside the declared directory never brings a byte from outside the project into a tree (PROP-081 #DIALECT-SOURCE-TREE). The kind of an entry comes from `fs::symlink_metadata` of its own name below the held directory, as in the materialiser's held walk `walk` of `crates/vibe-workspace/src/vibedeps/source_policy/inventory.rs`; it reads no byte, and an entry that is replaced after it is classified makes the held read refuse, never follow. A link and a special entry are left out of the tree without an error. A file outside the area is never read (PROP-081 #EDITION-AREA): the walk prunes directories with `may_enter` and files with `in_area`, and `source_tree` then applies the mount-directory and generated-boot-output rules. A child name that is not UTF-8, a declared directory that is a link or a file, and a root that does not exist refuse the capture with `RegistryError::Io`, as the held listing and the no-follow open refuse them. `node_root` is the absolute root of the node; every caller (`vibe dialect check`, the facts scan, the host mirror, the cell `lowered_mirror`) passes the canonical root of the selected node.)
- `crates/vibe-facts/src/scan.rs` gains, after `mod host;` at its end, the lines `mod dialect;` and `pub use dialect::capture_dialect_tree;` (scan.rs has 527 lines; budget 600). `crates/vibe-facts/src/lib.rs` adds `capture_dialect_tree` to its `pub use scan::{ … };` list.
- Gates: `vibe-facts` is gated: no `unwrap`/`expect` in production code (the doctest and tests may), `capture_dialect_tree` is a public item re-exported from `lib.rs`, so its doctest above is compiled; the new file starts with `specmark::scope!`. No environment is read; `fs::symlink_metadata` is the only `std::fs` call and reads no byte; `std::io::Error::other` wraps a `vibe_safefs` refusal into `RegistryError::Io` (`vibe-facts` already depends on `vibe-safefs`, so no dependency besides `vibe-dialect` is added). Run `cargo test -p vibe-facts --doc capture_dialect_tree`, `cargo fmt --all`, `cargo clippy -p vibe-facts --all-targets -- -D warnings`. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Add the dependency; create `src/scan/dialect.rs`; add the two lines to `scan.rs` and the re-export to `lib.rs`.
2. Create `crates/vibe-facts/tests/dialect_tree.rs` exactly:
   ```rust
   //! The host walker of a dialect row (PROP-081 #DIALECT-SOURCE-TREE, #EDITION-AREA).

   specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#DIALECT-SOURCE-TREE");

   use std::fs;
   use std::path::Path;

   use vibe_dialect::AreaPath;
   use vibe_facts::capture_dialect_tree;

   fn write(root: &Path, path: &str, text: &str) {
       let file = root.join(path);
       fs::create_dir_all(file.parent().unwrap()).unwrap();
       fs::write(file, text).unwrap();
   }

   fn paths(tree: &vibe_dialect::SourceTree) -> Vec<&str> {
       tree.files.iter().map(|file| file.path.as_str()).collect()
   }

   #[test]
   fn the_tree_holds_the_area_files_of_the_declared_directory() {
       let root = tempfile::tempdir().unwrap();
       for path in [
           "openspec/specs/session/spec.md",
           "openspec/project.md",
           "openspec/node_modules/x/README.md",
           "openspec/.git/config",
           "README.md",
       ] {
           write(root.path(), path, path);
       }
       let tree = capture_dialect_tree(root.path(), "openspec", &[AreaPath::All], &[]).unwrap();
       assert_eq!(paths(&tree), ["project.md", "specs/session/spec.md"]);
       assert_eq!(tree.files[1].bytes, b"openspec/specs/session/spec.md".to_vec());
       let absent = capture_dialect_tree(root.path(), "missing", &[AreaPath::All], &[]).unwrap();
       assert!(absent.files.is_empty());
   }

   #[test]
   fn the_project_root_is_read_through_the_area_only() {
       let root = tempfile::tempdir().unwrap();
       for path in [
           "specs/007-x/spec.md",
           ".specify/memory/constitution.md",
           ".specify/templates/t.md",
           "src/main.rs",
           "target/debug/x",
           "vibevm/vibespecs/speckit/LOWERED.toml",
       ] {
           write(root.path(), path, path);
       }
       let area = [
           AreaPath::Under("specs"),
           AreaPath::File(".specify/memory/constitution.md"),
       ];
       let tree = capture_dialect_tree(root.path(), ".", &area, &[]).unwrap();
       assert_eq!(paths(&tree), [".specify/memory/constitution.md", "specs/007-x/spec.md"]);
   }

   #[test]
   fn mount_directories_are_never_entered() {
       let root = tempfile::tempdir().unwrap();
       write(root.path(), "vibevm/vibespecs/openspec/session.xml", "x");
       write(root.path(), "vibevm/vibespecs/specs/a/spec.md", "a");
       let package: vibe_core::manifest::PackageMeta = toml::from_str(
           "name = 'demo'\ngroup = 'org.example'\nkind = 'flow'\nversion = '1.0.0'\n[[sources]]\ndirectory = 'vibevm/vibespecs'\nmedia = 'text/markdown'\ninterpretation = 'dialect'\nrole = 'spec'\nloading = 'scan'\ndialect = 'openspec'\nedition = '2.2'\nmount = 'openspec'\n",
       )
       .unwrap();
       let rows = package.sources.unwrap();
       let tree = capture_dialect_tree(root.path(), "vibevm/vibespecs", &[AreaPath::All], &rows).unwrap();
       assert_eq!(paths(&tree), ["specs/a/spec.md"]);
   }

   #[cfg(unix)]
   #[test]
   fn a_link_inside_the_declared_directory_is_left_out() {
       let root = tempfile::tempdir().unwrap();
       let outside = tempfile::tempdir().unwrap();
       write(outside.path(), "secret.md", "secret bytes");
       write(outside.path(), "tree/deep.md", "deep secret");
       write(root.path(), "docs/specs/kept.md", "kept");
       std::os::unix::fs::symlink(outside.path().join("secret.md"), root.path().join("docs/specs/secret.md")).unwrap();
       std::os::unix::fs::symlink(root.path().join("docs/specs/kept.md"), root.path().join("docs/specs/again.md")).unwrap();
       std::os::unix::fs::symlink(outside.path().join("tree"), root.path().join("docs/linked")).unwrap();
       let tree = capture_dialect_tree(root.path(), "docs", &[AreaPath::All], &[]).unwrap();
       assert_eq!(paths(&tree), ["specs/kept.md"]);
       assert_eq!(tree.files[0].bytes, b"kept".to_vec());
   }
   ```
   (`toml` is already a dependency of `vibe-facts`; no other dependency is added.)
3. Run the check (4 passed on Linux), then `cargo test -p vibe-facts --doc capture_dialect_tree`, `cargo fmt --all`, `cargo clippy -p vibe-facts --all-targets -- -D warnings`. Commit the Write list together.

**Not in this entry.** Lowering or reading rows (POLY-DIALECT-SCAN-2); a second walk rule anywhere else; skipping mount directories in the legacy suffix walk (POLY-DIALECT-SCAN-2); reading the dialect files through `vibe-spec`'s policy observation (the walker holds the node root itself).

Entries that write `crates/vibe-facts/Cargo.toml`, `Cargo.lock`, `crates/vibe-facts/src/scan.rs` or `crates/vibe-facts/src/lib.rs` run one after another.
