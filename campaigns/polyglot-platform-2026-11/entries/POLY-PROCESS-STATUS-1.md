# POLY-PROCESS-STATUS-1

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe_requirements::process::process_status(project, change)` selects one open change (native, OpenSpec or Spec Kit, `native:<id>` and `<mount>:<name>` qualifiers, `no change` and `ambiguous` refusals), finds the files of each artifact of its standard process without following links or entering dot directories, and returns the `vibe-process-status/1` document with each artifact `done`, `ready` or `waiting` and its `missing` needs; `render_text` gives its text form; an OpenSpec change of another schema is refused and `skip_specs: true` makes `specs` done and skipped.

**Write.** `crates/vibe-requirements/Cargo.toml`, `Cargo.lock`, `crates/vibe-requirements/src/lib.rs`, `crates/vibe-requirements/src/process.rs` (new), `crates/vibe-requirements/src/process/tests.rs` (new), `vibevm/vibespecs/common/PROP-084-process-status.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-requirements --lib process::tests::`

**Depends on.** POLY-PROCESS-DATA-1, POLY-DIALECT-ROW

**Read first.**
- `crates/vibe-dialect/src/process.rs` (POLY-PROCESS-DATA-1): `Process { name, artifacts }`, `Artifact { id, patterns, needs }`, `FilePattern::{Literal, Tree}`, `FilePattern::matches`, `edition_process`, `native_process`
- `crates/vibe-core/src/manifest/source_descriptor/mod.rs` (exists with these items once POLY-DIALECT-ROW is done): `dialect_rows(manifest: &Manifest) -> Vec<(&SourceDescriptor, &DialectSource)>`, `DialectSource { dialect, edition, mount }`, `SourceDescriptor::selector().path()`
- `crates/vibe-core/src/manifest/change/mod.rs`: `ChangeId::parse`, `ChangeContext::for_node(manifest, selected_node, None)`, `ChangeContext::directory(&id)`, `ChangeManifest::parse_str(text, &context, &directory)`, `ChangeManifest::documents`, `CHANGE_MANIFEST`, `ChangeError`
- `crates/vibe-requirements/src/change/read.rs`: `read_saved_change` (how the native change directory is found; it is NOT used here, because it also reads and requires the input documents)
- `crates/vibe-requirements/src/lib.rs`: the module list (`pub mod change;`, `pub mod text;`)
- `crates/vibe-workspace/src/discovery.rs`: `Workspace::discover_selected`, `SelectedWorkspace { selected_root, selected, .. }`
- `vibevm/vibespecs/common/PROP-084-process-status.xml`: sections 2 to 6

**Spec.** spec://org.vibevm.core/vibevm/common/PROP-084#PATTERN-FORMS, #CHANGE-DIRECTORY, #NATIVE-READS-ONLY-THE-MANIFEST, #OPENSPEC-SCHEMA-SELECTION, #OPENSPEC-SKIP-SPECS, #ARTIFACT-STATES, #STATUS-CHANGE-SELECTION, #STATUS-IS-NOT-A-VERDICT, #OPEN-QUESTIONS-DO-NOT-CHANGE-STATE (all under spec://org.vibevm.core/vibevm/common/PROP-084). Status: these nine become impl/done in this entry (step 6). STATUS-COMMAND, STATUS-IS-READ-ONLY, STATUS-REPORT and STATUS-TEXT-FORM are done with the command in POLY-PROCESS-STATUS-2.

**Decisions already made.**
- Add `vibe-dialect.workspace = true` under `[dependencies]` of `crates/vibe-requirements/Cargo.toml` unless that exact line is already there (POLY-OVERLAY-MODEL-1 adds it earlier; a second copy would be a duplicate key), and add `serde.workspace = true` there unless that exact line is already there (ADV-SDD-CHANGE-READ-1 and POLY-MODEL-UNITS-3 add it). Building updates `Cargo.lock`; commit it. `lib.rs` gains `pub mod process;` with the doc line `/// The status of a change's declared process (PROP-084): which artifacts exist, which can be written now and which wait.`
- Items of `process.rs` (first line `//! The status of one change's standard process (PROP-084): existence of files only; nothing is written, run or lowered.`, then `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-084#ARTIFACT-STATES");`):
  ```rust
  /// The `protocol` member of the status document.
  pub const PROCESS_STATUS_PROTOCOL: &str = "vibe-process-status/1";

  /// The state of one artifact (PROP-084 ##ARTIFACT-STATES).
  #[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
  #[serde(rename_all = "lowercase")]
  pub enum ArtifactState {
      Done,
      Ready,
      Waiting,
  }

  /// One element of `artifacts` (PROP-084 ##STATUS-REPORT).
  #[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
  pub struct ArtifactStatus {
      pub id: &'static str,
      pub state: ArtifactState,
      pub skipped: bool,
      /// Matching files relative to the change directory, `/`-separated, sorted by bytes.
      pub files: Vec<String>,
      /// The ids of `needs` that are not done, in definition order; empty unless `waiting`.
      pub missing: Vec<&'static str>,
  }

  /// The `vibe-process-status/1` document (PROP-084 ##STATUS-REPORT); a
  /// Rust-owned serde document, not a registered format.
  #[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
  pub struct ProcessStatus {
      pub protocol: &'static str,
      pub change: String,
      pub directory: String,
      pub dialect: String,
      pub edition: Option<String>,
      pub mount: Option<String>,
      pub process: &'static str,
      pub artifacts: Vec<ArtifactStatus>,
  }
  ```
  `ArtifactState` has `pub fn as_str(self) -> &'static str` (`done`, `ready`, `waiting`). The error, with `#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-084#STATUS-CHANGE-SELECTION")]`:
  ```rust
  #[derive(Debug, thiserror::Error)]
  pub enum ProcessError {
      #[error("no change `{id}` in this project (violates REQ spec://org.vibevm.core/vibevm/common/PROP-084#STATUS-CHANGE-SELECTION ; fix: name an open change of this project)")]
      NoChange { id: String },
      #[error("change `{id}` is ambiguous: {candidates}; write `native:{id}` or `<mount>:{id}` (violates REQ spec://org.vibevm.core/vibevm/common/PROP-084#STATUS-CHANGE-SELECTION ; fix: qualify the change id)")]
      Ambiguous { id: String, candidates: String },
      #[error("unsupported-construct: change `{change}` uses the OpenSpec schema `{schema}`; only `spec-driven` has a standard process (violates REQ spec://org.vibevm.core/vibevm/common/PROP-084#OPENSPEC-SCHEMA-SELECTION ; fix: give the change the schema spec-driven)")]
      UnsupportedSchema { change: String, schema: String },
      #[error("the project cannot be read: {reason} (violates REQ spec://org.vibevm.core/vibevm/common/PROP-084#STATUS-COMMAND ; fix: pass --path to a project with a readable vibe.toml)")]
      Project { reason: String },
      #[error(transparent)]
      Change(#[from] vibe_core::manifest::change::ChangeError),
  }
  ```
  The PROP-084 message is the start of each text; the house form follows it (DESIGN section 12).
- `pub fn process_status(project: &Path, change: &str) -> Result<ProcessStatus, ProcessError>` with `#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-084#STATUS-CHANGE-SELECTION")]`, in this order:
  1. `Workspace::discover_selected(project)`, then `std::fs::read_to_string(selected.selected_root.join("vibe.toml"))`, then `vibe_core::manifest::Manifest::parse_str`; any failure is `Project { reason: <the error's Display> }`. `root` is `selected.selected_root`; `node` is `selected.selected.as_str()`.
  2. Qualifier: when `change` contains `:`, the part before the first `:` is the qualifier and the rest is the name; otherwise there is no qualifier and the name is `change`. A name that is empty, `.`, `..`, or holds `/` or `\` gives no candidate.
  3. Candidates, in this order. Native, unless a qualifier other than `native` is given: `ChangeId::parse(name)` and `ChangeContext::for_node(&manifest, node, None)` both succeed, `root/<context.directory(&id)>/change.toml` is a regular file (`std::fs::symlink_metadata(..).is_ok_and(|m| m.is_file())`) and `closure.toml` beside it does not exist (a closed change is never a candidate). Then, unless the qualifier is `native`, for every `(row, source)` of `vibe_core::manifest::dialect_rows(&manifest)` in manifest order whose `source.mount` equals the qualifier when one is given: with `dir = row.selector().path()` and `join(a, b)` meaning `b` when `a` is `.` and `a/b` otherwise, for `openspec`/`2.2` the directory `join(dir, "changes/<name>")` when `name != "archive"`, for `speckit`/`1.4` the directory `join(dir, "specs/<name>")`, each a candidate when it is a directory (`symlink_metadata(..).is_ok_and(|m| m.is_dir())`); every other edition gives no candidate. A row is looked at only when `vibe_dialect::edition_process(&source.dialect, &source.edition)` is `Some(process)` (exactly `openspec/2.2` and `speckit/1.4`), and its candidate keeps that `process`, so step 5 never unwraps an `Option`.
  4. No candidate: `NoChange { id: change }` (the argument as given). More than one: `Ambiguous { id: name, candidates }`, where `candidates` is the word `native` for the native candidate and the mount of each dialect candidate, in candidate order, joined by `, `.
  5. The process. Native: read `change.toml` (UTF-8, else `Project`), `ChangeManifest::parse_str(&text, &context, &context.directory(&id))?` (a refusal is `Change`), then `vibe_dialect::native_process(manifest.documents())`; dialect `native`, edition and mount `None`, `directory` = `vibe_core::machine_json_path(&context.directory(&id))`. OpenSpec: the schema name is the name of the first line of `<change dir>/.openspec.yaml` that begins at column 1 with `schema:`; when that file has no such line or cannot be read as UTF-8 text, the first such line of `join(dir, "config.yaml")`; otherwise `spec-driven`. The name is the rest of the line after `schema:`, with spaces (U+0020) removed at both ends and one pair of surrounding `'` or `"` removed. A name other than `spec-driven` is `UnsupportedSchema { change: name, schema }`. `skip_specs` is true when a line of `.openspec.yaml`, with trailing spaces removed, equals `skip_specs: true`. The process is the one the candidate kept (`spec-driven`). Spec Kit: the process the candidate kept (`core`); no file is read. For both, `dialect`, `edition` and `mount` come from `source`, and `directory` is the candidate directory string. No other file of the change is opened (NATIVE-READS-ONLY-THE-MANIFEST, STATUS-IS-READ-ONLY).
  6. Files of an artifact, relative to the change directory: a `Literal(path)` gives `path` when no segment of it begins with `.` and every component below the change directory is reached without a symbolic link and the last one is a regular file; a `Tree { directory, .. }` walks `<change dir>/<directory>` with `std::fs::read_dir` and `symlink_metadata`, never enters or lists an entry whose name begins with `.`, never follows a symbolic link, and keeps every regular file whose relative path `pattern.matches(..)`. Files are sorted by bytes and repeats dropped. When `skip_specs` holds, the artifact `specs` has no file, `skipped: true` and is done.
  7. States (ARTIFACT-STATES): an artifact is done when it has a file or is skipped; otherwise `ready` when every id of its `needs` is done, else `waiting` with `missing` = the artifacts of the process, in definition order, whose id is in its `needs` and that are not done. `missing` is empty for `done` and `ready`.
- `pub fn render_text(status: &ProcessStatus) -> String` with `#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-084#STATUS-TEXT-FORM")]`: the line `process-status: change=<change> process=<process> dialect=<dialect> artifacts=<count>`, then per artifact `<id> state=<state> files=<count>`, followed by ` skipped=true` when skipped and ` needs=<missing joined by ,>` when waiting; every line ends with `\n`.
- Gates: vibe-requirements is gated: no `unwrap`/`expect` in production code; the thiserror enum carries its `#[spec]` edge and every non-transparent message cites `spec://`; the items live in `process.rs`, and `lib.rs` declares only the module, so no doctest is required. No network, no process, no write. File budget 600: `process.rs` ends near 300 lines, `tests.rs` near 220. `cargo clippy -p vibe-requirements --all-targets -- -D warnings` must pass. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Edit `Cargo.toml` (each dependency line only when that exact line is absent) and `lib.rs`; create `process.rs` with the items above and `#[cfg(test)] mod tests;` at its end.
2. Create `crates/vibe-requirements/src/process/tests.rs` with `use super::*;`, `use std::fs;`, `use std::path::Path;` and:
   ```rust
   const OPENSPEC_ROW: &str = "[[project.sources]]\ndirectory = \"openspec\"\nmedia = \"text/markdown\"\ninterpretation = \"dialect\"\nrole = \"spec\"\nloading = \"scan\"\ndialect = \"openspec\"\nedition = \"2.2\"\nmount = \"openspec\"\n";
   const SPECKIT_ROW: &str = "[[project.sources]]\ndirectory = \".\"\nmedia = \"text/markdown\"\ninterpretation = \"dialect\"\nrole = \"spec\"\nloading = \"scan\"\ndialect = \"speckit\"\nedition = \"1.4\"\nmount = \"speckit\"\n";
   const CHANGE: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../formats/corpora/change-manifest/e1/valid/representative.toml"));
   const NATIVE_ID: &str = "chg-0123456789abcdef0123456789abcdef";

   fn project(rows: &str) -> tempfile::TempDir {
       let root = tempfile::tempdir().unwrap();
       write(root.path(), "vibe.toml", &format!("[project]\ngroup = \"org.fixture\"\nname = \"alpha\"\nversion = \"1.0.0\"\n{rows}"));
       root
   }

   fn write(root: &Path, rel: &str, text: &str) {
       let path = root.join(rel);
       fs::create_dir_all(path.parent().unwrap()).unwrap();
       fs::write(path, text).unwrap();
   }

   fn native(rel: &str) -> String {
       vibe_core::machine_json_path(&vibe_core::layout::current_specs_root().join(rel))
   }
   ```
3. Tests:
   - `an_openspec_change_follows_spec_driven`: `project(OPENSPEC_ROW)` with `openspec/changes/remember-me/proposal.md` = `# Remember me\n` and `openspec/changes/remember-me/specs/session/spec.md` = `## ADDED Requirements\n`; `process_status(root, "remember-me").unwrap()` serialises with `serde_json::to_string` to exactly
     ```
     {"protocol":"vibe-process-status/1","change":"remember-me","directory":"openspec/changes/remember-me","dialect":"openspec","edition":"2.2","mount":"openspec","process":"spec-driven","artifacts":[{"id":"proposal","state":"done","skipped":false,"files":["proposal.md"],"missing":[]},{"id":"specs","state":"done","skipped":false,"files":["specs/session/spec.md"],"missing":[]},{"id":"design","state":"ready","skipped":false,"files":[],"missing":[]},{"id":"tasks","state":"waiting","skipped":false,"files":[],"missing":["design"]}]}
     ```
     and `render_text` of it equals exactly (five lines, each ending in `\n`):
     ```
     process-status: change=remember-me process=spec-driven dialect=openspec artifacts=4
     proposal state=done files=1
     specs state=done files=1
     design state=ready files=0
     tasks state=waiting files=0 needs=design
     ```
   - `a_native_change_reads_only_its_manifest`: `project("")` with `native(&format!("changes/{NATIVE_ID}/change.toml"))` = `CHANGE` and `native(&format!("changes/{NATIVE_ID}/intent.md"))` = `# Intent\n` (no `acceptance.md`, no `closure.md`); `process_status(root, NATIVE_ID)` has `dialect == "native"`, `edition == None`, `mount == None`, `process == "native"`, `directory == native(&format!("changes/{NATIVE_ID}"))`, and artifacts as `(id, state, files, missing)`: `("intent", Done, ["intent.md"], [])`, `("acceptance", Ready, [], [])`, `("delta", Waiting, [], ["acceptance"])`, `("work", Waiting, [], ["acceptance"])`. After writing `delta.toml` = `schema = 1\n` in the change directory, `delta` is `Done` with `["delta.toml"]` (the file alone makes it done, whatever its needs). After writing `change.toml` = `not toml\n`, the result is `Err(ProcessError::Change(_))`.
   - `a_speckit_feature_and_openspec_metadata`: `project(SPECKIT_ROW)` with `specs/007-remember-me/spec.md` = `# Feature Specification: Remember me\n` and `specs/007-remember-me/plan.md` = `# Plan\n`: `process_status(root, "007-remember-me")` has `dialect == "speckit"`, `edition == Some("1.4")`, `mount == Some("speckit")`, `directory == "specs/007-remember-me"`, `process == "core"`, artifacts `("spec", Done, ["spec.md"], [])`, `("plan", Done, ["plan.md"], [])`, `("tasks", Ready, [], [])`. A second `project(OPENSPEC_ROW)` with `openspec/changes/quick-fix/proposal.md` = `x\n`, `openspec/changes/quick-fix/.openspec.yaml` = `schema: spec-driven\nskip_specs: true\n` and `openspec/changes/quick-fix/specs/.draft/spec.md` = `x\n` gives `specs` as `Done` with `skipped == true` and no file, and `tasks` as `Waiting` with `missing == ["design"]`; then `openspec/changes/custom/proposal.md` = `x\n` with `openspec/changes/custom/.openspec.yaml` = `schema: "my-flow"\n` gives `Err(ProcessError::UnsupportedSchema { .. })`, and `openspec/changes/team/proposal.md` = `x\n` with `openspec/config.yaml` = `schema: 'team-flow'\n` gives the same refusal with the schema `team-flow`. The texts are checked with:
     ```rust
     assert!(custom.to_string().starts_with("unsupported-construct: change `custom` uses the OpenSpec schema `my-flow`; only `spec-driven` has a standard process"));
     assert!(team.to_string().starts_with("unsupported-construct: change `team` uses the OpenSpec schema `team-flow`; only `spec-driven` has a standard process"));
     ```
   - `selection_refuses_unknown_and_ambiguous_ids`: `project(&format!("{OPENSPEC_ROW}{SPECKIT_ROW}"))` with `native("changes/remember-me/change.toml")` = `not toml\n`, `openspec/changes/remember-me/proposal.md` = `x\n`, `specs/remember-me/spec.md` = `x\n` and `openspec/changes/archive/2026-01-01-old/proposal.md` = `x\n`: `process_status(root, "remember-me")` is `Err(ProcessError::Ambiguous { .. })`; `"openspec:remember-me"` gives process `spec-driven`; `"speckit:remember-me"` gives process `core`; `"native:remember-me"` gives `Err(ProcessError::Change(_))`; `"nope"`, `"archive"` and `"../x"` give `Err(ProcessError::NoChange { .. })`. The texts are checked with:
     ```rust
     assert!(ambiguous.to_string().starts_with("change `remember-me` is ambiguous: native, openspec, speckit; write `native:remember-me` or `<mount>:remember-me`"));
     assert!(nope.to_string().starts_with("no change `nope` in this project"));
     ```
4. Run the check, then `cargo test -p vibe-requirements`, `cargo fmt -p vibe-requirements` and `cargo clippy -p vibe-requirements --all-targets -- -D warnings`.
5. Confirm that `process.rs` opens no file other than `vibe.toml`, `change.toml`, `.openspec.yaml` and `config.yaml`, and calls no recipe.
6. In `vibevm/vibespecs/common/PROP-084-process-status.xml` change `status="spec/done"` to `status="impl/done"` in exactly these opening tags, each occurring once: `<PATTERN-FORMS fact="true" status="spec/done">`, `<CHANGE-DIRECTORY fact="true" status="spec/done">`, `<NATIVE-READS-ONLY-THE-MANIFEST fact="true" status="spec/done">`, `<OPENSPEC-SCHEMA-SELECTION fact="true" status="spec/done">`, `<OPENSPEC-SKIP-SPECS fact="true" status="spec/done">`, `<ARTIFACT-STATES fact="true" status="spec/done">`, `<STATUS-CHANGE-SELECTION fact="true" status="spec/done">`, `<STATUS-IS-NOT-A-VERDICT fact="true" status="spec/done">`, `<OPEN-QUESTIONS-DO-NOT-CHANGE-STATE fact="true" status="spec/done">`. Change no other byte.

**Not in this entry.** The command `vibe process status` (POLY-PROCESS-STATUS-2), a YAML library, lowering a change, questions, gates, custom schemas, and any other process than the three standard ones.

Entries that write `crates/vibe-requirements/Cargo.toml`, `Cargo.lock`, `crates/vibe-requirements/src/lib.rs` or `vibevm/vibespecs/common/PROP-084-process-status.xml` run one after another.
