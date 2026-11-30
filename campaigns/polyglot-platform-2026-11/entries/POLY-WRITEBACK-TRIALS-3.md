# POLY-WRITEBACK-TRIALS-3

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `crates/vibe-cli/tests/trial_fold.rs` holds acceptance trials 5 and 6 of the campaign: in a project without any dialect file a native change is checked, pinned, folded and closed through the same `vibe change` commands that now also read dialect sources; and two changes from one base give `stale-base` and a replacement that drops a scenario gives `child-unaccounted`, both for a native change and for an OpenSpec change, with nothing written.

**Write.** `crates/vibe-cli/tests/trial_fold.rs` (new)

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test trial_fold`

**Depends on.** POLY-WRITEBACK-APPLY-9, POLY-OPENSPEC-CORPUS

**Read first.**
- `crates/vibe-cli/tests/overlay_support/mod.rs` (POLY-OVERLAY-PINS-3): `ID`, `ADDR`, `SESSION`, `REPLACE_15`, `Overlay::{new, change_dir, session_path, read, vibe, digest, snapshot}`.
- `crates/vibe-cli/tests/cli_change_apply.rs` (POLY-OVERLAY-APPLY-2): `replace_delta`, `session_digest`, and the lost-update and dropped-scenario fixtures of its tests 4 and 5, to copy.
- `crates/vibe-cli/tests/openspec_corpus_fold.rs` (POLY-WRITEBACK-TRIALS-1): `MANIFEST`, `case_dir`, `files_below`, to copy.
- `crates/vibe-dialect/tests/corpus/openspec/2.2/lost-update/input/` and `scenario-loss/input/` (POLY-OPENSPEC-CORPUS-1): the OpenSpec fixtures of trial 6.
- `campaigns/polyglot-platform-2026-11/DESIGN.md` section 16 (rows 5 and 6).

**Spec.** The trials verify facts that other entries make impl/done: `spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-COMMAND`, `#EXAMPLE-LOST-UPDATE`, `#EXAMPLE-DROPPED-CHILD`, `#CLOSURE-RECORD` (under `spec://org.vibevm.core/vibevm/common/PROP-080`), and `spec://org.vibevm.core/vibevm/common/PROP-082#CASE-LOST-UPDATE`, `#CASE-SCENARIO-LOSS`. No status changes in this entry.

**Decisions already made.**
- The check before and after the work: no test target `trial_fold` exists today, so cargo fails and the wrapper exits non-zero. After the work two tests run and pass.
- Trial 5 matters because `pin`, `apply` and `close` now read the dialect sources first and name a change through `resolve` (POLY-WRITEBACK-PINS-3, -APPLY-6, -APPLY-9): a project without a dialect row must behave exactly as before. The fixture is `overlay_support::Overlay`, whose `vibe.toml` has no source row.
- Trial 6 runs each refusal on its own fixture: the native ones are those of POLY-OVERLAY-APPLY-2, the OpenSpec ones are the `input/` of the corpus cases `lost-update` and `scenario-loss`, copied into a scratch project as `openspec/` beside `vibe.toml` = `MANIFEST`. OpenSpec changes are named `openspec:<name>` here (the corpus test of POLY-WRITEBACK-TRIALS-1 runs the bare names of the case facts).
- Gates: the file starts with `//! Acceptance trials 5 and 6 of POLYGLOT-PLATFORM (DESIGN section 16): native changes in a project without dialect files, and stale-base and child-unaccounted in native and in OpenSpec.`, declares `mod overlay_support;` and `use overlay_support::*;`, uses `unwrap` (tests may), stays under 600 lines (about 170), and every helper is used. `cargo fmt -p vibe-cli`, `cargo clippy -p vibe-cli --all-targets -- -D warnings`.

**Tests and steps.**
1. Create `crates/vibe-cli/tests/trial_fold.rs` with the first line and module lines above, `use std::fs;`, `use std::path::{Path, PathBuf};`, `use vibe_test_support::UserScratch;`, the helpers `replace_delta` and `session_digest` copied from `cli_change_apply.rs`, `MANIFEST`, `case_dir` and `files_below` copied from `openspec_corpus_fold.rs`, and:
   ```rust
   /// The unpinned replacement of `IDLE-TIMEOUT` by `REPLACE_15`.
   const UNPINNED: &str = "schema = 1\n\n[[operation]]\nid = \"op-1\"\nclass = \"replace\"\ntarget = \"spec://org.fixture/alpha/common/SESSION#IDLE-TIMEOUT\"\npayload = \"payload/op-1.xml\"\n";
   /// The scenario `ACTIVE-SESSION-IS-KEPT` as `REPLACE_15` writes it.
   const ACTIVE: &str = "    <ACTIVE-SESSION-IS-KEPT title=\"Active session is kept\" kind=\"scenario\" key=\"Active session is kept\">\n      <p>WHEN a request arrives within 15 minutes THEN the session stays open.</p>\n    </ACTIVE-SESSION-IS-KEPT>\n";

   /// A scratch project holding the `input/` of an OpenSpec corpus case as `openspec/`.
   fn openspec_project(case: &str) -> tempfile::TempDir {
       let root = tempfile::tempdir().unwrap();
       fs::write(root.path().join("vibe.toml"), MANIFEST).unwrap();
       for (path, bytes) in files_below(&case_dir(case).join("input")) {
           let file = root.path().join("openspec").join(path);
           fs::create_dir_all(file.parent().unwrap()).unwrap();
           fs::write(file, bytes).unwrap();
       }
       root
   }

   fn vibe_at(root: &Path, args: &[&str]) -> std::process::Output {
       UserScratch::new().vibe().args(args).arg("--path").arg(root).output().unwrap()
   }

   fn json(output: &std::process::Output) -> serde_json::Value {
       serde_json::from_slice(&output.stdout).unwrap()
   }
   ```
2. Test `trial_5_a_project_without_dialect_files_pins_folds_and_closes` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#CLOSURE-RECORD")]`: `let o = Overlay::new(UNPINNED, &[("op-1.xml", REPLACE_15)]);`; `o.read(&o.root.path().join("vibe.toml"))` does not contain `interpretation`; `o.vibe(&["--json", "change", "list"])` exits 0 and its `["changes"][0]["id"] == ID` with no `mount` member (`.get("mount").is_none()`); `o.vibe(&["--json", "change", "check", ID])` exits 0; `let digest = o.digest("IDLE-TIMEOUT");` then `o.vibe(&["change", "pin", ID])` exits 0 and `o.read(&o.change_dir().join("delta.toml"))` contains `format!("base = \"{digest}\"")`; `o.vibe(&["--json", "change", "apply", ID])` exits 0 with `["outcome"] == "applied"` and `o.read(&o.session_path()) == SESSION.replace("30 minutes", "15 minutes")`; `o.vibe(&["--json", "change", "close", ID])` exits 0 with `["outcome"] == "closed"` and `["path"] == format!("vibevm/vibespecs/changes/{ID}/closure.toml")`, and that file exists below `o.root`.
3. Test `trial_6_stale_base_and_child_unaccounted_in_native_and_openspec` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#EXAMPLE-LOST-UPDATE")]`, four parts, each ending with an unchanged `snapshot` of its project taken before the refused command:
   - Native lost update: `let d1 = session_digest("IDLE-TIMEOUT"); let o = Overlay::new(&replace_delta(&d1), &[("op-1.xml", &REPLACE_15.replace("15 minutes", "20 minutes"))]);`, then `fs::write(o.session_path(), SESSION.replace("30 minutes", "15 minutes")).unwrap();` (another change was folded first); `o.vibe(&["--json", "change", "apply", ID])` exits 1 with `["operations"][0]["code"] == "stale-base"` and `["files"] == serde_json::json!([])`.
   - Native dropped scenario: `let o = Overlay::new(&replace_delta(&session_digest("IDLE-TIMEOUT")), &[("op-1.xml", &REPLACE_15.replace(ACTIVE, ""))]);`; `o.vibe(&["--json", "change", "apply", ID])` exits 1 with `["operations"][0]["code"] == "child-unaccounted"`.
   - OpenSpec lost update: `let root = openspec_project("lost-update");`; `vibe_at(root.path(), &["--json", "change", "apply", "openspec:ten-minutes"])` exits 0 with `["outcome"] == "applied"`; then `vibe_at(root.path(), &["--json", "change", "apply", "openspec:twenty-minutes"])` exits 1 with `["operations"][0]["code"] == "stale-base"` and `["files"] == serde_json::json!([])`, and `openspec/changes/twenty-minutes` still exists.
   - OpenSpec dropped scenario: `let root = openspec_project("scenario-loss");`; `vibe_at(root.path(), &["--json", "change", "apply", "openspec:drop-scenario"])` exits 1 with `["operations"][0]["code"] == "child-unaccounted"`.
   For the two OpenSpec parts the snapshot is `files_below(&root.path().join("openspec"))`; for the native parts `o.snapshot()`.
4. Run the check (2 passed).
5. Run `cargo fmt -p vibe-cli` and `cargo clippy -p vibe-cli --all-targets -- -D warnings`.
6. Commit the Write list.

**Not in this entry.** Trials 3 and 4 (POLY-WRITEBACK-TRIALS-4 and -2), the corpus step files (POLY-WRITEBACK-TRIALS-1, -2), any production code and any status change.

Entries that write `crates/vibe-cli/tests/trial_fold.rs` run one after another.
