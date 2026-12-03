specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-092#TRIALS-SUITE");

use super::support::{ID, init_flow, mcp, report, run};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use vibe_test_support::UserScratch;

const SPECS: &str = "vibevm/vibespecs";
const PRINCIPLES: &str = "spec://local.myproj/myproj/principles";
const DOMAIN: &str = "spec://local.myproj/myproj/domain";
const NEW_DOMAIN: &[&str] = &["spec", "new", "domain.xml", "--title", "Domain"];
const BODY: &str = "Return one receipt.";
const FIRST: &str = "spec://local.myproj/myproj/principles#First";
const PREFIX: &str = "spec://org.demo/eval/";
const INDEXED: &str = "spec://org.demo/eval/indexed/D";
const UNINDEXED: &str = "spec://org.demo/eval/unindexed/U";
const EVIDENCE: &str = "runs/evidence.json";

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-092#TRIALS-LIST")]
fn trial_01_to_03() {
    trial_01_offline_first_pin();
    trial_02_pinned_lifecycle();
    trial_03_four_state_denominators();
}

fn document(title: &str, sections: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<spec xmlns=\"https://vibevm.org/spec/1\">\n  <title id=\"root\">{title}</title>\n{sections}</spec>\n"
    )
}

fn section(key: &str, body: &str) -> String {
    format!("  <{key} title=\"{key}\" kind=\"req\" key=\"{key}\">\n    <p>{body}</p>\n  </{key}>\n")
}

fn toml_at(path: PathBuf) -> toml::Value {
    toml::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-094#VIBESDD-1015-SURFACE")]
fn legacy_flow_lock_1014_trial() {
    let tmp = tempfile::tempdir().unwrap();
    let registry = tmp.path().join("registry");
    let catalogue = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vibevm/vibepacks");
    let fixture = toml_at(
        catalogue.join("org.vibevm.core/vibevm-docs/v1.0.13/examples/hour-init/example.toml"),
    );
    for selection in fixture["fixture"]["registry_packages"].as_array().unwrap() {
        let (package, version) = selection.as_str().unwrap().split_once('@').unwrap();
        let slot = Path::new(package).join(format!("v{version}"));
        copy_slot(&catalogue.join(&slot), &registry.join(slot));
    }
    let flow = registry.join("org.vibevm.world/vibesdd");
    let newer = flow.join("v1.0.15");
    copy_slot(&flow.join("v1.0.14"), &newer);
    let path = newer.join("vibe.toml");
    let original = fs::read_to_string(&path).unwrap();
    let manifest = original.replacen("version = \"1.0.14\"", "version = \"1.0.15\"", 1);
    assert_ne!(original, manifest);
    fs::write(path, manifest).unwrap();

    let root = super::support::init_flow_from(&UserScratch::new(), tmp.path(), &registry);
    let lock = toml_at(root.join("vibe.lock"));
    let versions: Vec<_> = lock["package"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| {
            p["group"].as_str() == Some("org.vibevm.world") && p["name"].as_str() == Some("vibesdd")
        })
        .map(|p| p["version"].as_str().unwrap())
        .collect();
    assert_eq!(versions, ["1.0.14"]);
    let installed = toml_at(root.join("vibevm/vibedeps/org.vibevm.world.vibesdd/1.0.14/vibe.toml"));
    assert_eq!(installed["package"]["version"].as_str(), Some("1.0.14"));
    let skills: Vec<_> = installed["skill"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        skills,
        [
            "vibesdd-change",
            "vibesdd-build",
            "vibesdd-review-fold",
            "vibesdd-inspect",
            "vibesdd-adopt"
        ]
    );
}

fn copy_slot(source: &Path, dest: &Path) {
    fs::create_dir_all(dest).unwrap();
    for entry in fs::read_dir(source).unwrap() {
        let entry = entry.unwrap();
        let target = dest.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_slot(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

fn new_change(user: &UserScratch, root: &Path) -> PathBuf {
    run(
        user,
        root,
        &["change", "new", "--title", "Receipt", "--id", ID],
        0,
    );
    let dir = root.join(SPECS).join("changes").join(ID);
    let manifest = toml_at(dir.join("change.toml"));
    assert!(
        manifest
            .get("origins")
            .is_none_or(|o| o.as_array().unwrap().is_empty())
    );
    for (name, contents) in [
        ("intent.md", "# Intent\nReturn one receipt.\n"),
        ("acceptance.md", "# Acceptance\nOne receipt per request.\n"),
    ] {
        let file = dir.join(name);
        assert!(file.is_file());
        fs::write(file, contents).unwrap();
    }
    for name in ["work.toml", "delta.toml"] {
        assert!(!dir.join(name).exists());
    }
    dir
}

fn add(user: &UserScratch, root: &Path, doc: &str, key: &str, id: &str) {
    let target = format!("{doc}#{key}");
    let args = [
        "change", "op", "add", "--change", ID, "--op-id", id, "--target", &target, "--parent", doc,
        "--kind", "req", "--key", key, "--title", key, "--body", BODY, "--pin",
    ];
    assert_eq!(report(user, root, &args, 0)["operation"]["base"], "absent");
}

pub(super) fn trial_01_offline_first_pin() {
    let tmp = tempfile::tempdir().unwrap();
    let user = UserScratch::new();
    let root = init_flow(&user, tmp.path());
    let specs = root.join(SPECS);
    let starter = specs.join("principles.xml");
    let installed = root.join("vibevm/vibedeps/org.vibevm.world.vibesdd/1.0.14");
    assert_eq!(
        toml_at(root.join("vibe.toml"))["project"]["group"].as_str(),
        Some("local.myproj")
    );
    let original = fs::read(installed.join("bootstrap/principles.xml")).unwrap();
    assert_eq!(original, document("Principles", "").as_bytes());
    assert_eq!(fs::read(&starter).unwrap(), original);
    assert!(
        fs::read_to_string(installed.join("examples/sample.xml"))
            .unwrap()
            .contains("<SAMPLE-ONLY ")
    );
    assert!(!specs.join("domain.xml").exists());
    run(&user, &root, NEW_DOMAIN, 0);
    assert_eq!(
        fs::read_to_string(specs.join("domain.xml")).unwrap(),
        document("Domain", "")
    );
    for (cmd, field) in [("units", "units"), ("requirements", "rows")] {
        for prefix in [
            "spec://local.myproj/myproj/",
            "spec://org.vibevm.world/vibesdd/",
        ] {
            let result = report(
                &user,
                &root,
                &[cmd, "--address-prefix", prefix, "--limit", "256"],
                0,
            );
            assert_eq!(result["truncated"], false);
            assert!(
                result[field]
                    .as_array()
                    .unwrap()
                    .iter()
                    .all(|r| !r["address"].as_str().unwrap().ends_with("#SAMPLE-ONLY"))
            );
        }
    }
    run(&user, &root, &["check"], 0);
    let fmt = report(
        &user,
        &root,
        &["spec", "fmt", "--check", "principles.xml"],
        0,
    );
    assert_eq!(fmt["files"][0]["canonical"], true);
    new_change(&user, &root);
    add(&user, &root, PRINCIPLES, "First", "op-first");
    let plan = report(&user, &root, &["change", "apply", ID, "--plan-only"], 0);
    assert_eq!(plan["freshness"], "fresh");
    assert_eq!(plan["operations"][0]["outcome"], "apply");
    assert_eq!(fs::read(&starter).unwrap(), original);
    let folded = report(&user, &root, &["change", "apply", ID], 0);
    assert_eq!(folded["outcome"], "applied");
    assert_eq!(
        fs::read_to_string(starter).unwrap(),
        document("Principles", &section("First", BODY))
    );
    let baseline = report(&user, &root, &["units", "--address-prefix", FIRST], 0);
    assert_eq!(baseline["units"][0]["address"], FIRST);
}

pub(super) fn trial_02_pinned_lifecycle() {
    fn lifecycle() -> Vec<u8> {
        let tmp = tempfile::tempdir().unwrap();
        let user = UserScratch::new();
        let root = init_flow(&user, tmp.path());
        run(&user, &root, NEW_DOMAIN, 0);
        let dir = new_change(&user, &root);
        add(&user, &root, DOMAIN, "Receipt", "op-receipt");
        assert_eq!(
            toml_at(dir.join("delta.toml"))["operation"][0]["base"].as_str(),
            Some("absent")
        );
        let markdown = String::from_utf8(run(
            &user,
            &root,
            &["change", "review", ID, "--format", "markdown"],
            0,
        ))
        .unwrap();
        assert!(markdown.contains("Writable preview: checked-ok"));
        let review = report(&user, &root, &["change", "review", ID], 0);
        assert_eq!(review["writable_preview"], "checked-ok");
        let op = &review["operations"][0];
        assert_eq!(op["diff_mode"], "absent");
        assert_eq!(op.get("before_text"), Some(&Value::Null));
        let after = "<Receipt title=\"Receipt\" kind=\"req\" key=\"Receipt\">\n  <p>Return one receipt.</p>\n</Receipt>";
        assert_eq!(op["after_text"], after);
        let diff = op["unified_diff"].as_str().unwrap();
        assert!(
            diff.contains("@@ -0,0 +1,3 @@\n") && diff.contains("+  <p>Return one receipt.</p>")
        );
        assert!(markdown.contains(diff.trim_end()));
        let file = root.join(SPECS).join("domain.xml");
        assert_eq!(
            report(&user, &root, &["change", "apply", ID], 0)["outcome"],
            "applied"
        );
        let saved = fs::read(&file).unwrap();
        assert_eq!(
            saved,
            document("Domain", &section("Receipt", BODY)).as_bytes()
        );
        let closed = report(&user, &root, &["change", "close", ID], 0);
        assert_eq!(closed["outcome"], "closed");
        assert_eq!(closed["path"], format!("{SPECS}/changes/{ID}/closure.toml"));
        assert!(dir.join("closure.toml").is_file());
        assert_eq!(fs::read(file).unwrap(), saved);
        saved
    }
    assert_eq!(lifecycle(), lifecycle());
}

fn git(root: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(root)
        .env("GIT_CONFIG_GLOBAL", root.join("no-global-config"))
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .args([
            "-c",
            "user.name=Trial",
            "-c",
            "user.email=trial@example.invalid",
            "-c",
            "core.autocrlf=false",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {out:?}");
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

fn commit_inputs(root: &Path, label: &str) -> String {
    git(root, &["add", "."]);
    git(root, &["commit", "-m", label]);
    assert!(git(root, &["status", "--porcelain"]).is_empty());
    git(root, &["rev-parse", "HEAD"])
}

fn coverage_inputs(user: &UserScratch, root: &Path) {
    git(root, &["init"]);
    for path in [
        "vibevm/vibespecs/indexed",
        "vibevm/vibespecs/unindexed",
        "crates/x/src",
        "runs",
    ] {
        fs::create_dir_all(root.join(path)).unwrap();
    }
    fs::write(root.join(".gitignore"), "/runs/\n").unwrap();
    fs::write(
        root.join("vibe.toml"),
        "[project]\ngroup='org.demo'\nname='eval'\nversion='1.0.0'\n",
    )
    .unwrap();
    fs::write(root.join("specmap.toml"), "namespace='org.demo/eval'\nscan_roots=['crates/*']\nspec_roots=['vibevm/vibespecs/indexed']\n").unwrap();
    let sections = ["Bare", "Edge", "Seen"]
        .map(|key| section(key, "Before."))
        .concat();
    fs::write(
        root.join(SPECS).join("indexed/D.xml"),
        document("D", &sections),
    )
    .unwrap();
    fs::write(root.join(SPECS).join("unindexed/U.xml"), document("U", "")).unwrap();
    let code = ["Edge", "Seen"]
        .map(|key| {
            format!(
                "#[verifies(\"{INDEXED}#{key}\")]\nfn {}() {{}}\n",
                key.to_lowercase()
            )
        })
        .concat();
    fs::write(root.join("crates/x/src/lib.rs"), code).unwrap();
    run(user, root, &["--offline", "install"], 0);
    new_change(user, root);
    for key in ["Bare", "Edge", "Seen"] {
        run(
            user,
            root,
            &[
                "change",
                "op",
                "retext",
                "--change",
                ID,
                "--target",
                &format!("{INDEXED}#{key}"),
                "--body",
                "After.",
                "--pin",
            ],
            0,
        );
    }
    add(user, root, UNINDEXED, "Missing", "op-missing");
}

fn check_coverage(report: &Value, selector: &str, head: &str, observed: bool) {
    assert_eq!(report["denominator"], selector);
    assert_eq!(report["snapshot"]["map_head"], head);
    assert_eq!(
        report["snapshot"]["evidence_policy"], "eligible",
        "{report}"
    );
    let unseen = "edge-present-run-not-observed";
    let expected = [
        (INDEXED, "Bare", "present-no-verifies-edge"),
        (INDEXED, "Edge", unseen),
        (
            INDEXED,
            "Seen",
            if observed {
                "verified-observed"
            } else {
                unseen
            },
        ),
        (UNINDEXED, "Missing", "target-missing-from-map"),
    ];
    let rows = report["rows"].as_array().unwrap();
    assert_eq!(rows.len(), expected.len(), "{report}");
    for (row, (doc, key, state)) in rows.iter().zip(expected) {
        assert_eq!(row["address"], format!("{doc}#{key}"));
        assert_eq!(row["coverage_state"], state, "{row}");
        assert_eq!(
            row["observations"].as_array().unwrap().len(),
            usize::from(observed && key == "Seen")
        );
    }
}

pub(super) fn trial_03_four_state_denominators() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let runs = root.join("runs");
    fs::create_dir(&runs).unwrap();
    // Keep private settings inside the evaluation boundary but outside both scans.
    let user = UserScratch::new_in(&runs);
    coverage_inputs(&user, root);
    let original = commit_inputs(root, "Pinned change");
    let pre = report(&user, root, &["coverage", "--change", ID], 0);
    check_coverage(&pre, "change", &original, false);
    let edges = pre["rows"][2]["edges"].as_array().unwrap();
    let [edge] = edges.as_slice() else {
        panic!("expected one Seen edge: {edges:?}")
    };
    assert_eq!(edge["verb"], "verifies");
    let write_evidence = |oid: &str| {
        let record = json!([{"commit":oid,"run_id":"trial-03","crate_name":edge["crate_name"].as_str().unwrap(),"symbol":edge["symbol"].as_str().unwrap(),"outcome":"pass"}]);
        fs::write(root.join(EVIDENCE), serde_json::to_vec(&record).unwrap()).unwrap();
    };
    let compare = |selector: &str, value: &str, head: &str| {
        let cli = report(
            &user,
            root,
            &[
                "coverage",
                &format!("--{selector}"),
                value,
                "--evidence",
                EVIDENCE,
            ],
            0,
        );
        let tool = mcp(
            &user,
            root,
            "coverage_query",
            json!({(selector):value,"evidence":EVIDENCE}),
        );
        assert_eq!(cli, tool["structuredContent"]);
        check_coverage(&cli, selector, head, true);
    };
    write_evidence(&original);
    compare("change", ID, &original);
    assert_eq!(
        report(&user, root, &["change", "apply", ID], 0)["outcome"],
        "applied"
    );
    let folded = commit_inputs(root, "Fold receipt requirements");
    assert_ne!(original, folded);
    let stale = report(
        &user,
        root,
        &["coverage", "--prefix", PREFIX, "--evidence", EVIDENCE],
        0,
    );
    check_coverage(&stale, "prefix", &folded, false);
    write_evidence(&folded);
    compare("prefix", PREFIX, &folded);
}
