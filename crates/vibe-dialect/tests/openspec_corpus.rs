//! The conformance corpus of the edition openspec/2.2: the lowering of every
//! case (PROP-081 CORPUS-TESTS, PROP-082 CONFORMANCE-CASES). The test reads
//! committed files only; it never downloads or starts an upstream tool.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#CONFORMANCE-CASES");

use std::path::{Path, PathBuf};

use vibe_dialect::{SourceFile, SourceTree, recipe, render_tree};

/// The directory of one case.
fn case_dir(case: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/corpus/openspec/2.2")
        .join(case)
}

/// Every regular file below `dir`: its path relative to `dir` with `/` as
/// separator, and its bytes; sorted by path in byte order.
fn files_below(dir: &Path) -> Vec<(String, Vec<u8>)> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, Vec<u8>)>) {
        for entry in std::fs::read_dir(dir).unwrap() {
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
                out.push((name, std::fs::read(&path).unwrap()));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// Lower `input/` and compare with `expected/` (PROP-081 CORPUS-TESTS).
fn check_case(case: &str) {
    let dir = case_dir(case);
    let tree = SourceTree {
        files: files_below(&dir.join("input"))
            .into_iter()
            .map(|(path, bytes)| SourceFile { path, bytes })
            .collect(),
    };
    let recipe = recipe("openspec", "2.2").unwrap();
    let lowered = recipe.lower(&tree);
    let rendered: Vec<(String, Vec<u8>)> = render_tree(recipe.id(), "input", &tree, &lowered)
        .into_iter()
        .map(|file| (file.path, file.bytes))
        .collect();
    let expected = files_below(&dir.join("expected/lowered"));
    let paths = |files: &[(String, Vec<u8>)]| files.iter().map(|f| f.0.clone()).collect::<Vec<_>>();
    assert_eq!(
        paths(&rendered),
        paths(&expected),
        "{case}: other files in the lowered tree"
    );
    for ((path, got), (_, want)) in rendered.iter().zip(&expected) {
        assert_eq!(
            String::from_utf8_lossy(got),
            String::from_utf8_lossy(want),
            "{case}: {path} differs"
        );
        assert_eq!(got, want, "{case}: {path} differs in bytes");
    }
    let diagnostics = serde_json::to_value(&lowered.diagnostics).unwrap();
    let want: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dir.join("expected/diagnostics.json")).unwrap())
            .unwrap();
    assert_eq!(diagnostics, want, "{case}: other diagnostics");
    for document in &lowered.documents {
        let again = vibe_specdoc::from_xml(&vibe_specdoc::to_xml(&document.doc)).unwrap();
        assert_eq!(
            again, document.doc,
            "{case}: {} does not read back",
            document.path
        );
    }
}

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-082#CASE-SCENARIO-LOSS")]
fn scenario_loss() {
    check_case("scenario-loss");
}

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-082#CASE-LOST-UPDATE")]
fn lost_update() {
    check_case("lost-update");
}

#[test]
#[specmark::verifies(
    "spec://org.vibevm.core/vibevm/common/PROP-082#CASE-VALIDATE-GREEN-NOT-APPLICABLE"
)]
fn validate_green_not_applicable() {
    check_case("validate-green-not-applicable");
}

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-082#CASE-NEW-CAPABILITY")]
fn new_capability() {
    check_case("new-capability");
}

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-082#CASE-RENAME-THEN-MODIFY")]
fn rename_then_modify() {
    check_case("rename-then-modify");
}

#[test]
#[specmark::verifies(
    "spec://org.vibevm.core/vibevm/common/PROP-082#CASE-RENAME-AND-MODIFY-IN-ONE-CHANGE"
)]
fn rename_and_modify_in_one_change() {
    check_case("rename-and-modify-in-one-change");
}

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-082#CASE-NON-REQUIREMENT-HEADING")]
fn non_requirement_heading() {
    check_case("non-requirement-heading");
}
