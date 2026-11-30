# POLY-OVERLAY-PLAN-6

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `plan_fold` refuses with `unsupported-target-format` and a diagnostic naming the dialect source, before it marks anything already applied or gates freshness, every operation of a native change whose `target` or `parent` address has as first document-path segment the mount of a dialect row of the selected node, whether or not the mirror file exists, while the operations of the same change on native documents still pass.

**Write.** `crates/vibe-requirements/src/change/model/documents.rs`, `crates/vibe-requirements/src/change/fold/plan.rs`, `crates/vibe-requirements/src/change/fold_mount_cases.rs`, `crates/vibe-requirements/src/change/mod.rs`, `vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-requirements --lib change::fold_mount_cases`

**Depends on.** POLY-OVERLAY-PLAN-1, POLY-DIALECT-ROW

**Read first.**
- `crates/vibe-requirements/src/change/model/documents.rs` (from POLY-OVERLAY-MODEL-2: `DocumentSet { documents }`, `read_documents` and its held `Project::read_source_bytes` reads, `split_address`, `ModelError::Document { path, reason }`)
- `crates/vibe-requirements/src/change/fold/plan.rs` (from POLY-OVERLAY-PLAN-1, grown by PLAN-2..4: step 5, `wording`, the `vibe_dialect` import line, how a refusal sets its outcome, its code and its diagnostic)
- `crates/vibe-requirements/src/change/documents_cases.rs` (from POLY-OVERLAY-MODEL-2: `project(delta: &str, payloads: &[(&str, &str)], session: &str) -> tempfile::TempDir`, `load`, `SESSION`) and `crates/vibe-requirements/src/change/freshness_cases.rs` (from POLY-OVERLAY-PINS-1: `ADD_LOGOUT`)
- `crates/vibe-core/src/manifest/source_descriptor/mod.rs` (`SourceDescriptor::selector()` and `SourceSelector::path()`; `SourceDescriptor::dialect(&self) -> Option<&DialectSource>` and `pub struct DialectSource { pub dialect: String, pub edition: String, pub mount: String }`, re-exported from `vibe_core::manifest`, exist once capability POLY-DIALECT-ROW is done) and `crates/vibe-core/src/manifest/project.rs` (`ProjectSection::sources: Option<Vec<SourceDescriptor>>`; `PackageMeta` has the same field for a package)
- `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml` (facts DIALECT-SOURCE-ROW and MOUNT-IS-NOT-A-SOURCE: the lowered tree of a dialect row is `<specs root>/<mount>/`, so the document path of every address in it starts with `<mount>/`)
- `vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml` (facts FOLD-NATIVE-CHANGE-TARGETS-NATIVE-DOCUMENTS, FOLD-TARGET-STATE, FOLD-STEPS)

**Spec.** spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-NATIVE-CHANGE-TARGETS-NATIVE-DOCUMENTS (planner decision 2026-11-30: a native change may only target native documents). Status: FOLD-NATIVE-CHANGE-TARGETS-NATIVE-DOCUMENTS becomes impl/done in this entry.

**Decisions already made.**
- `DocumentSet` gains one field after `documents`: `pub mounts: Vec<(String, String)>`, the `(mount, directory)` of every dialect row of the selected node in manifest order, where `directory` is the row's declared directory as written (for example `openspec`, or `.`). Every struct literal of `DocumentSet` gets the field: `grep -rn "DocumentSet {" crates/vibe-requirements` lists them; the literal in `read_documents` fills it as below and any other literal gets `mounts: Vec::new()`. The derives of `DocumentSet` stay (`Default` gives an empty list).
- `read_documents` fills `mounts` before it reads any document: it reads the selected node's `vibe.toml` with the same held read it uses for documents (`read_source_bytes("vibe.toml")`), parses it with `vibe_core::manifest::Manifest::parse_str`, takes the rows of `manifest.project.as_ref().and_then(|p| p.sources.as_deref())`, or, when the node has no `[project]`, of `manifest.package.as_ref().and_then(|p| p.sources.as_deref())` (no rows: an empty list), and keeps each row whose `dialect()` is `Some(d)` as `(d.mount.clone(), row.selector().path().to_string())`. A manifest that cannot be read, is not UTF-8 or does not parse gives `ModelError::Document { path: "vibe.toml".into(), reason: "the selected node manifest cannot be read" }` (it parsed when the change was read, so this is never expected, and it is never silent).
- Where the check runs (PROP-080 FOLD-NATIVE-CHANGE-TARGETS-NATIVE-DOCUMENTS, as amended by the planner): in `plan_fold`, directly after the step 3 slot (conflicts, filled by POLY-OVERLAY-PLAN-2) and before step 4, so before an operation is marked already applied, before its freshness is gated and before any target-state check. For an operation still open, take the document path of its `target` and, when it has one, of its `parent` (`split_address`). When the first segment of one of them (the text before the first `/`, or the whole path when it has none) equals the mount `m` of a row `(m, directory)` of `docs.mounts` (the first such row in manifest order), the operation is `Refused` with `UNSUPPORTED_TARGET_FORMAT` and is not evaluated further.
- The decision comes from the address and `docs.mounts` alone: whether `docs` holds that document (whether the mirror file exists on disk) does not matter, so a missing mirror never makes such an operation `already-applied` or `target-missing`. A conflicting operation keeps `conflicting-operations` (step 3 runs first); an unpinned one gets `unsupported-target-format`, also without `--allow-unpinned`.
- Its diagnostic: `severity: Severity::Error`, `code: UNSUPPORTED_TARGET_FORMAT`, `file: docs.get(<document of target>).map(|d| d.path.clone())` (`None` when the mirror file is absent), no lines, `address: Some(target)`, `fix: Some("change these units through a change of that dialect".into())`, and the message built with `format!` at the refusal site, with `{m}` and `{directory}` replaced:
```
the operation names the lowered tree `{m}` of the dialect source `{directory}`; a native change cannot change it
```
- `UNSUPPORTED_TARGET_FORMAT` is added to the line `use vibe_dialect::diagnostic::{..};` of `plan.rs`. No code is written as a string literal in production code.
- No `unwrap`/`expect` in production code. `plan.rs` and `documents.rs` stay under 600 lines (`wc -l` before and after). clippy `-D warnings`.

**Tests and steps.**
1. Add the `mounts` field and its filling to `documents.rs`; add the check to `plan.rs` between the step 3 slot and step 4.
2. In `change/mod.rs` add `#[cfg(test)]` and `mod fold_mount_cases;`. Create `fold_mount_cases.rs` with `use super::*;`, `use super::documents_cases::{SESSION, load, project};`, `use super::freshness_cases::ADD_LOGOUT;`, `use vibe_dialect::Severity;`, and two constants with exactly these bytes (final newline included). `MANIFEST`:
```
[project]
group='org.fixture'
name='alpha'
version='1.0.0'

[[project.sources]]
directory = "openspec"
media = "text/markdown"
interpretation = "dialect"
role = "spec"
loading = "scan"
dialect = "openspec"
edition = "2.2"
mount = "os"
```
   `DELTA`:
```
schema = 1

[[operation]]
id = "op-1"
class = "remove"
target = "spec://org.fixture/alpha/os/session#LEGACY-GRACE"

[[operation]]
id = "op-2"
class = "add"
target = "spec://org.fixture/alpha/os/session#REMEMBER-ME"
parent = "spec://org.fixture/alpha/os/session#REQUIREMENTS"
payload = "payload/op-2.xml"

[[operation]]
id = "op-3"
class = "remove"
target = "spec://org.fixture/alpha/common/SESSION#LOGOUT"
```
   A helper `fn fixture(with_dialect_row: bool, with_mirror: bool) -> tempfile::TempDir`: `let root = project(DELTA, &[("op-2.xml", &ADD_LOGOUT.replace("LOGOUT", "REMEMBER-ME").replace("Logout", "Remember me"))], SESSION);`, then, when `with_mirror`, write `SESSION` into `<root>/vibevm/vibespecs/os/session.xml`, and, when `with_dialect_row`, write `MANIFEST` into `<root>/vibe.toml` and create the empty directory `<root>/openspec`. Return `root`.
3. Test `operations_on_a_lowered_tree_are_refused` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-NATIVE-CHANGE-TARGETS-NATIVE-DOCUMENTS")]`: `fixture(true, true)`, `let (model, docs) = load(&root);`. `docs.mounts == vec![("os".to_string(), "openspec".to_string())]`. With `let plan = plan_fold(&model, &docs, true).plan;` (rows in fold order `op-1`, `op-3`, `op-2`; find them by `id`): `op-1` and `op-2` are `(Refused, Some("unsupported-target-format"))`, `op-3` is `(Apply, None)`, `plan.refused()`, and `plan.diagnostics` has exactly two elements, in fold order the one of `op-1` then the one of `op-2`, each with `severity == Severity::Error`, `code == "unsupported-target-format"`, `file == Some("vibevm/vibespecs/os/session.xml".into())`, `address` the operation's target and `message` exactly `` the operation names the lowered tree `os` of the dialect source `openspec`; a native change cannot change it ``. With `plan_fold(&model, &docs, false)` the `op-1` and `op-2` rows are still `(Refused, Some("unsupported-target-format"))` (the check runs before the freshness gate) and `op-3` is `(Refused, Some("unpinned-base"))`.
4. Test `a_missing_mirror_file_is_still_a_lowered_document` (same edge): `fixture(true, false)`, `load`; `docs.get("os/session").is_none()`; with `plan_fold(&model, &docs, true).plan`: `op-1` (a `remove` whose target section does not exist, which step 4 alone would mark already applied) and `op-2` (an `add` whose parent does not exist, which step 5 alone would refuse with `target-missing`) are both `(Refused, Some("unsupported-target-format"))`, their two diagnostics have `file == None` and the message of test 3, and `op-3` is `(Apply, None)`.
5. Test `the_same_documents_are_native_without_a_dialect_row` (same edge): `fixture(false, true)`, `load`; `docs.mounts.is_empty()`, and with `plan_fold(&model, &docs, true).plan` the rows `op-1`, `op-2` and `op-3` are all `(Apply, None)`. Then in `PROP-080-overlay-operations-and-fold.xml` replace `<FOLD-NATIVE-CHANGE-TARGETS-NATIVE-DOCUMENTS fact="true" status="spec/done">` with `<FOLD-NATIVE-CHANGE-TARGETS-NATIVE-DOCUMENTS fact="true" status="impl/done">`.
6. Run the check, then `cargo test -p vibe-requirements --lib change::` (the other change test modules stay green: their fixtures have no dialect row, so `mounts` is empty), `cargo fmt -p vibe-requirements` and `cargo clippy -p vibe-requirements --all-targets -- -D warnings`.

**Not in this entry.** Folding a change of a dialect through its patch backend (POLY-WRITEBACK), lowering or mirroring the dialect source (POLY-DIALECT), checking that a mount directory holds `LOWERED.toml`, and any refusal in `vibe change pin` or `vibe change check` (they report states and refuse nothing).

Entries that write `crates/vibe-requirements/src/change/mod.rs`, `crates/vibe-requirements/src/change/model/documents.rs`, `fold/plan.rs` or `PROP-080-overlay-operations-and-fold.xml` run one after another.
