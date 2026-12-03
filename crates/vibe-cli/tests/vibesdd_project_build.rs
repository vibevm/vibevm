specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-SKILL-BUILD");

#[path = "vibesdd_package/projection.rs"]
mod projection;
#[path = "vibesdd_package/support.rs"]
mod support;

use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};
use vibe_test_support::UserScratch;

const ID: &str = "chg-11111111111111111111111111111111";
const FIRST: &str = "spec://org.fixture/demo/principles#FIRST";
const EVIDENCE: &str = "observations.json";
const TEST: &str = "cargo test -p receipts --lib tests::cap -- --exact";

fn projected(text: &str, command: &str) -> Vec<String> {
    let mut spans = text.split('`').skip(1).step_by(2);
    let line = spans.find(|s| *s == command).unwrap();
    let bound = line
        .replace(" ID", &format!(" {ID}"))
        .replace(" PATH", &format!(" {EVIDENCE}"));
    vibe_doc::examples::command::parse(&bound).unwrap().args
}

fn ordered(mut text: &str, parts: &[&str]) {
    for part in parts {
        text = text
            .split_once(part)
            .unwrap_or_else(|| panic!("missing or out of order: {part}"))
            .1;
    }
}

fn prepare(root: &Path, user: &UserScratch) {
    let run = |args: &[&str]| {
        user.vibe().current_dir(root).args(args).assert().success();
    };
    run(&["change", "new", "--title", "Cap receipts", "--id", ID]);
    let change = root.join("vibevm/vibespecs/changes").join(ID);
    fs::write(change.join("intent.md"), "Limit receipts to three.\n").unwrap();
    fs::write(change.join("acceptance.md"), "Reject attempt four.\n").unwrap();
    let body = ["--body", "Issue at most three receipts.", "--pin"];
    let pin = ["change", "op", "retext", "--change", ID, "--target", FIRST];
    run(&[pin.as_slice(), body.as_slice()].concat());
    fs::write(root.join("specmap.toml"), "namespace='org.fixture/demo'\nscan_roots=['crates/receipts']\nspec_roots=[]\nroot_spec_docs=['vibevm/vibespecs/principles.xml']\n").unwrap();
    user.vibe()
        .current_dir(root)
        .args(["--offline", "install", "--assume-yes", "--registry"])
        .arg(support::registry())
        .assert()
        .success();
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let host: toml::Value = toml::from_str(include_str!("../../../Cargo.toml")).unwrap();
    let mut dep = host["workspace"]["dependencies"]["specmark"].clone();
    let macros = workspace.join(dep["path"].as_str().unwrap());
    dep["path"] = macros.to_str().unwrap().into();
    let lib = root.join("crates/receipts");
    fs::create_dir_all(lib.join("src")).unwrap();
    fs::write(
        root.join("Cargo.toml"),
        "[workspace]\nmembers=['crates/receipts']\nresolver='2'\n",
    )
    .unwrap();
    fs::write(lib.join("Cargo.toml"), format!("[package]\nname='receipts'\nversion='0.1.0'\nedition='2024'\n[dev-dependencies]\nspecmark={dep}\n")).unwrap();
    let source = r#"pub fn issue(n: usize) -> Option<usize> { (n < 3).then(|| n + 1) }
#[cfg(test)]
mod tests {
    #[test]
    #[specmark::spec(verifies = "ADDRESS")]
    fn cap() {
        let issued = (0..4).map(super::issue).collect::<Vec<_>>();
        assert_eq!(issued, [Some(1), Some(2), Some(3), None]);
    }
}
"#;
    fs::write(lib.join("src/lib.rs"), source.replace("ADDRESS", FIRST)).unwrap();
}

fn git(root: &Path, args: &[&str]) -> String {
    let mut git = Command::new("git");
    git.current_dir(root).args(["-c", "user.name=Fixture"]);
    git.args([
        "-c",
        "user.email=test@example.invalid",
        "-c",
        "commit.gpgsign=false",
    ]);
    let out = git.args(args).output().unwrap();
    assert!(out.status.success(), "{args:?}: {out:?}");
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

fn clean_head(root: &Path) -> String {
    assert!(git(root, &["status", "--porcelain", "-uall"]).is_empty());
    git(root, &["rev-parse", "--verify", "HEAD"])
}

fn observation(cargo: &mut Command, log: &Path, edge: &Value, head: &str) -> Value {
    let run_id = log.file_name().unwrap().to_str().unwrap();
    let out = cargo.output().unwrap();
    fs::write(log.join("stdout"), &out.stdout).unwrap();
    fs::write(log.join("stderr"), &out.stderr).unwrap();
    assert!(out.status.success(), "{out:?}");
    let stderr = String::from_utf8(out.stderr).unwrap();
    let mut targets = stderr
        .lines()
        .filter_map(|l| l.trim().strip_prefix("Running unittests "));
    let (source, exe) = targets.next().unwrap().split_once(" (").unwrap();
    assert!(targets.next().is_none());
    assert!(matches!(
        source.replace('\\', "/").as_str(),
        "src/lib.rs" | "crates/receipts/src/lib.rs"
    ));
    let exe = Path::new(exe.strip_suffix(')').unwrap());
    let name = exe.file_name().unwrap().to_str().unwrap();
    let (krate, _) = name.rsplit_once('-').unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    let mut cases = stdout
        .lines()
        .filter_map(|l| l.strip_prefix("test ")?.split_once(" ... "));
    let (item, result) = cases.next().unwrap();
    assert!(cases.next().is_none());
    assert_eq!((krate, item), ("receipts", "tests::cap"));
    let outcome = match result {
        "ok" => "pass",
        "FAILED" => "fail",
        other => panic!("unknown result: {other}"),
    };
    assert_eq!(outcome, "pass");
    assert!(stdout.contains("\ntest result: ok. 1 passed; 0 failed;"));
    let symbol = format!("{krate}::{item}");
    assert_eq!(edge["crate_name"], krate);
    assert_eq!(edge["symbol"], symbol);
    json!({"commit":head,"run_id":run_id,"crate_name":krate,"symbol":symbol,"outcome":outcome})
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-SKILL-BUILD")]
fn vibesdd_project_build_contract() {
    let (tmp, user, root) = support::exercise_package();
    let (skill, recipe) = projection::project_skill(&root, &user, "vibesdd-build", "evidence.md");
    let resume = [
        "Read intent, acceptance, retained work and current diff",
        "`vibe change check ID`",
        "`vibe process status --change ID --with-gates`",
        "Reconcile actual code, tests and outstanding tasks",
        "name the next unfinished task and resume it even when every artifact exists",
        "Neither file presence nor a satisfied gate proves implementation",
        "Make scoped code and test edits, including outside artifact paths",
        "Never edit baseline units directly",
        "Add a verifies edge on the test naming the exact requirement",
        "`vibe coverage --change ID`",
        "Execute the identified tests and record observed output",
        "End with commands and observed results, not acceptance",
    ];
    ordered(&skill, &resume);
    let adapter = [
        "capture the full HEAD before running and confirm the same clean HEAD after",
        "retain the run log and its unique run id",
        "exact Cargo target and module/item in its log",
        "never infer identity from a bare test name",
        "ok means pass, FAILED means fail",
        "string fields commit (captured full OID), run_id (observed run identifier), crate_name, symbol (both mapped exactly) and outcome (pass or fail)",
    ];
    ordered(&recipe, &adapter);
    let bare = projected(&skill, "vibe coverage --change ID");
    let supplied = projected(&recipe, "vibe coverage --change ID --evidence PATH");
    prepare(&root, &user);
    let cargo = || {
        let mut cmd = Command::new(env!("CARGO"));
        cmd.current_dir(&root)
            .env("CARGO_NET_OFFLINE", "true")
            .env("CARGO_TARGET_DIR", tmp.path().join("target"))
            .env("CARGO_TERM_COLOR", "never");
        cmd
    };
    let lock = cargo().arg("generate-lockfile").output().unwrap();
    assert!(lock.status.success(), "{lock:?}");
    fs::write(root.join(".gitignore"), "/observations.json\n/target/\n").unwrap();
    git(&root, &["init", "-q"]);
    git(&root, &["add", "-f", "."]);
    git(&root, &["commit", "-qm", "Receipt cap fixture"]);
    let head = clean_head(&root);
    let coverage = |args: &[String]| {
        let mut cmd = user.vibe();
        cmd.env("VIBE_SETTINGS", root.join("settings")); // Keep map policy inside the witnessed tree.
        cmd.current_dir(&root).arg("--json").args(args);
        cmd
    };
    let before = projection::json(&mut coverage(&bare));
    assert_eq!(before["change"], ID);
    let snap = &before["snapshot"];
    assert_eq!(snap["map_state"], "clean", "{before}");
    assert_eq!(snap["evidence_policy"], "eligible");
    assert_eq!(snap["evaluation_oid"], head);
    assert_eq!(snap["map_head"], head);
    let [row] = before["rows"].as_array().unwrap().as_slice() else {
        panic!("{before}")
    };
    assert_eq!(row["address"], FIRST);
    assert_eq!(row["coverage_state"], "edge-present-run-not-observed");
    assert_eq!(row["observations"], json!([]));
    let [edge] = row["edges"].as_array().unwrap().as_slice() else {
        panic!("{row}")
    };
    assert_eq!(edge["verb"], "verifies");
    let evidence = root.join(EVIDENCE);
    fs::write(&evidence, "[]").unwrap();
    assert_eq!(projection::json(&mut coverage(&supplied)), before);
    let log = tempfile::tempdir_in(tmp.path()).unwrap();
    let mut test = cargo();
    let record = observation(test.args(projected(&recipe, TEST)), log.path(), edge, &head);
    assert_eq!(clean_head(&root), head);
    let records = json!([record]);
    fs::write(&evidence, serde_json::to_vec(&records).unwrap()).unwrap();
    let mut expected = before;
    expected["rows"][0]["coverage_state"] = "verified-observed".into();
    expected["rows"][0]["observations"] = records;
    assert_eq!(projection::json(&mut coverage(&supplied)), expected);
    fs::write(evidence, r#"[{"outcome":"pass"}]"#).unwrap();
    coverage(&supplied).assert().code(1).stdout("");
}
