//! Acceptance trials 5 and 6 of POLYGLOT-PLATFORM (DESIGN section 16): native changes in a project without dialect files, and stale-base and child-unaccounted in native and in OpenSpec.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-COMMAND");
mod overlay_support;
use overlay_support::*;
use std::fs;
use std::path::{Path, PathBuf};
use vibe_test_support::UserScratch;

fn replace_delta(base: &str) -> String {
    format!(
        "schema = 1\n\n[[operation]]\nid = \"op-1\"\nclass = \"replace\"\ntarget = \"{ADDR}#IDLE-TIMEOUT\"\nbase = \"{base}\"\npayload = \"payload/op-1.xml\"\n"
    )
}

fn session_digest(id: &str) -> String {
    let doc = vibe_specdoc::from_xml(SESSION).unwrap();
    let mut pending: Vec<_> = doc.sections.iter().collect();
    while let Some(section) = pending.pop() {
        if section.id.as_deref() == Some(id) {
            return vibe_specdoc::unit_digest(section);
        }
        pending.extend(&section.sections);
    }
    panic!("missing fixture section {id}");
}

/// The project of every case: the coordinate `org.acme/auth` and the source
/// row of PROP-082 section 1.
const MANIFEST: &str = concat!(
    "[project]\n",
    "group = \"org.acme\"\n",
    "name = \"auth\"\n",
    "version = \"1.0.0\"\n",
    "\n",
    "[[project.sources]]\n",
    "directory = \"openspec\"\n",
    "media = \"text/markdown\"\n",
    "interpretation = \"dialect\"\n",
    "role = \"spec\"\n",
    "loading = \"scan\"\n",
    "dialect = \"openspec\"\n",
    "edition = \"2.2\"\n",
    "mount = \"openspec\"\n",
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
    UserScratch::new()
        .vibe()
        .args(args)
        .arg("--path")
        .arg(root)
        .output()
        .unwrap()
}

fn json(output: &std::process::Output) -> serde_json::Value {
    serde_json::from_slice(&output.stdout).unwrap()
}

fn assert_exit(output: &std::process::Output, code: i32) {
    assert_eq!(
        output.status.code(),
        Some(code),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn assert_refusal(output: &std::process::Output, code: &str) {
    assert_exit(output, 1);
    let report = json(output);
    assert_eq!(report["operations"][0]["code"], code);
    assert_eq!(report["files"], serde_json::json!([]));
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#CLOSURE-RECORD")]
fn trial_5_a_project_without_dialect_files_pins_folds_and_closes() {
    let o = Overlay::new(UNPINNED, &[("op-1.xml", REPLACE_15)]);
    assert!(
        !o.read(&o.root.path().join("vibe.toml"))
            .contains("interpretation")
    );
    let list = o.vibe(&["--json", "change", "list"]);
    assert_exit(&list, 0);
    let list = json(&list);
    assert_eq!(list["changes"][0]["id"], ID);
    assert!(list["changes"][0].get("mount").is_none());
    assert_exit(&o.vibe(&["--json", "change", "check", ID]), 0);
    let digest = o.digest("IDLE-TIMEOUT");
    assert_exit(&o.vibe(&["change", "pin", ID]), 0);
    assert!(
        o.read(&o.change_dir().join("delta.toml"))
            .contains(&format!("base = \"{digest}\""))
    );
    let applied = o.vibe(&["--json", "change", "apply", ID]);
    assert_exit(&applied, 0);
    assert_eq!(json(&applied)["outcome"], "applied");
    assert_eq!(
        o.read(&o.session_path()),
        SESSION.replace("30 minutes", "15 minutes")
    );
    let closed = o.vibe(&["--json", "change", "close", ID]);
    assert_exit(&closed, 0);
    let closed = json(&closed);
    let path = format!("vibevm/vibespecs/changes/{ID}/closure.toml");
    assert_eq!(closed["outcome"], "closed");
    assert_eq!(closed["path"], path);
    assert!(o.root.path().join(path).is_file());
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#EXAMPLE-LOST-UPDATE")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#EXAMPLE-DROPPED-CHILD")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#CASE-LOST-UPDATE")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#CASE-SCENARIO-LOSS")]
fn trial_6_stale_base_and_child_unaccounted_in_native_and_openspec() {
    let delta = replace_delta(&session_digest("IDLE-TIMEOUT"));
    let native_apply = ["--json", "change", "apply", ID];
    let o = Overlay::new(
        &delta,
        &[("op-1.xml", &REPLACE_15.replace("15 minutes", "20 minutes"))],
    );
    fs::write(
        o.session_path(),
        SESSION.replace("30 minutes", "15 minutes"),
    )
    .unwrap();
    let before = o.snapshot();
    assert_refusal(&o.vibe(&native_apply), "stale-base");
    assert_eq!(o.snapshot(), before);

    let o = Overlay::new(&delta, &[("op-1.xml", &REPLACE_15.replace(ACTIVE, ""))]);
    let before = o.snapshot();
    assert_refusal(&o.vibe(&native_apply), "child-unaccounted");
    assert_eq!(o.snapshot(), before);

    let root = openspec_project("lost-update");
    let source = root.path().join("openspec");
    let applied = vibe_at(
        root.path(),
        &["--json", "change", "apply", "openspec:ten-minutes"],
    );
    assert_exit(&applied, 0);
    assert_eq!(json(&applied)["outcome"], "applied");
    let before = files_below(&source);
    assert_refusal(
        &vibe_at(
            root.path(),
            &["--json", "change", "apply", "openspec:twenty-minutes"],
        ),
        "stale-base",
    );
    assert!(source.join("changes/twenty-minutes").is_dir());
    assert_eq!(files_below(&source), before);

    let root = openspec_project("scenario-loss");
    let source = root.path().join("openspec");
    let before = files_below(&source);
    assert_refusal(
        &vibe_at(
            root.path(),
            &["--json", "change", "apply", "openspec:drop-scenario"],
        ),
        "child-unaccounted",
    );
    assert_eq!(files_below(&source), before);
}
