# POLY-WRITEBACK-OPENSPEC-2

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** For a capability path that has no capability spec, the OpenSpec backend returns one `TextEdit` with `start` and `end` 0 that creates `specs/<capability path>/spec.md` from the skeleton `# <capability path> Specification` with the delta spec's usable Purpose as `new_capability_purpose` reads it (or the placeholder `TBD - created by archiving change <name>. Update Purpose after archive.`) and the ADDED blocks, refuses every other class there with `target-missing`, and `vibe_dialect::openspec::patch::new_capability_text` gives that skeleton to the fold.

**Write.** `crates/vibe-dialect/src/openspec/patch.rs`, `crates/vibe-dialect/tests/openspec_new_capability.rs` (new)

**Check.** `bash tools/cargo-test-ran.sh -p vibe-dialect --test openspec_new_capability`

**Depends on.** POLY-WRITEBACK-OPENSPEC-1, POLY-OPENSPEC-CHANGE

**Read first.**
- `crates/vibe-dialect/src/openspec/patch.rs` (POLY-WRITEBACK-OPENSPEC-1): `cut`, `normalise`, `plan_edits` and its `None` branch, `assemble`, `no_section`, `spec_path`.
- `crates/vibe-dialect/src/openspec/change/delta.rs` (exists once POLY-OPENSPEC-CHANGE is done): `pub fn read_delta_spec(capability: &str, source: &str, lexed: Lexed, diagnostics: &mut Vec<Diagnostic>) -> DeltaSpec`.
- `crates/vibe-dialect/src/openspec/change/document.rs` (exists once POLY-OPENSPEC-CHANGE is done): `pub fn new_capability_purpose(spec: &DeltaSpec) -> Option<String>`, the one reader of the usable Purpose of a delta spec (planner decision of 2026-11-30: a new capability's Purpose is read by this reader only).
- `crates/vibe-dialect/src/openspec/lex.rs` (POLY-OPENSPEC-LEX-1): `lex(bytes) -> Option<Lexed>`.
- `crates/vibe-dialect/tests/openspec_patch.rs` (POLY-WRITEBACK-OPENSPEC-1): the helpers `tree`, `op`, `plan` to copy.
- `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml`: PATCH-NEW-CAPABILITY and PATCH-BACKEND-OUTPUT in `<patch>`, DELTA-PURPOSE-FOR-NEW-CAPABILITY and DELTA-SECTIONS in `<deltas>`, FOLD-CURRENT-DOCUMENTS in `<fold>`.

**Spec.** In part `spec://org.vibevm.core/vibevm/common/PROP-082#PATCH-NEW-CAPABILITY` and `spec://org.vibevm.core/vibevm/common/PROP-082#PATCH-BACKEND-OUTPUT`. `spec://org.vibevm.core/vibevm/common/PROP-082#DELTA-PURPOSE-FOR-NEW-CAPABILITY` is POLY-OPENSPEC-CHANGE's (its reader and its Warning); this entry only calls that reader. No status changes in this entry: the fold creates the file and its parent directories (POLY-WRITEBACK-APPLY).

**Decisions already made.**
- The check before and after the work: no test target `openspec_new_capability` exists in `vibe-dialect` today, so cargo fails and the wrapper exits non-zero. After the work three tests run and pass.
- The change name of a new capability is the second `/`-segment of the `source` of its first operation (`changes/<name>/specs/...`), the path every delta spec of an open change has. The skeleton has LF line endings and ends with one LF after `## Requirements`; the created file is normalised with LF line endings (`normalise(.., false)`).
- The usable Purpose text is never computed in this file. `new_capability_text` reads the delta spec `changes/<change>/specs/<capability>/spec.md` of `input` with `lex` and `read_delta_spec` (its diagnostics go to a local vector that is dropped: the recipe already reports them) and asks `new_capability_purpose` of POLY-OPENSPEC-CHANGE; `None`, or a missing or non-UTF-8 delta spec, gives the placeholder. No second reader of the Purpose section exists.
- Additions to `crates/vibe-dialect/src/openspec/patch.rs`: the imports `use crate::openspec::change::delta::read_delta_spec;` and `use crate::openspec::change::document::new_capability_purpose;`, then exactly:
  ```rust
  /// The text a new capability spec starts from, for the open change `change`:
  /// the title, the Purpose of the delta spec when `new_capability_purpose`
  /// finds it usable or else the placeholder, and the heading of an empty
  /// Requirements section, with LF line endings. A fold lowers it as the
  /// current document of a capability that has no capability spec (PROP-082
  /// #FOLD-CURRENT-DOCUMENTS).
  #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#PATCH-NEW-CAPABILITY")]
  pub fn new_capability_text(input: &SourceTree, change: &str, capability: &str) -> String {
      let path = format!("changes/{change}/specs/{capability}/spec.md");
      let purpose = input
          .files
          .iter()
          .find(|file| file.path == path)
          .and_then(|file| lex(&file.bytes))
          .map(|lexed| read_delta_spec(capability, &path, lexed, &mut Vec::new()))
          .and_then(|spec| new_capability_purpose(&spec))
          .unwrap_or_else(|| {
              format!("TBD - created by archiving change {change}. Update Purpose after archive.")
          });
      format!("# {capability} Specification\n\n## Purpose\n\n{purpose}\n\n## Requirements\n")
  }

  /// The edit that creates a capability spec named by a delta spec; only an
  /// add applies to a capability that has no capability spec.
  fn create(
      input: &SourceTree,
      capability: &str,
      path: &str,
      operations: &[&PlannedOperation],
  ) -> Result<TextEdit, Vec<Diagnostic>> {
      let refused: Vec<Diagnostic> = operations
          .iter()
          .filter(|operation| operation.class != OperationClass::Add)
          .map(|operation| no_section(operation, path))
          .collect();
      if !refused.is_empty() {
          return Err(refused);
      }
      let change = operations
          .first()
          .map(|operation| change_of(&operation.source))
          .unwrap_or_default();
      let skeleton = new_capability_text(input, change, capability);
      let Some(pieces) = lex(skeleton.as_bytes()).as_ref().and_then(cut) else {
          return Err(operations.iter().map(|operation| no_section(operation, path)).collect());
      };
      let texts = assemble(input, path, &pieces, operations)?;
      Ok(TextEdit {
          path: path.to_string(),
          start: 0,
          end: 0,
          replacement: normalise(&texts, false),
      })
  }

  /// The change name of a delta spec path `changes/<name>/...`, or the empty text.
  fn change_of(source: &str) -> &str {
      source
          .strip_prefix("changes/")
          .and_then(|rest| rest.split('/').next())
          .unwrap_or_default()
  }
  ```
  and in `plan_edits` the branch `None => Err(list.iter().map(|operation| no_section(operation, &path)).collect()),` becomes `None => create(input, document, &path, &list),`.
- Gates: as in POLY-WRITEBACK-OPENSPEC-1 (gated crate, no `unwrap`/`expect` in production code, no I/O). `openspec/patch.rs` ends near 370 lines (`wc -l`; budget 600). Run `cargo test -p vibe-dialect` (`openspec_patch` stays green), `cargo fmt --all`, `cargo clippy -p vibe-dialect --all-targets -- -D warnings`. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Add the items above to `openspec/patch.rs` and switch the `None` branch of `plan_edits` to `create`.
2. Create `crates/vibe-dialect/tests/openspec_new_capability.rs` exactly:
   ```rust
   //! A capability spec that a change creates (PROP-082 #PATCH-NEW-CAPABILITY).

   specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#PATCH-NEW-CAPABILITY");

   use vibe_core::manifest::change::OperationClass;
   use vibe_dialect::openspec::patch::new_capability_text;
   use vibe_dialect::{
       Diagnostic, PlannedOperation, SourceFile, SourceTree, TextEdit, apply_edits, patch_backend, recipe,
   };

   const NOTIFY_PATH: &str = "changes/add-notifications/specs/notifications/spec.md";

   /// The delta spec of the change `add-notifications` (10 lines).
   const NOTIFY: &str = concat!(
       "## Purpose\n",
       "\n",
       "Notifications tell a user about activity on the account, once a day at most.\n",
       "\n",
       "## ADDED Requirements\n",
       "\n",
       "### Requirement: Daily digest\n",
       "The system SHALL send one digest per day.\n",
       "#### Scenario: Activity happened\n",
       "- a digest is sent\n",
   );

   /// The capability spec the fold creates (12 lines).
   const CREATED: &str = concat!(
       "# notifications Specification\n",
       "\n",
       "## Purpose\n",
       "\n",
       "Notifications tell a user about activity on the account, once a day at most.\n",
       "\n",
       "## Requirements\n",
       "\n",
       "### Requirement: Daily digest\n",
       "The system SHALL send one digest per day.\n",
       "#### Scenario: Activity happened\n",
       "- a digest is sent\n",
   );

   fn tree(files: &[(&str, &str)]) -> SourceTree {
       SourceTree {
           files: files
               .iter()
               .map(|(path, text)| SourceFile { path: path.to_string(), bytes: text.as_bytes().to_vec() })
               .collect(),
       }
   }

   fn add(id: &str, document: &str, target: &str, source: &str, lines: (u32, u32)) -> PlannedOperation {
       PlannedOperation {
           id: id.to_string(),
           class: OperationClass::Add,
           document: document.to_string(),
           target: target.to_string(),
           parent: Some("Requirements".to_string()),
           to_key: None,
           reason: None,
           heir: None,
           payload: None,
           source: source.to_string(),
           start_line: lines.0,
           end_line: lines.1,
       }
   }

   fn plan(files: &[(&str, &str)], operations: &[PlannedOperation]) -> Result<Vec<TextEdit>, Vec<Diagnostic>> {
       patch_backend("openspec", "2.2").unwrap().plan(&tree(files), operations)
   }

   #[test]
   fn an_added_requirement_creates_its_capability_spec() {
       let files = [(NOTIFY_PATH, NOTIFY)];
       let edits = plan(&files, &[add("op-add-57f7875bfb0d", "notifications", "Daily_digest", NOTIFY_PATH, (7, 10))]).unwrap();
       assert_eq!(
           edits,
           [TextEdit {
               path: "specs/notifications/spec.md".to_string(),
               start: 0,
               end: 0,
               replacement: CREATED.as_bytes().to_vec(),
           }]
       );
       assert_eq!(
           new_capability_text(&tree(&files), "add-notifications", "notifications"),
           "# notifications Specification\n\n## Purpose\n\nNotifications tell a user about activity on the account, once a day at most.\n\n## Requirements\n"
       );
       let edited = apply_edits(&tree(&files), &edits).unwrap();
       let lowered = recipe("openspec", "2.2").unwrap().lower(&edited);
       let created = lowered.documents.iter().find(|document| document.path == "notifications").unwrap();
       let ids: Vec<&str> = created.units.iter().map(|unit| unit.id.as_str()).collect();
       assert_eq!(ids, ["Purpose", "Requirements", "Daily_digest", "Daily_digest-s-Activity_happened"]);
   }

   #[test]
   fn an_unusable_or_missing_purpose_gives_the_placeholder() {
       let placeholder = "TBD - created by archiving change add-notifications. Update Purpose after archive.";
       let commented = NOTIFY.replace(
           "Notifications tell a user about activity on the account, once a day at most.",
           "<!-- describe it -->",
       );
       let heading = NOTIFY.replace("Notifications tell a user", "### Notes\nNotifications tell a user");
       let without = NOTIFY.replace(
           "## Purpose\n\nNotifications tell a user about activity on the account, once a day at most.\n\n",
           "",
       );
       for text in [commented.as_str(), heading.as_str(), without.as_str()] {
           assert_eq!(
               new_capability_text(&tree(&[(NOTIFY_PATH, text)]), "add-notifications", "notifications"),
               format!("# notifications Specification\n\n## Purpose\n\n{placeholder}\n\n## Requirements\n")
           );
       }
       let nested = "changes/add-alerts/specs/platform/alerts/spec.md";
       let edits = plan(
           &[(nested, "## ADDED Requirements\n\n### Requirement: Alert\nThe system SHALL alert.\n#### Scenario: S\n- ok\n")],
           &[add("op-add-1", "platform/alerts", "Alert", nested, (3, 6))],
       )
       .unwrap();
       assert_eq!(edits[0].path, "specs/platform/alerts/spec.md");
       assert_eq!(
           String::from_utf8(edits[0].replacement.clone()).unwrap(),
           "# platform/alerts Specification\n\n## Purpose\n\nTBD - created by archiving change add-alerts. Update Purpose after archive.\n\n## Requirements\n\n### Requirement: Alert\nThe system SHALL alert.\n#### Scenario: S\n- ok\n"
       );
   }

   #[test]
   fn only_an_add_creates_a_capability_spec() {
       let mut replace = add("op-replace-1", "billing", "Invoice", "changes/tune/specs/billing/spec.md", (1, 1));
       replace.class = OperationClass::Replace;
       replace.parent = None;
       let found = plan(&[], &[replace]).unwrap_err();
       assert_eq!(found.len(), 1);
       assert_eq!(
           (found[0].code, found[0].message.as_str()),
           ("target-missing", "operation `op-replace-1` finds no Requirements section in `specs/billing/spec.md`")
       );
   }
   ```
   (The vectors were checked with a model of PATCH-NEW-CAPABILITY and PATCH-NORMALISATION. If the code gives other bytes, the code is wrong, not the vectors.)
3. Run the check (3 passed), then `cargo test -p vibe-dialect`, `cargo fmt --all` and `cargo clippy -p vibe-dialect --all-targets -- -D warnings`.
4. `wc -l crates/vibe-dialect/src/openspec/patch.rs` (under 600). Commit the Write list together.

**Not in this entry.** Creating directories or files on disk and the archive move (POLY-WRITEBACK-APPLY), the recipe's Warning for an unusable Purpose and any reading of the Purpose section other than the call of `new_capability_purpose` (POLY-OPENSPEC-CHANGE), a status change of a PROP fact, and a skeleton for any other edition.

Entries that write `crates/vibe-dialect/src/openspec/patch.rs` run one after another.
