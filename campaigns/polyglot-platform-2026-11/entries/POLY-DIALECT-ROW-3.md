# POLY-DIALECT-ROW-3

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `observe_package_policy(root).mode()` is `Legacy` for a project or a package whose source rows are all dialect rows and counts only the other rows otherwise (`Explicit`, or `ExplicitEmpty` for a package whose only other declaration is `source_exports`), and `capture_host_inventory` of a project with a dialect row `directory = "."` captures its native files without entering the dialect directory or a mount directory.

**Write.** `crates/vibe-spec/src/source_policy.rs`, `crates/vibe-spec/src/source_policy/inventory.rs`, `crates/vibe-spec/src/source_policy/host.rs`, `crates/vibe-spec/src/source_policy/dialect_mode_tests.rs` (new)

**Check.** `bash tools/cargo-test-ran.sh -p vibe-spec --lib source_policy::dialect_mode_tests`

**Depends on.** POLY-DIALECT-ROW-2

**Read first.**
- `crates/vibe-spec/src/source_policy.rs`: `PackageSourceMode`, `PolicyState::mode`, `package_sources`, `source_rows`, the `#[cfg(test)] #[path = "source_policy/tests.rs"] mod tests;` include near the end.
- `crates/vibe-spec/src/source_policy/inventory.rs`: `selected_inventory` (the `for row in self.source_rows()` loop with its `SourceSelector::Directory(path)` arm), `inventory_walk` (where `let relative = format!("{prefix}/{name}");` is followed by the `is_generated_boot_output` skip), `capture_host_inventory`, `CapturedHostResource::relative`.
- `crates/vibe-spec/src/source_policy/host.rs`: the closure `rows.iter().any(|row| matches!(row.selector(),SourceSelector::Directory(path) if relative.starts_with(path)))`.
- `crates/vibe-spec/src/source_policy/tests.rs`: test style (tempdir, `fs::write` of `vibe.toml`, `observe_package_policy(...).unwrap().mode()`).
- `crates/vibe-core/src/manifest/source_descriptor/mod.rs`: `SourceDescriptor::dialect`, `sources_opt_in`, `in_mount_directory` (POLY-DIALECT-ROW-1 and -2).

**Spec.** In part `spec://org.vibevm.core/vibevm/common/PROP-081#DIALECT-ROW-DOES-NOT-CLASSIFY` (the `PackageSourceMode` half) and rule 3 of `spec://org.vibevm.core/vibevm/common/PROP-081#MOUNT-IS-NOT-A-SOURCE` for the declared host inventory. No status changes here: POLY-DIALECT-ROW-4 finishes the classification rule and edits the PROP files.

**Decisions already made.**
- The check before and after the work: no module `source_policy::dialect_mode_tests` exists today, so the wrapper exits 1. After the work two tests run and pass. Without the code change the second test fails, because `selected_inventory` walks the dialect row `.` and builds the path `./vibe.toml`, which `select_source_rows` refuses.
- `PolicyState::mode` becomes, keeping its attributes:
  ```rust
      fn mode(&self) -> PackageSourceMode {
          match self.manifest.as_ref() {
              None => PackageSourceMode::MissingManifest,
              Some(manifest) => match manifest.package.as_ref() {
                  Some(package) if package.has_explicit_source_policy() => {
                      if package
                          .sources
                          .as_deref()
                          .unwrap_or(&[])
                          .iter()
                          .all(|row| row.dialect().is_some())
                      {
                          PackageSourceMode::ExplicitEmpty
                      } else {
                          PackageSourceMode::Explicit
                      }
                  }
                  _ => match manifest
                      .project
                      .as_ref()
                      .and_then(|project| project.sources.as_deref())
                  {
                      Some(rows) if rows.is_empty() => PackageSourceMode::ExplicitEmpty,
                      Some(rows) if !vibe_core::manifest::sources_opt_in(rows) => {
                          PackageSourceMode::Legacy
                      }
                      Some(_) => PackageSourceMode::Explicit,
                      None => PackageSourceMode::Legacy,
                  },
              },
          }
      }
  ```
  `package_sources()` and `source_rows()` do not change: they may still return dialect rows, which `select_source_rows` skips.
- `selected_inventory`: the first statement inside `for row in self.source_rows()…` is `if row.dialect().is_some() { continue; }` (a dialect row is no declared scope of the host inventory).
- `inventory_walk`: directly after the `is_generated_boot_output(Path::new(&relative))` skip, add
  ```rust
              if vibe_core::manifest::in_mount_directory(
                  self.source_rows().unwrap_or_default(),
                  &relative,
              ) {
                  continue;
              }
  ```
  so the walk never enters a mount directory (rule 3 of MOUNT-IS-NOT-A-SOURCE).
- `host.rs`: in the closure quoted above, a dialect row is no directory scope: it becomes `rows.iter().any(|row| row.dialect().is_none() && matches!(row.selector(), SourceSelector::Directory(path) if relative.starts_with(path)))` (rustfmt may wrap it).
- `vibe-spec` is not in `gated` of `conform.toml`; still applying: the 600-line budget (`source_policy.rs` 521 grows by 4, `inventory.rs` 459 by about 6, `host.rs` 305 by 1), clippy with `-D warnings`, `cargo fmt --all --check`. The new test file starts with `specmark::scope!`. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Change `mode`, `selected_inventory`, `inventory_walk` and the `host.rs` closure as decided.
2. In `source_policy.rs`, directly after the existing `#[cfg(test)] #[path = "source_policy/tests.rs"] mod tests;`, add:
   ```rust
   #[cfg(test)]
   #[path = "source_policy/dialect_mode_tests.rs"]
   mod dialect_mode_tests;
   ```
3. Create `crates/vibe-spec/src/source_policy/dialect_mode_tests.rs` exactly:
   ```rust
   //! Dialect rows count for no source policy (PROP-081 #DIALECT-ROW-DOES-NOT-CLASSIFY).

   specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#DIALECT-ROW-DOES-NOT-CLASSIFY");

   use super::*;
   use std::fs;

   const DIALECT: &str = "media='text/markdown'\ninterpretation='dialect'\nrole='spec'\nloading='scan'\ndialect='openspec'\nedition='2.2'\n";
   const PROJECT: &str = "[project]\ngroup='org.example'\nname='host'\nversion='1.0.0'\n";
   const PACKAGE: &str = "[package]\nname='demo'\ngroup='org.example'\nkind='flow'\nversion='1.0.0'\n";

   fn mode_of(manifest: &str) -> PackageSourceMode {
       let root = tempfile::tempdir().unwrap();
       fs::write(root.path().join("vibe.toml"), manifest).unwrap();
       observe_package_policy(root.path()).unwrap().mode()
   }

   #[test]
   fn dialect_rows_alone_give_the_policy_of_an_absent_list() {
       let docs = "directory='docs'\nmedia='text/markdown'\ninterpretation='commonmark'\nrole='documentation'\nloading='scan'\n";
       assert_eq!(
           mode_of(&format!("{PROJECT}[[project.sources]]\ndirectory='openspec'\n{DIALECT}mount='openspec'\n")),
           PackageSourceMode::Legacy
       );
       assert_eq!(
           mode_of(&format!(
               "{PROJECT}[[project.sources]]\ndirectory='openspec'\n{DIALECT}mount='openspec'\n[[project.sources]]\n{docs}"
           )),
           PackageSourceMode::Explicit
       );
       assert_eq!(
           mode_of(&format!("{PACKAGE}[[package.sources]]\ndirectory='.'\n{DIALECT}mount='openspec'\n")),
           PackageSourceMode::Legacy
       );
       assert_eq!(
           mode_of(&format!(
               "{PACKAGE}source_exports=[]\n[[package.sources]]\ndirectory='openspec'\n{DIALECT}mount='openspec'\n"
           )),
           PackageSourceMode::ExplicitEmpty
       );
       assert_eq!(
           mode_of(&format!(
               "{PACKAGE}[[package.sources]]\ndirectory='openspec'\n{DIALECT}mount='openspec'\n[[package.sources]]\n{docs}"
           )),
           PackageSourceMode::Explicit
       );
   }

   #[test]
   fn the_host_inventory_enters_no_dialect_scope_and_no_mount_directory() {
       let root = tempfile::tempdir().unwrap();
       fs::write(
           root.path().join("vibe.toml"),
           format!(
               "{PROJECT}[[project.sources]]\ndirectory='.'\n{DIALECT}mount='openspec'\n[[project.sources]]\ndirectory='vibevm/vibespecs'\nmedia='application/xml'\ninterpretation='vibe-spec'\nrole='spec'\nloading='scan'\n"
           ),
       )
       .unwrap();
       let empty = "<spec xmlns=\"https://vibevm.org/spec/1\"/>";
       for dir in ["vibevm/vibespecs/common", "vibevm/vibespecs/openspec", "specs/session"] {
           fs::create_dir_all(root.path().join(dir)).unwrap();
       }
       fs::write(root.path().join("vibevm/vibespecs/common/A.xml"), empty).unwrap();
       fs::write(root.path().join("vibevm/vibespecs/openspec/session.xml"), empty).unwrap();
       fs::write(root.path().join("vibevm/vibespecs/openspec/LOWERED.toml"), "schema = 1\n").unwrap();
       fs::write(root.path().join("specs/session/spec.md"), "# Session\n").unwrap();
       let policy = observe_package_policy(root.path()).unwrap();
       assert_eq!(policy.mode(), PackageSourceMode::Explicit);
       let captured = policy.capture_host_inventory("org.example/host").unwrap();
       let paths: Vec<&str> = captured
           .resources()
           .iter()
           .map(CapturedHostResource::relative)
           .collect();
       assert_eq!(paths, vec!["vibevm/vibespecs/common/A.xml"]);
       policy.recheck_host_inventory(&captured).unwrap();
   }
   ```
4. Run the check (2 passed), then `cargo test -p vibe-spec --lib source_policy` (the existing policy and inventory tests stay green), `cargo fmt --all`, `cargo clippy -p vibe-spec --all-targets -- -D warnings`. Commit the Write list together.

**Not in this entry.** The facts walk of `vibe-facts` and the PROP edits (POLY-DIALECT-ROW-4); the legacy suffix walk (POLY-DIALECT-SCAN-2); any change to `package_sources`, `source_rows` or the resolver's prepared-binding validator.

Entries that write `crates/vibe-spec/src/source_policy.rs` or `crates/vibe-spec/src/source_policy/inventory.rs` run one after another.
