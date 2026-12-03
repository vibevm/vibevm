specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER");
use std::{fs, path::Path, process::Command};
use vibe_requirements::change::review::review_change;
use vibe_trace::providers::HostTraceCoverage;
use vibe_workflow::frontier::{Blocked, TestSelection, observe};
use vibe_workspace::{Workspace, vibedeps::sha256_bytes};

const ID: &str = "chg-0123456789abcdef0123456789abcdef";
const URI: &str = "spec://org.fixture/alpha/common/SESSION#Rule";
const DAY: &str = "2026-12-03";
const FILE: &str = "crates/checks/tests/contract.rs";
const TEST: TestSelection<'_> = TestSelection {
    address: URI,
    crate_name: "checks",
    symbol: "checks::tests::contract::establishes_rule",
};
const PROCESS: &str = "schema=1\nname='desk'\n[[artifact]]\nid='intent'\nrole='intent'\n[[artifact]]\nid='record'\npatterns=['review.md']\nneeds=['intent']\n[[gate]]\nid='presence'\nkind='review-recorded'\npattern='review.md'\n[[gate]]\nid='questions'\nkind='no-open-questions'\n";
fn put(root: &Path, path: &str, body: &str) {
    let dest = root.join(path);
    fs::create_dir_all(dest.parent().unwrap()).unwrap();
    fs::write(dest, body).unwrap();
}
fn git(root: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(root)
        .args([
            "-c",
            "commit.gpgsign=false",
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=test@example.invalid",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap().trim().into()
}
fn fixture(root: &Path, change: &Path) -> String {
    let project = "[project]\ngroup='org.fixture'\nname='alpha'\nversion='1.0.0'\nprocess='desk'\n";
    let config = "namespace='org.fixture/alpha'\nscan_roots=['crates/checks']\nspec_roots=['vibevm/vibespecs']\n";
    put(root, "vibe.toml", project);
    put(root, "specmap.toml", config);
    let inputs = [
        ("specmap.toml", Some(sha256_bytes(config.as_bytes()))),
        ("vibe.toml", Some(sha256_bytes(project.as_bytes()))),
        ("vibe.lock", None),
    ]
    .map(|(path, sha256)| serde_json::json!({"root":root,"path":path,"sha256":sha256}));
    put(root,".vibe/specmap-authority.json", &serde_json::json!({"schema":1,"workspace_root":root,"selected_node":".","self_coordinate":"org.fixture/alpha","self_namespace":"org.fixture/alpha","node_roots":{},"dependencies":[],"inputs":inputs}).to_string());
    put(root, "vibevm/vibespecs/processes/desk.toml", PROCESS);
    let doc = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<spec xmlns=\"https://vibevm.org/spec/1\">\n  <Rule title=\"Rule\" kind=\"req\">\n    <p>Original.</p>\n  </Rule>\n</spec>\n";
    put(root, "vibevm/vibespecs/common/SESSION.xml", doc);
    put(
        change,
        "change.toml",
        &format!(
            "schema=1\n[change]\nid='{ID}'\nselected_node='.'\nslug='change-rule'\ntitle='Change rule'\n[[documents]]\nrole='intent'\npath='intent.md'\nnormative=true\ninput=true\n[[documents]]\nrole='acceptance'\npath='acceptance.md'\nnormative=true\ninput=true\n"
        ),
    );
    put(change, "intent.md", "# Intent\n@fact:INTENT Change rule.\n");
    put(
        change,
        "acceptance.md",
        "# Acceptance\n@fact:ACCEPT Verify rule.\n",
    );
    put(change, "review.md", "Recorded, not approved.\n");
    let delta = format!(
        "schema=1\n[[operation]]\nid='op-1'\nclass='retext'\ntarget='{URI}'\npayload='payload/op-1.xml'\n"
    );
    put(change, "delta.toml", &delta);
    put(
        change,
        "payload/op-1.xml",
        &doc.replace("Original.", "Revised."),
    );
    let selected = Workspace::discover_selected(root).unwrap();
    let review = review_change(&selected, ID, None, false, DAY, &HostTraceCoverage).unwrap();
    put(
        change,
        "delta.toml",
        &format!(
            "{delta}base='{}'\n",
            review.operations[0].current_digest.as_deref().unwrap()
        ),
    );
    put(
        root,
        "Cargo.toml",
        "[workspace]\nmembers=['crates/checks','marker']\nresolver='2'\n",
    );
    put(
        root,
        "crates/checks/Cargo.toml",
        "[package]\nname='checks'\nversion='0.1.0'\nedition='2021'\n[dev-dependencies]\nmarker={path='../../marker'}\n",
    );
    put(
        root,
        "marker/Cargo.toml",
        "[package]\nname='marker'\nversion='0.1.0'\nedition='2021'\n[lib]\nproc-macro=true\n",
    );
    put(
        root,
        "marker/src/lib.rs",
        "use proc_macro::TokenStream; #[proc_macro_attribute] pub fn verifies(_: TokenStream, item: TokenStream) -> TokenStream {item}",
    );
    put(
        root,
        FILE,
        &format!(
            "use marker::verifies;\n#[verifies(\"{URI}\")]\n#[test]\nfn establishes_rule() {{ assert_eq!(2 + 2, 4); }}\n"
        ),
    );
    git(root, &["init", "-q"]);
    git(root, &["add", "-f", "."]);
    git(root, &["commit", "-qm", "fixture"]);
    git(root, &["rev-parse", "HEAD"])
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER")]
fn frontier_observes_selected_revision() {
    // Host map discovery includes user settings. Give the fixture's observation a
    // private settings root without changing the environment of other tests.
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap().join("project");
    if std::env::var_os("WF_FRONTIER_FIXTURE").is_none() {
        let out = Command::new(std::env::current_exe().unwrap())
            .args([
                "frontier_observes_selected_revision",
                "--exact",
                "--nocapture",
            ])
            .env("WF_FRONTIER_FIXTURE", &root)
            .env("VIBE_SETTINGS", root.join("settings"))
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        return;
    }
    let root = std::path::PathBuf::from(std::env::var_os("WF_FRONTIER_FIXTURE").unwrap());
    fs::create_dir(&root).unwrap();
    assert!(observe(&root, None, "HEAD", DAY).unwrap().is_none());
    let change = root.join("vibevm/vibespecs/changes").join(ID);
    let oid = fixture(&root, &change);
    let read = || observe(&root, Some(ID), "HEAD", DAY).unwrap().unwrap();
    let actual = read();
    assert_eq!(actual.process().process, "desk");
    assert_eq!(actual.prerequisites(&["presence"]), Ok(()));
    assert_eq!(
        actual.prerequisites(&["questions"]),
        Err(Blocked::Missing("questions".into()))
    );
    assert_eq!(actual.fold_ready(&oid), Ok(()));
    assert!(matches!(
        actual.fold_ready("other"),
        Err(Blocked::Failed(_))
    ));
    let claim = serde_json::json!([{"commit":oid,"symbol":TEST.symbol,"crate_name":"checks","outcome":"pass","run_id":"submitted"}]).to_string();
    for submitted in [None, Some(claim.as_bytes())] {
        assert_eq!(
            actual.verify_test(&oid, TEST, None, submitted),
            Err(Blocked::Missing("local test run".into()))
        );
    }
    let run = actual.run_test(&oid, TEST).unwrap();
    assert_eq!((run.test_file(), run.executed()), (FILE, 1));
    let rows = serde_json::to_vec(&[run.record()]).unwrap();
    assert_eq!(
        read().verify_test(&oid, TEST, Some(&run), Some(&rows)),
        Ok(())
    );
    assert!(matches!(
        actual.verify_test(&oid, TEST, Some(&run), Some(claim.as_bytes())),
        Err(Blocked::Failed(_))
    ));
    let original = fs::read_to_string(root.join(FILE)).unwrap();
    put(&root, FILE, &original.replace("2 + 2", "2 + 3"));
    assert_eq!(git(&root, &["rev-parse", "HEAD"]), oid);
    assert!(matches!(
        actual.verify_test(&oid, TEST, Some(&run), None),
        Err(Blocked::Failed(_))
    ));
    put(&root, FILE, &original);
    fs::remove_file(change.join("review.md")).unwrap();
    assert_eq!(
        read().prerequisites(&["presence"]),
        Err(Blocked::Missing("record".into()))
    );
    put(&change, "review.md", "Recorded, not approved.\n");
    let delta = fs::read_to_string(change.join("delta.toml")).unwrap();
    let (prefix, _) = delta.rsplit_once("base=").unwrap();
    put(
        &change,
        "delta.toml",
        &format!("{prefix}base='sha256:{}'\n", "0".repeat(64)),
    );
    assert!(matches!(read().fold_ready(&oid), Err(Blocked::Failed(_))));
    put(&change, "delta.toml", &delta);
    let manifest = fs::read_to_string(change.join("change.toml")).unwrap();
    put(
        &change,
        "change.toml",
        &(manifest + "\n[[metadata.questions]]\nid='q-1'\ntext='Why?'\nasked_at='2026-12-03'\n"),
    );
    assert_eq!(
        read().fold_ready(&oid),
        Err(Blocked::Failed("unresolved question".into()))
    );
    // The edge and mapped symbol survive, but the committed item is no longer a test.
    put(
        &root,
        FILE,
        &original.replace("#[test]", "#[allow(dead_code)]"),
    );
    git(&root, &["add", "."]);
    git(&root, &["commit", "-qm", "zero-test filter"]);
    let next = git(&root, &["rev-parse", "HEAD"]);
    assert_eq!(
        read().run_test(&next, TEST).unwrap_err(),
        Blocked::Failed("no exact passing test".into())
    );
}
