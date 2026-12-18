//! Replay an explicitly selected target using the already built witness and CLI.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-094#HOST-BRIDGE-MIXED");
use super::*;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::OnceLock;
const CASE: &str = "host_zero_bypass_witness";
const SOURCE: &str = "crates/vibe-cli/tests/wave1_host_pilot.rs";
const SENTENCE: &str =
    " An unreviewed host baseline diff fails the bridge with WF-WRITE-AREA-VIOLATION.";
const SYMBOL: &str = "vibe_cli::tests::wave1_host_pilot::host_zero_bypass_witness";
fn head(root: &Path) -> String {
    git(root, &["rev-parse", "HEAD"]).trim().into()
}
fn status(root: &Path) -> String {
    git(root, &["status", "--porcelain=v1", "--untracked-files=all"])
}
fn commit(root: &Path, msg: &str) -> String {
    git(root, &["add", "."]);
    git(root, &["commit", "--quiet", "-m", msg]);
    head(root)
}
fn diff(root: &Path, rev: &str) -> String {
    git(
        root,
        &[
            "-c",
            "core.abbrev=40",
            "diff",
            "--no-color",
            "--no-ext-diff",
            "--no-textconv",
            "--no-renames",
            "--full-index",
            rev,
            "--",
            FILE,
        ],
    )
}
fn blobs(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    walkdir::WalkDir::new(dir)
        .into_iter()
        .map(Result::unwrap)
        .filter_map(|e| {
            if e.file_type().is_dir() {
                return None;
            }
            assert!(e.file_type().is_file());
            let p = vibe_core::machine_json_path(e.path().strip_prefix(dir).unwrap());
            (p != "closure.toml").then(|| (p, fs::read(e.path()).unwrap()))
        })
        .collect()
}
fn retained(dir: &Path) -> String {
    let hashes: BTreeMap<_, _> = blobs(dir)
        .into_iter()
        .map(|(p, b)| (p, sha256(&b)))
        .collect();
    sha256(&serde_json::to_vec(&hashes).unwrap())
}
// Close over the whole document, including all sibling bytes and address-bearing metadata.
fn prospective(old: &str) -> Result<String> {
    let marker = "<HOST-BRIDGE-MIXED fact=\"true\" status=\"spec/done\" requires=\"implementation,verification\">";
    ensure!(old.matches(marker).count() == 1);
    let (pre, rest) = old.split_once(marker).unwrap();
    let (body, post) = rest
        .split_once("</HOST-BRIDGE-MIXED>")
        .context("fact end")?;
    ensure!(!body.contains(SENTENCE));
    Ok(format!(
        "{pre}{}{body}{SENTENCE}</HOST-BRIDGE-MIXED>{post}",
        marker.replace("spec/done", "impl/done")
    ))
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct Fold {
    target_revision: String,
    retained_sha256: String,
    before_sha256: String,
    after_sha256: String,
    operation_diff: String,
    full_file_diff: String,
    closure_sha256: String,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct Tools {
    runner_revision: String,
    runner_sha256: String,
    cli_sha256: String,
}
fn identities(rev: &str) -> Tools {
    static HASHES: OnceLock<(String, String)> = OnceLock::new();
    let (runner, cli) = HASHES.get_or_init(|| {
        let h = |p: &Path| vibe_workspace::vibedeps::sha256_file(p).unwrap();
        (h(&std::env::current_exe().unwrap()), h(&cli_path()))
    });
    Tools {
        runner_revision: rev.into(),
        runner_sha256: runner.clone(),
        cli_sha256: cli.clone(),
    }
}
fn replay(
    src: &Path,
    rev: &str,
    change: &Path,
    tools: &Tools,
    expected: Option<&Fold>,
) -> Result<Fold> {
    ensure!(
        *tools == identities(&tools.runner_revision),
        "wrong prebuilt binaries"
    );
    let hash = retained(change);
    if let Some(e) = expected {
        ensure!(
            e.target_revision == rev && e.retained_sha256 == hash,
            "wrong revision or retained change"
        );
    }
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().join("subject");
    checkout(src, rev, &root);
    let dir = root.join(CHANGE);
    if dir.exists() {
        ensure!(
            !dir.join("closure.toml").exists() && blobs(&dir) == blobs(change),
            "different target change"
        );
    } else {
        for (p, b) in blobs(change) {
            put(&dir.join(p), b);
        }
    }
    let before = fs::read_to_string(root.join(FILE))?;
    let after = prospective(&before)?;
    let snapshot = status(&root);
    let plan = cli(&root, &["change", "apply", ID, "--plan-only"], true);
    ensure!(plan["freshness"] == "fresh" && plan["operations"][0]["outcome"] == "apply");
    let report = cli(&root, &["change", "review", ID, "--against", rev], true);
    ensure!(
        report["target_oid"] == rev
            && report["aggregate_freshness"] == "fresh"
            && report["writable_preview"] == "checked-ok"
    );
    let [op] = report["operations"].as_array().unwrap().as_slice() else {
        anyhow::bail!("expected one operation")
    };
    ensure!(op["target"] == SECTION && op["id"] == "op-host-bridge" && op["base_pin"].is_string());
    let operation_diff = s(op, "unified_diff").to_owned();
    ensure!(
        !operation_diff.is_empty()
            && status(&root) == snapshot
            && fs::read_to_string(root.join(FILE))? == before
    );
    let issued = wf(
        &root,
        &[
            "start",
            "--track",
            "bridge",
            "--creation-key",
            "zero-bypass",
        ],
        true,
    );
    let project = vibe_safefs::Project::open(&root)?;
    let capture = || {
        vibe_workflow::frontier::area::SourceSnapshot::capture(
            &project,
            s(&issued, "session_id"),
            Some(&format!(".vibe/workflows/{}", s(&issued, "session_id"))),
        )
        .unwrap()
    };
    let pre = capture();
    let applied = cli(&root, &["change", "apply", ID], true);
    ensure!(applied["files"] == json!([FILE]) && fs::read_to_string(root.join(FILE))? == after);
    pre.check_write_area(&capture(), &[FILE.into()]).unwrap();
    ensure!(
        git(
            &root,
            &[
                "diff",
                "--name-only",
                rev,
                "--",
                ".",
                &format!(":(exclude){CHANGE}/**")
            ]
        )
        .trim()
            == FILE
    );
    let full_file_diff = diff(&root, rev);
    // Observe the bridge's real ACK refusal (not a locally synthesized error). Its read-only
    // inspect step allows no writes, so establish the folded bytes before issuing this probe.
    let probe = wf(
        &root,
        &["start", "--track", "bridge", "--creation-key", "unreviewed"],
        true,
    );
    let outside = "vibevm/vibespecs/common/wave1-unreviewed.md";
    ensure!(!root.join(outside).exists());
    put(&root.join(outside), "unreviewed\n");
    let violation = pre
        .check_write_area(&capture(), &[FILE.into()])
        .unwrap_err();
    ensure!(violation.code.as_str() == "WF-WRITE-AREA-VIOLATION");
    ensure!(
        matches!(violation.details, vibe_workflow::error::WorkflowRefusalDetails::OutsideWriteArea { paths, .. } if paths == [outside])
    );
    let refusal = ack(&root, &probe, json!({"change_id":ID}), false);
    ensure!(
        refusal["code"] == "WF-WRITE-AREA-VIOLATION"
            && refusal["details"]["paths"] == json!([outside])
    );
    ensure!(
        fs::read_to_string(root.join(FILE))? == after
            && fs::read_to_string(root.join(outside))? == "unreviewed\n"
    );
    fs::remove_file(root.join(outside))?;
    cli(&root, &["change", "close", ID], true);
    let observation = Fold {
        target_revision: rev.into(),
        retained_sha256: hash,
        before_sha256: sha256(before.as_bytes()),
        after_sha256: sha256(after.as_bytes()),
        operation_diff,
        full_file_diff,
        closure_sha256: sha256(&fs::read(dir.join("closure.toml"))?),
    };
    if let Some(e) = expected {
        ensure!(observation == *e, "receipt differs from measured replay");
    }
    Ok(observation)
}
fn mapped(map: &Value, log: &str, commit: &str, id: &str) -> Result<Value> {
    let [item] = map["code_items"]
        .as_array()
        .context("missing items")?
        .iter()
        .filter(|v| {
            v["file"] == SOURCE
                && v["item_kind"] == "fn"
                && v["symbol"] == SYMBOL
                && v["crate_name"] == "vibe-cli"
        })
        .collect::<Vec<_>>()[..]
    else {
        anyhow::bail!("missing or ambiguous mapped test")
    };
    ensure!(
        map["edges"]
            .as_array()
            .context("missing edges")?
            .iter()
            .filter(|v| v["verb"] == "verifies"
                && v["file"] == SOURCE
                && v["from_symbol"] == SYMBOL
                && v["uri"] == FACT)
            .count()
            == 1
    );
    ensure!(
        !id.is_empty()
            && log
                .lines()
                .filter(|l| l.starts_with("test host_zero_bypass_witness ..."))
                .collect::<Vec<_>>()
                == [format!("test {CASE} ... ok")]
    );
    Ok(
        json!({"commit":commit,"run_id":id,"crate_name":item["crate_name"],"symbol":item["symbol"],"outcome":"pass"}),
    )
}
fn fixture_map() -> Value {
    json!({"code_items":[{"file":SOURCE,"item_kind":"fn","crate_name":"vibe-cli","symbol":SYMBOL}],"edges":[{"file":SOURCE,"from_symbol":SYMBOL,"verb":"verifies","uri":FACT}]})
}
pub(super) fn fixture() {
    let host_status = status(&host());
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("source");
    fs::create_dir(&root).unwrap();
    git(&root, &["init", "--quiet"]);
    put(
        &root.join("vibe.toml"),
        "[project]\nname='vibevm'\ngroup='org.vibevm.core'\nversion='1.0.0'\n",
    );
    put(&root.join(".gitignore"), ".vibe/\n");
    vibe_core::manifest::Lockfile::empty("vibe", "1970-01-01T00:00:00Z")
        .write(root.join("vibe.lock"))
        .unwrap();
    let section = r#"<host title="Host"><p><HOST-BRIDGE-MIXED fact="true" status="spec/done" requires="implementation,verification">Keep the address.</HOST-BRIDGE-MIXED></p></host>"#;
    let xml = |b: &str| {
        vibe_specdoc::to_xml(
            &vibe_specdoc::from_xml(&format!(
                r#"<spec xmlns="https://vibevm.org/spec/1">{b}</spec>"#
            ))
            .unwrap(),
        )
    };
    let document = xml(&format!(
        "{section}<sibling title=\"Sibling\"><p>Untouched.</p></sibling>"
    ));
    put(&root.join(FILE), &document);
    let target = commit(&root, "target without a runner");
    assert!(!root.join(SOURCE).exists());
    cli(
        &root,
        &[
            "change",
            "new",
            "--id",
            ID,
            "--title",
            "Witness host zero-bypass",
        ],
        true,
    );
    let payload = tmp.path().join("payload.xml");
    put(&payload, prospective(&xml(section)).unwrap());
    cli(
        &root,
        &[
            "change",
            "op",
            "replace",
            "--change",
            ID,
            "--op-id",
            "op-host-bridge",
            "--target",
            SECTION,
            "--payload-file",
            payload.to_str().unwrap(),
            "--pin",
        ],
        true,
    );
    let change = root.join(CHANGE);
    let candidate = commit(&root, "retained pinned change");
    assert_ne!(candidate, target);
    let tools = identities(&head(&host()));
    let actual = replay(&root, &target, &change, &tools, None).unwrap();
    let receipt: Fold = serde_json::from_slice(&serde_json::to_vec(&actual).unwrap()).unwrap();
    let again = replay(&root, &target, &change, &tools, Some(&receipt)).unwrap();
    assert_eq!(again, actual);
    assert!(replay(&root, &candidate, &change, &tools, Some(&receipt)).is_err());
    let mut bad = receipt.clone();
    bad.retained_sha256.clear();
    assert!(replay(&root, &target, &change, &tools, Some(&bad)).is_err());
    bad = receipt;
    bad.operation_diff.clear();
    assert!(replay(&root, &target, &change, &tools, Some(&bad)).is_err());
    assert!(mapped(&fixture_map(), "test result: ok", &candidate, "fixture").is_err());
    assert_eq!(
        mapped(
            &fixture_map(),
            "test host_zero_bypass_witness ... ok",
            &candidate,
            "fixture"
        )
        .unwrap()["commit"],
        candidate
    );
    assert!(status(&root).is_empty());
    assert_eq!(host_status, status(&host()));
}
