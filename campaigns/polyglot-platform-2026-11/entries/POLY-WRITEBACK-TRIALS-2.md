# POLY-WRITEBACK-TRIALS-2

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `crates/vibe-cli/tests/openspec_corpus_fold.rs` also runs the four steps of the corpus case `rename-then-modify` and the step of `new-capability` with the real `vibe` commands: the written capability specs equal the expected bytes, the capability spec lowered again holds each unit with exactly the digest the fold reported (the renamed requirement, its tombstone `Idle_timeout` with `ref` `#Session_timeout`, the new capability's `Daily_digest`), and every step document and every declared directory after a writing step equal the committed `expected/step-<n>.json` and `expected/after-<n>/` (acceptance trial 4 of the campaign).

**Write.** `crates/vibe-cli/tests/openspec_corpus_fold.rs`, `crates/vibe-dialect/tests/corpus/openspec/2.2/rename-then-modify/expected/step-*.json`, `crates/vibe-dialect/tests/corpus/openspec/2.2/rename-then-modify/expected/after-*/**`, `crates/vibe-dialect/tests/corpus/openspec/2.2/new-capability/expected/step-1.json`, `crates/vibe-dialect/tests/corpus/openspec/2.2/new-capability/expected/after-1/**`, `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test openspec_corpus_fold -- rename_then_modify new_capability`

**Depends on.** POLY-WRITEBACK-TRIALS-1

**Read first.**
- `crates/vibe-cli/tests/openspec_corpus_fold.rs` (POLY-WRITEBACK-TRIALS-1): `Run`, `Run::step`, `Run::live_digest`, `Step`, `Step::matches_corpus`, `undated`, `files_below`, and the decision on missing expected files.
- `crates/vibe-dialect/tests/corpus/openspec/2.2/rename-then-modify/input/` and `new-capability/input/` (POLY-OPENSPEC-CORPUS-1, -2): every file.
- `crates/vibe-requirements/src/change/model/dialect.rs` and `model/documents.rs` (POLY-LINK-CHANGES-1, POLY-OVERLAY-MODEL-2): `read_dialect_changes`, `DocumentSet::get(key) -> Option<&CurrentDocument>`, `CurrentDocument::doc`.
- `crates/vibe-specdoc/src/doc.rs`: `SpecDoc`, `Section { id, sections, status, .. }`, `StatusEl::r#ref`.
- `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml` section `<conformance>`: CORPUS-FOLD-FILES, CASE-RENAME-THEN-MODIFY, CASE-NEW-CAPABILITY; TOMBSTONE-SECTIONS.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-082#CORPUS-FOLD-FILES`, in part `#CASE-RENAME-THEN-MODIFY` and `#CASE-NEW-CAPABILITY`. Status: CORPUS-FOLD-FILES becomes impl/done in this entry (step 6): with POLY-WRITEBACK-TRIALS-1 every case whose fact names steps holds its step documents and its `after-<n>` directories, read by this test. The two case facts become impl/done with the comparison with upstream (POLY-WRITEBACK-TRIALS-4).

**Decisions already made.**
- The check before and after the work: the filter names two tests that do not exist yet, so the test binary runs zero tests and the wrapper exits 1. After the work both run and pass.
- The expected files follow the decision of POLY-WRITEBACK-TRIALS-1: the step documents and every `vibe-change.toml` and `closure.toml` of an `after-<n>` directory (also those that repeat an earlier `after-<n>` file) are written by vibe, in one record run with `VIBE_RECORD_CORPUS` set; the capability specs below and the byte copies of `input/` files are written by hand and are the contract. A capability spec that differs from its bytes here, or an assertion below that fails, is a defect of the fold: stop and report the case, the step and the difference instead of editing an expected file.
- POLY-OPENSPEC-CORPUS-3 creates three of these files with exactly the same bytes (`rename-then-modify/expected/after-4/specs/session/spec.md`, `new-capability/expected/after-1/specs/session/spec.md` and `new-capability/expected/after-1/specs/notifications/spec.md`). When one of them exists already, it must equal the bytes given here byte for byte and stays as it is.
- The directories, each holding exactly the files listed (a copy is a byte copy of the same path below `input/` unless another source is named):
  - `rename-then-modify/expected/after-1/`: `specs/session/spec.md` (copy); `changes/rename-idle-timeout/proposal.md`, `changes/rename-idle-timeout/specs/session/spec.md` (copies); `changes/rename-idle-timeout/vibe-change.toml` (written by vibe); `changes/shorten-session-timeout/proposal.md`, `changes/shorten-session-timeout/specs/session/spec.md` (copies).
  - `rename-then-modify/expected/after-2/`: `specs/session/spec.md` (`RENAMED`, below); `changes/archive/0000-00-00-rename-idle-timeout/proposal.md` and `changes/archive/0000-00-00-rename-idle-timeout/specs/session/spec.md` (copies of `input/changes/rename-idle-timeout/proposal.md` and `input/changes/rename-idle-timeout/specs/session/spec.md`); `changes/archive/0000-00-00-rename-idle-timeout/vibe-change.toml` (the bytes of `after-1/changes/rename-idle-timeout/vibe-change.toml`); `changes/archive/0000-00-00-rename-idle-timeout/closure.toml` (written by vibe); `changes/shorten-session-timeout/proposal.md`, `changes/shorten-session-timeout/specs/session/spec.md` (copies).
  - `rename-then-modify/expected/after-3/`: every file of `after-2/` with the same bytes, plus `changes/shorten-session-timeout/vibe-change.toml` (written by vibe).
  - `rename-then-modify/expected/after-4/`: `specs/session/spec.md` (`SHORTENED`, below); the four files of `after-2/changes/archive/0000-00-00-rename-idle-timeout/` with the same bytes; `changes/archive/0000-00-00-shorten-session-timeout/proposal.md` and `changes/archive/0000-00-00-shorten-session-timeout/specs/session/spec.md` (copies of `input/changes/shorten-session-timeout/proposal.md` and `input/changes/shorten-session-timeout/specs/session/spec.md`); `changes/archive/0000-00-00-shorten-session-timeout/vibe-change.toml` (the bytes of `after-3/changes/shorten-session-timeout/vibe-change.toml`); `changes/archive/0000-00-00-shorten-session-timeout/closure.toml` (written by vibe).
  - `new-capability/expected/after-1/`: `specs/session/spec.md` (copy); `specs/notifications/spec.md` (`NOTIFICATIONS`, below); `changes/archive/0000-00-00-add-notifications/proposal.md`, `changes/archive/0000-00-00-add-notifications/specs/notifications/spec.md` and `changes/archive/0000-00-00-add-notifications/vibe-change.toml` (copies of the same files below `input/changes/add-notifications/`); `changes/archive/0000-00-00-add-notifications/closure.toml` (written by vibe).
- The capability specs, each with exactly these lines and one final LF. `RENAMED` (21 lines, the input with its requirement header renamed; PATCH-EDITS keeps every other line):
  ```
  # Session

  ## Purpose

  Sessions keep a user signed in between requests and end when the user is away.

  ## Requirements

  ### Requirement: Session timeout

  The system SHALL end a session after 15 minutes without activity.

  #### Scenario: Active session is kept

  - **WHEN** a request arrives within 15 minutes
  - **THEN** the session stays open

  #### Scenario: Session ends when idle

  - **WHEN** no request arrives for 15 minutes
  - **THEN** the session is closed
  ```
  `SHORTENED` (21 lines) is `RENAMED` with each of the three `15 minutes` written `10 minutes`:
  ```
  # Session

  ## Purpose

  Sessions keep a user signed in between requests and end when the user is away.

  ## Requirements

  ### Requirement: Session timeout

  The system SHALL end a session after 10 minutes without activity.

  #### Scenario: Active session is kept

  - **WHEN** a request arrives within 10 minutes
  - **THEN** the session stays open

  #### Scenario: Session ends when idle

  - **WHEN** no request arrives for 10 minutes
  - **THEN** the session is closed
  ```
  `NOTIFICATIONS` (16 lines, the skeleton of PATCH-NEW-CAPABILITY with the ADDED block):
  ```
  # notifications Specification

  ## Purpose

  Notifications tell a user what happened in their account since the last visit.

  ## Requirements

  ### Requirement: Daily digest

  The system SHALL send a daily digest of the account activity to every user.

  #### Scenario: Digest is sent

  - **WHEN** a day ends
  - **THEN** the user receives one digest
  ```
- "The same model" (trial 4): a fold result reports, per applied operation, the digest it planned; the test lowers the declared directory again through `read_dialect_changes` and finds that digest on the section with the target id (for the rename, its tombstone), so the patched files give back the planned model.
- Gates: the test file stays under 600 lines (about 320 after this entry); every new helper is used. `cargo fmt -p vibe-cli`, `cargo clippy -p vibe-cli --all-targets -- -D warnings`. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Add to `openspec_corpus_fold.rs`, after `impl Step`, exactly:
   ```rust
   impl Run {
       /// The lowered capability spec `openspec/<capability>` as the queries read it now.
       fn lowered(&self, capability: &str) -> vibe_specdoc::doc::SpecDoc {
           let selected = vibe_workspace::Workspace::discover_selected(self.root.path()).unwrap();
           let read = vibe_requirements::change::read_dialect_changes(&selected).unwrap();
           read.documents.get(&format!("openspec/{capability}")).unwrap().doc.clone()
       }
   }

   /// The section with the id `id` at any depth.
   fn find<'a>(sections: &'a [vibe_specdoc::doc::Section], id: &str) -> Option<&'a vibe_specdoc::doc::Section> {
       sections.iter().find_map(|section| {
           if section.id.as_deref() == Some(id) { Some(section) } else { find(&section.sections, id) }
       })
   }

   /// The ids of the direct children of `section`.
   fn child_ids(section: &vibe_specdoc::doc::Section) -> Vec<String> {
       section.sections.iter().filter_map(|child| child.id.clone()).collect()
   }
   ```
2. Test `rename_then_modify` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#CASE-RENAME-THEN-MODIFY")]`, `let run = Run::new("rename-then-modify");`, each step's assertions first and `step.matches_corpus()` last:
   - Step 1, `run.step(1, &["change", "pin", "rename-idle-timeout", "--json"], 0)`: `document["protocol"] == "vibe-change-pin/1"`, `["change"] == "rename-idle-timeout"`, `["operations"] == serde_json::json!([{"id": "op-rename-617b4267f15a", "before": null, "after": "sha256:13d845d8bf87fbc68519eb04ec1710d4bf271be98b9fe56754249e9a7d814db5"}])`, `written.is_some()`.
   - Step 2, `run.step(2, &["change", "apply", "rename-idle-timeout", "--json"], 0)`: `["outcome"] == "applied"`, `["files"] == serde_json::json!(["openspec/changes/archive/0000-00-00-rename-idle-timeout/closure.toml", "openspec/specs/session/spec.md"])`; with `let doc = run.lowered("session");`: `child_ids(find(&doc.sections, "Requirements").unwrap()) == ["Session_timeout", "Idle_timeout"]`, `child_ids(find(&doc.sections, "Session_timeout").unwrap()) == ["Session_timeout-s-Active_session_is_kept", "Session_timeout-s-Session_ends_when_idle"]`, the section `Idle_timeout` has `status.as_ref().unwrap().r#ref == Some("#Session_timeout".to_string())`, and with `let tombstone = vibe_specdoc::unit_digest(find(&doc.sections, "Idle_timeout").unwrap());`, `["operations"][0]["result"] == tombstone`.
   - Step 3: `let session = run.live_digest("spec://org.acme/auth/openspec/session#Session_timeout");` then `run.step(3, &["change", "pin", "shorten-session-timeout", "--json"], 0)`: `["operations"] == serde_json::json!([{"id": "op-replace-3d0c4b28e2ec", "before": null, "after": session}])`, `written.is_some()`.
   - Step 4, `run.step(4, &["change", "apply", "shorten-session-timeout", "--json"], 0)`: `["outcome"] == "applied"`, `["files"] == serde_json::json!(["openspec/changes/archive/0000-00-00-shorten-session-timeout/closure.toml", "openspec/specs/session/spec.md"])`; with `let doc = run.lowered("session");`: `["operations"][0]["result"] == vibe_specdoc::unit_digest(find(&doc.sections, "Session_timeout").unwrap())`, and `vibe_specdoc::unit_digest(find(&doc.sections, "Idle_timeout").unwrap()) == tombstone` (the tombstone is unchanged).
3. Test `new_capability` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#CASE-NEW-CAPABILITY")]`, `let run = Run::new("new-capability");`, step 1, `run.step(1, &["change", "apply", "add-notifications", "--json"], 0)`: `["outcome"] == "applied"`, `["operations"][0]["id"] == "op-add-57f7875bfb0d"`, `["operations"][0]["outcome"] == "applied"`, `["files"] == serde_json::json!(["openspec/changes/archive/0000-00-00-add-notifications/closure.toml", "openspec/specs/notifications/spec.md"])`, and `["operations"][0]["result"] == vibe_specdoc::unit_digest(find(&run.lowered("notifications").sections, "Daily_digest").unwrap())`; then `step.matches_corpus()`.
4. Create the five `expected/after-<n>/` directories of the decision with every file that is not named `vibe-change.toml` or `closure.toml`: the capability specs with the given bytes (when POLY-OPENSPEC-CORPUS-3 created one already, verify that its bytes equal the given ones and keep it), the byte copies of `input/` files, and the repeats of earlier `after-<n>` files; leave every `vibe-change.toml`, every `closure.toml` and the `step-<n>.json` files to the record run.
5. Run the record run once, `VIBE_RECORD_CORPUS=1 cargo test -p vibe-cli --test openspec_corpus_fold -- rename_then_modify new_capability` (it writes the five step documents and every `vibe-change.toml` and `closure.toml` of the five directories); read each written file against the assertions of its step. Then run the check (2 passed); then the whole `cargo test -p vibe-cli --test openspec_corpus_fold` (6 passed), `cargo test -p vibe-dialect --test openspec_corpus`, `cargo fmt -p vibe-cli` and `cargo clippy -p vibe-cli --all-targets -- -D warnings`.
6. In `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml` replace `<CORPUS-FOLD-FILES fact="true" status="spec/done">` with `<CORPUS-FOLD-FILES fact="true" status="impl/done">`. Change no other byte. Commit the Write list together.

**Not in this entry.** `upstream/` and the comparison with it (POLY-OPENSPEC-CORPUS-3, POLY-WRITEBACK-TRIALS-4), a status change of the case facts, changing an `input/` or `expected/lowered/` file, and any write into the corpus other than the record run of POLY-WRITEBACK-TRIALS-1.

Entries that write `crates/vibe-cli/tests/openspec_corpus_fold.rs`, `crates/vibe-dialect/tests/corpus/openspec/2.2/**` or `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml` run one after another.
