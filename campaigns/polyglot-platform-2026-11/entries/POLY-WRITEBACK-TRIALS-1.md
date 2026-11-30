# POLY-WRITEBACK-TRIALS-1

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `crates/vibe-cli/tests/openspec_corpus_fold.rs` copies the `input/` of the corpus cases `scenario-loss`, `lost-update`, `validate-green-not-applicable` and `rename-and-modify-in-one-change` into scratch projects, runs their steps with the real `vibe` commands exactly as the case facts write them, finds `child-unaccounted`, `stale-base`, `unpinned-base`, `target-missing` and the refused fold of a change with an Error as the facts say, and compares every step document with the committed `expected/step-<n>.json` and the declared directory after the one writing step with `expected/after-1/` (acceptance trial 6 of the campaign, OpenSpec half).

**Write.** `crates/vibe-cli/tests/openspec_corpus_fold.rs` (new), `crates/vibe-dialect/tests/corpus/openspec/2.2/scenario-loss/expected/step-*.json`, `crates/vibe-dialect/tests/corpus/openspec/2.2/lost-update/expected/step-*.json`, `crates/vibe-dialect/tests/corpus/openspec/2.2/lost-update/expected/after-1/**`, `crates/vibe-dialect/tests/corpus/openspec/2.2/validate-green-not-applicable/expected/step-*.json`, `crates/vibe-dialect/tests/corpus/openspec/2.2/rename-and-modify-in-one-change/expected/step-1.json`, `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test openspec_corpus_fold`

**Depends on.** POLY-WRITEBACK-APPLY-7, POLY-WRITEBACK-PINS-3, POLY-OPENSPEC-CORPUS, POLY-LINK-CHANGES-2

**Read first.**
- `crates/vibe-dialect/tests/corpus/openspec/2.2/scenario-loss/`, `lost-update/`, `validate-green-not-applicable/`, `rename-and-modify-in-one-change/` (POLY-OPENSPEC-CORPUS-1, -2): every file below `input/`.
- `crates/vibe-dialect/tests/openspec_corpus.rs` (POLY-OPENSPEC-CORPUS-1): `case_dir` and `files_below`, the pattern of the walker below.
- `crates/vibe-cli/tests/cli_change_apply_openspec.rs` (POLY-WRITEBACK-APPLY-6): `MANIFEST` and the `UserScratch` use.
- `crates/vibe-requirements/src/change/model/dialect.rs` (POLY-LINK-CHANGES-1, -2): `read_dialect_changes`, `DocumentSet::live_unit`; `resolve`, by which a bare change name such as `drop-scenario` names the open OpenSpec change of that name (its test `show_resolves_native_dialect_and_qualified_ids` asserts it for `remember-me`).
- `crates/vibe-requirements/src/change/fold/report.rs` (POLY-OVERLAY-PLAN-1): the members of `vibe-fold-plan/1` (`operations[]` with `id`, `class`, `target`, `parent`, `freshness`, `outcome`, `code`, `base`, `current`, `planned`, `renamed_to`; `would_drop[]` with `operation`, `target`, `missing`).
- `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml` section `<conformance>`: CORPUS-FOLD-FILES and the four case facts; PROP-081 CASE-WITHOUT-UPSTREAM.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-082#CASE-LOST-UPDATE`, `spec://org.vibevm.core/vibevm/common/PROP-082#CASE-VALIDATE-GREEN-NOT-APPLICABLE`, `spec://org.vibevm.core/vibevm/common/PROP-082#CASE-RENAME-AND-MODIFY-IN-ONE-CHANGE`, in part `#CORPUS-FOLD-FILES` and `#CASE-SCENARIO-LOSS`. Status: CASE-LOST-UPDATE, CASE-VALIDATE-GREEN-NOT-APPLICABLE and CASE-RENAME-AND-MODIFY-IN-ONE-CHANGE become impl/done in this entry (step 6): their lowering is POLY-OPENSPEC-CORPUS, their steps are this entry, and for each the upstream tool differs on purpose, so its recording is only checked to exist (POLY-OPENSPEC-CORPUS-3). CORPUS-FOLD-FILES becomes impl/done with the last cases (POLY-WRITEBACK-TRIALS-2); CASE-SCENARIO-LOSS with the comparison with upstream (POLY-WRITEBACK-TRIALS-4).

**Decisions already made.**
- The check before and after the work: no test target `openspec_corpus_fold` exists today, so cargo fails and the wrapper exits non-zero. After the work four tests run and pass.
- The steps are the commands of the case facts, word for word after `vibe`, with `--path <scratch root>` appended; changes are named by their bare names as the facts write them. The scratch project is a temporary directory holding `vibe.toml` = `MANIFEST` and a copy of `input/` as `openspec/`; the command runs with `vibe_test_support::UserScratch` as its user home.
- Who writes the expected files (PROP-081 CASE-WITHOUT-UPSTREAM: "written by hand or by vibe"): the capability spec and the copies of `after-1` by hand (step 4); the step documents and `closure.toml` by vibe, in one record run (step 5), never by copying console text. With the environment variable `VIBE_RECORD_CORPUS` set, `matches_corpus` first writes each missing `expected/step-<n>.json` from what the step printed (dates already written `0000-00-00`) and each missing file of `expected/after-<n>/` named `closure.toml` or `vibe-change.toml` from what the step wrote; it never overwrites a file and writes no other file, and then compares exactly as without the variable. Each test asserts what the case fact says about the step (below) before `matches_corpus`, so a wrong fold fails the record run as well. Without the variable the test only reads the corpus, and a missing file stops it with the text the step printed or wrote. The check runs without the variable. A difference in a file that exists, or an assertion of a case fact that fails, is a defect of the fold, not of the corpus: stop and report the case, the step and the difference instead of editing an expected file.
- Dates: `matches_corpus` compares the document and the paths of the declared directory after writing the date of every archive name `0000-00-00` (`undated`, PROP-082 CORPUS-FOLD-FILES); the contents of written files hold no date.
- `lost-update/expected/after-1/` holds exactly these eight files: `specs/session/spec.md` with the bytes below; `changes/archive/0000-00-00-ten-minutes/proposal.md`, `changes/archive/0000-00-00-ten-minutes/specs/session/spec.md` and `changes/archive/0000-00-00-ten-minutes/vibe-change.toml`, byte copies of the same files below `input/changes/ten-minutes/`; `changes/archive/0000-00-00-ten-minutes/closure.toml`, written by vibe; and `changes/twenty-minutes/proposal.md`, `changes/twenty-minutes/specs/session/spec.md` and `changes/twenty-minutes/vibe-change.toml`, byte copies of the same paths below `input/`. The capability spec after step 1 (21 lines plus one final LF):
  ```
  # Session

  ## Purpose

  Sessions keep a user signed in between requests and end when the user is away.

  ## Requirements

  ### Requirement: Idle timeout

  The system SHALL end a session after 10 minutes without activity.

  #### Scenario: Active session is kept

  - **WHEN** a request arrives within 10 minutes
  - **THEN** the session stays open

  #### Scenario: Session ends when idle

  - **WHEN** no request arrives for 10 minutes
  - **THEN** the session is closed
  ```
  No other case of this entry writes a file in any step, so no other `after-<n>` directory exists.
- Gates: the test file uses `unwrap` (tests may) and stays under 600 lines (about 230); it starts with a `//!` line. Every helper is used by a test of this entry (clippy `-D warnings` with `--all-targets` rejects dead code). `cargo fmt -p vibe-cli`, `cargo clippy -p vibe-cli --all-targets -- -D warnings`. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Create `crates/vibe-cli/tests/openspec_corpus_fold.rs` with exactly this text, followed by the tests of steps 2 and 3:
   ```rust
   //! The fold steps of the OpenSpec conformance corpus, run with the real `vibe`
   //! commands in a scratch project (PROP-082 CORPUS-FOLD-FILES). Without the
   //! variable `VIBE_RECORD_CORPUS` the test only reads the corpus; it starts no
   //! upstream tool.

   use std::fs;
   use std::path::{Path, PathBuf};
   use vibe_test_support::UserScratch;

   /// The project of every case: the coordinate `org.acme/auth` and the source
   /// row of PROP-082 section 1.
   const MANIFEST: &str = concat!(
       "[project]\n", "group = \"org.acme\"\n", "name = \"auth\"\n", "version = \"1.0.0\"\n", "\n",
       "[[project.sources]]\n", "directory = \"openspec\"\n", "media = \"text/markdown\"\n",
       "interpretation = \"dialect\"\n", "role = \"spec\"\n", "loading = \"scan\"\n",
       "dialect = \"openspec\"\n", "edition = \"2.2\"\n", "mount = \"openspec\"\n",
   );

   /// The directory of one case of the corpus.
   fn case_dir(case: &str) -> PathBuf {
       Path::new(env!("CARGO_MANIFEST_DIR"))
           .join("../vibe-dialect/tests/corpus/openspec/2.2")
           .join(case)
   }

   /// Every regular file below `dir` with its path relative to `dir` (separator
   /// `/`) and its bytes, sorted by path; empty when `dir` does not exist.
   fn files_below(dir: &Path) -> Vec<(String, Vec<u8>)> {
       fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, Vec<u8>)>) {
           for entry in fs::read_dir(dir).unwrap() {
               let path = entry.unwrap().path();
               if path.is_dir() {
                   walk(root, &path, out);
               } else {
                   let name = path
                       .strip_prefix(root)
                       .unwrap()
                       .components()
                       .map(|part| part.as_os_str().to_string_lossy().into_owned())
                       .collect::<Vec<_>>()
                       .join("/");
                   out.push((name, fs::read(&path).unwrap()));
               }
           }
       }
       let mut out = Vec::new();
       if dir.is_dir() {
           walk(dir, dir, &mut out);
       }
       out.sort_by(|a, b| a.0.cmp(&b.0));
       out
   }

   /// `text` with the date of every archive name written `0000-00-00`.
   fn undated(text: &str) -> String {
       let mut out = String::new();
       let mut rest = text;
       while let Some(at) = rest.find("archive/") {
           let (head, tail) = rest.split_at(at + "archive/".len());
           out.push_str(head);
           let dated = tail.get(..11).is_some_and(|date| {
               date.char_indices().all(|(index, c)| match index {
                   4 | 7 | 10 => c == '-',
                   _ => c.is_ascii_digit(),
               })
           });
           rest = if dated {
               out.push_str("0000-00-00-");
               &tail[11..]
           } else {
               tail
           };
       }
       out.push_str(rest);
       out
   }

   /// One case of the corpus copied into a scratch project.
   struct Run {
       case: &'static str,
       root: tempfile::TempDir,
   }

   /// What one step printed and wrote.
   struct Step {
       case: &'static str,
       n: usize,
       /// The printed document, dates written `0000-00-00`.
       printed: String,
       document: serde_json::Value,
       /// The declared directory after the step, dates written `0000-00-00`;
       /// `None` when the step wrote nothing.
       written: Option<Vec<(String, Vec<u8>)>>,
   }

   impl Run {
       fn new(case: &'static str) -> Self {
           let root = tempfile::tempdir().unwrap();
           fs::write(root.path().join("vibe.toml"), MANIFEST).unwrap();
           for (path, bytes) in files_below(&case_dir(case).join("input")) {
               let file = root.path().join("openspec").join(path);
               fs::create_dir_all(file.parent().unwrap()).unwrap();
               fs::write(file, bytes).unwrap();
           }
           Self { case, root }
       }

       /// Run step `n`: `args` are the words after `vibe` as the case fact writes them.
       fn step(&self, n: usize, args: &[&str], code: i32) -> Step {
           let declared = self.root.path().join("openspec");
           let before = files_below(&declared);
           let out = UserScratch::new()
               .vibe()
               .args(args)
               .arg("--path")
               .arg(self.root.path())
               .output()
               .unwrap();
           assert_eq!(
               out.status.code(),
               Some(code),
               "{} step {n}: exit code; stderr:\n{}",
               self.case,
               String::from_utf8_lossy(&out.stderr)
           );
           let printed = undated(&String::from_utf8(out.stdout).unwrap());
           let document = serde_json::from_str(&printed).unwrap();
           let after = files_below(&declared);
           let written = (after != before)
               .then(|| after.into_iter().map(|(path, bytes)| (undated(&path), bytes)).collect());
           Step { case: self.case, n, printed, document, written }
       }

       /// The digest of the live unit `address` as the queries read it now.
       fn live_digest(&self, address: &str) -> String {
           let selected = vibe_workspace::Workspace::discover_selected(self.root.path()).unwrap();
           let read = vibe_requirements::change::read_dialect_changes(&selected).unwrap();
           vibe_specdoc::unit_digest(read.documents.live_unit(address).unwrap())
       }
   }

   /// Write `bytes` to `path` unless a file is there already (the record run).
   fn record(path: &Path, bytes: &[u8]) {
       if !path.exists() {
           fs::create_dir_all(path.parent().unwrap()).unwrap();
           fs::write(path, bytes).unwrap();
       }
   }

   impl Step {
       /// Compare the step with `expected/step-<n>.json` and `expected/after-<n>/`.
       /// With `VIBE_RECORD_CORPUS` set it first writes each missing file that vibe
       /// writes: the step document, and a `closure.toml` or `vibe-change.toml` of
       /// the directory after the step. It never overwrites a file.
       fn matches_corpus(&self) {
           let (case, n) = (self.case, self.n);
           let expected = case_dir(case).join("expected");
           let file = expected.join(format!("step-{n}.json"));
           let after = expected.join(format!("after-{n}"));
           if std::env::var_os("VIBE_RECORD_CORPUS").is_some() {
               record(&file, self.printed.as_bytes());
               for (path, bytes) in self.written.iter().flatten() {
                   if path.ends_with("/closure.toml") || path.ends_with("/vibe-change.toml") {
                       record(&after.join(path), bytes);
                   }
               }
           }
           let Ok(want) = fs::read_to_string(&file) else {
               panic!("{} is missing; step {n} printed:\n{}", file.display(), self.printed);
           };
           let want: serde_json::Value = serde_json::from_str(&want).unwrap();
           assert_eq!(self.document, want, "{case} step {n}: another document than {}", file.display());
           let Some(written) = &self.written else {
               assert!(!after.exists(), "{case} step {n} wrote nothing, so {} must not exist", after.display());
               return;
           };
           let want = files_below(&after);
           if *written != want {
               let mut report = String::new();
               for (path, bytes) in written {
                   if !want.contains(&(path.clone(), bytes.clone())) {
                       report.push_str(&format!("--- {path} as written:\n{}\n", String::from_utf8_lossy(bytes)));
                   }
               }
               for (path, _) in &want {
                   if !written.iter().any(|(other, _)| other == path) {
                       report.push_str(&format!("--- {path} was not written\n"));
                   }
               }
               panic!("{case} step {n}: the declared directory differs from {}:\n{report}", after.display());
           }
       }
   }

   const IDLE: &str = "spec://org.acme/auth/openspec/session#Idle_timeout";
   ```
2. Tests `scenario_loss` (`#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#CASE-SCENARIO-LOSS")]`) and `lost_update` (`#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#CASE-LOST-UPDATE")]`), each starting with `let run = Run::new("<case>");` and checking each step in order, its assertions first and `step.matches_corpus()` last:
   - `scenario-loss` step 1, `run.step(1, &["change", "apply", "drop-scenario", "--plan-only", "--json"], 1)`: `document["protocol"] == "vibe-fold-plan/1"`, `["operations"][0]["id"] == "op-replace-617b4267f15a"`, `["operations"][0]["outcome"] == "refused"`, `["operations"][0]["code"] == "child-unaccounted"`, `["would_drop"][0]["missing"] == serde_json::json!(["Active session is kept"])`, `written.is_none()`. Step 2, `run.step(2, &["change", "apply", "drop-scenario", "--json"], 1)`: `["protocol"] == "vibe-fold-result/1"`, `["outcome"] == "refused"`, `["files"] == serde_json::json!([])`, `["operations"][0]["code"] == "child-unaccounted"`, `written.is_none()`, and `openspec/changes/drop-scenario` of the scratch root is a directory.
   - `lost-update` step 1, `run.step(1, &["change", "apply", "ten-minutes", "--json"], 0)`: `["outcome"] == "applied"`, `["operations"][0]["outcome"] == "applied"`, `["files"] == serde_json::json!(["openspec/changes/archive/0000-00-00-ten-minutes/closure.toml", "openspec/specs/session/spec.md"])`, `written.is_some()`; then `let current = run.live_digest(IDLE);` and `["operations"][0]["result"] == current`. Step 2, `run.step(2, &["change", "apply", "twenty-minutes", "--plan-only", "--json"], 1)`: `["operations"][0]["outcome"] == "refused"`, `["operations"][0]["code"] == "stale-base"`, `["operations"][0]["base"] == "sha256:13d845d8bf87fbc68519eb04ec1710d4bf271be98b9fe56754249e9a7d814db5"` (the pin of the input), `["operations"][0]["current"] == current`, `written.is_none()`.
3. Tests `validate_green_not_applicable` (`#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#CASE-VALIDATE-GREEN-NOT-APPLICABLE")]`) and `rename_and_modify_in_one_change` (`#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#CASE-RENAME-AND-MODIFY-IN-ONE-CHANGE")]`), in the same form:
   - `validate-green-not-applicable` step 1, `run.step(1, &["change", "apply", "tune-remember-me", "--plan-only", "--json"], 1)`: `["operations"][0]["code"] == "unpinned-base"`, `written.is_none()`. Step 2, `run.step(2, &["change", "apply", "tune-remember-me", "--plan-only", "--allow-unpinned", "--json"], 1)`: `["operations"][0]["code"] == "target-missing"`, `written.is_none()`.
   - `rename-and-modify-in-one-change` step 1, `run.step(1, &["change", "apply", "rename-and-shorten", "--allow-unpinned", "--json"], 1)`: `["protocol"] == "vibe-fold-result/1"`, `["outcome"] == "refused"`, `["operations"] == serde_json::json!([])`, `["files"] == serde_json::json!([])`, `["diagnostics"][0]["severity"] == "error"`, `["diagnostics"][0]["code"] == "conflicting-operations"`, `written.is_none()`.
4. Create `lost-update/expected/after-1/` with the files of the decision above: the capability spec with the given bytes and the six byte copies; leave `closure.toml` and the `step-<n>.json` files to the record run.
5. Run the record run once, `VIBE_RECORD_CORPUS=1 cargo test -p vibe-cli --test openspec_corpus_fold` (it writes the seven step documents and the one `closure.toml`); read each written file against the assertions of its step. Then run the check (4 passed); then `cargo test -p vibe-dialect --test openspec_corpus` (the lowering of the corpus is unchanged), `cargo fmt -p vibe-cli` and `cargo clippy -p vibe-cli --all-targets -- -D warnings`.
6. In `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml` replace `<CASE-LOST-UPDATE fact="true" status="spec/done">`, `<CASE-VALIDATE-GREEN-NOT-APPLICABLE fact="true" status="spec/done">` and `<CASE-RENAME-AND-MODIFY-IN-ONE-CHANGE fact="true" status="spec/done">` with the same text ending in `status="impl/done">`. Change no other byte. Commit the Write list together.

**Not in this entry.** The cases `rename-then-modify` and `new-capability` (POLY-WRITEBACK-TRIALS-2), `upstream/` and any comparison with it (POLY-OPENSPEC-CORPUS-3, POLY-WRITEBACK-TRIALS-4), changing an `input/` or `expected/lowered/` file, and a test that writes into the corpus without `VIBE_RECORD_CORPUS` or writes any file other than a missing step document, `closure.toml` or `vibe-change.toml`.

Entries that write `crates/vibe-cli/tests/openspec_corpus_fold.rs`, `crates/vibe-dialect/tests/corpus/openspec/2.2/**` or `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml` run one after another.
