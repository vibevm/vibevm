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
fn var(k: &str) -> String {
    std::env::var(k).unwrap_or_else(|_| panic!("missing {k}"))
}
// Direct runner invocation: candidate root, fixed merge target, retained input and clean runner
// revision are independent. stdout carries the measured fold, not a self-reported test pass.
pub(super) fn explicit(root: &Path) {
    let target = var("WAVE1_TARGET_REVISION");
    let runner = var("WAVE1_RUNNER_REVISION");
    let change = PathBuf::from(var("WAVE1_RETAINED_CHANGE"));
    let candidate = head(root);
    assert!(status(root).is_empty());
    assert_eq!(candidate, var("WAVE1_CANDIDATE_REVISION"));
    // The launcher retains the clean implementation checkout from which it built this binary.
    let source = PathBuf::from(var("WAVE1_RUNNER_SOURCE"));
    assert_eq!(head(&source), runner);
    assert!(status(&source).is_empty());
    assert_eq!(
        fs::read_to_string(source.join(SOURCE)).unwrap(),
        include_str!("../wave1_host_pilot.rs")
    );
    assert_eq!(
        fs::read_to_string(source.join("crates/vibe-cli/tests/wave1_host_pilot/replay.rs"))
            .unwrap(),
        include_str!("replay.rs")
    );
    assert_eq!(retained(&change), retained(&root.join(CHANGE)));
    let tools = identities(&runner);
    let fold = replay(root, &target, &change, &tools, None).unwrap();
    assert_eq!(
        sha256(&fs::read(root.join(FILE)).unwrap()),
        fold.after_sha256
    );
    assert_eq!(candidate, head(root));
    assert!(status(root).is_empty());
    println!(
        "WAVE1_OBSERVATION {}",
        json!({"commit":candidate,"run_id":var("WAVE1_RUN_ID"),"tools":tools,"fold":fold})
    );
}
fn anchored(root: &Path, rev: &str, path: &str) -> Value {
    serde_json::from_str(&git(root, &["show", &format!("{rev}:{path}")])).unwrap()
}
fn assert_clean_commit(root: &Path, oid: &str) {
    assert_eq!(oid.len(), 40);
    assert!(oid.bytes().all(|b| b.is_ascii_hexdigit()));
    assert_eq!(
        git(
            root,
            &["rev-parse", "--verify", &format!("{oid}^{{commit}}")]
        )
        .trim(),
        oid
    );
}
pub(super) fn real_receipt() {
    let h = host();
    let lock = read(&h.join(LOCK));
    let r = read(&h.join(PILOT));
    assert_eq!(r["schema"], 1);
    assert_eq!(lock["schema"], 1);
    let anchor = var("WAVE1_ENROLLMENT_COMMIT");
    assert_clean_commit(&h, &anchor);
    assert_eq!(lock, anchored(&h, &anchor, LOCK));
    assert_eq!(r["enrollment_commit"], anchor);
    let base = s(&lock, "base_revision");
    git(&h, &["merge-base", "--is-ancestor", base, &anchor]);
    let gate = &lock["enrollment_gate"];
    assert_eq!(gate["base_revision"], base);
    assert_eq!(gate["step_id"], "approve-enrollment");
    assert!(gate["issued_generation"].as_u64().unwrap() > 0);
    assert_eq!(
        s(gate, "candidate_sha256"),
        sha256(git(&h, &["show", &format!("{base}:vibe.toml")]).as_bytes())
    );
    assert_eq!(s(gate, "effect_manifest_sha256").len(), 64);
    assert_eq!(
        gate["receipt"]["effect_manifest_sha256"],
        gate["effect_manifest_sha256"]
    );
    assert!(matches!(
        s(&gate["receipt"], "provenance"),
        "auto-yolo" | "human-confirmed"
    ));
    assert_eq!(r["enrollment_binding"], *gate);
    assert_eq!(r["change_id"], ID);
    assert_eq!(r["section"], SECTION);
    assert_eq!(r["fact"], FACT);
    let fold: Fold = serde_json::from_value(r["fold"].clone()).unwrap();
    let tools: Tools = serde_json::from_value(r["tools"].clone()).unwrap();
    let candidate = s(&r, "candidate_revision");
    for oid in [&tools.runner_revision, &fold.target_revision, candidate] {
        assert_clean_commit(&h, oid);
    }
    git(
        &h,
        &[
            "merge-base",
            "--is-ancestor",
            &anchor,
            &fold.target_revision,
        ],
    );
    git(
        &h,
        &[
            "merge-base",
            "--is-ancestor",
            &fold.target_revision,
            candidate,
        ],
    );
    let closure = format!("{CHANGE}/closure.toml");
    let adds = git(
        &h,
        &[
            "log",
            "--first-parent",
            "--reverse",
            "--diff-filter=A",
            "--format=%H",
            "--",
            &closure,
        ],
    );
    let closed = adds.lines().next().unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let archive = tmp.path().join("archive");
    checkout(&h, closed, &archive);
    let change = archive.join(CHANGE);
    assert_eq!(
        sha256(&fs::read(change.join("closure.toml")).unwrap()),
        fold.closure_sha256
    );
    assert_eq!(blobs(&change), blobs(&h.join(CHANGE)));
    assert_eq!(
        fs::read(change.join("closure.toml")).unwrap(),
        fs::read(h.join(&closure)).unwrap()
    );
    assert_eq!(
        sha256(&fs::read(archive.join(FILE)).unwrap()),
        fold.after_sha256
    );
    let subject = tmp.path().join("candidate");
    checkout(&h, candidate, &subject);
    let measured = replay(
        &subject,
        &fold.target_revision,
        &change,
        &tools,
        Some(&fold),
    )
    .unwrap();
    assert_eq!(
        measured.after_sha256,
        sha256(&fs::read(subject.join(FILE)).unwrap())
    );
    let id = s(&r["observation"], "run_id");
    let log = s(&r, "run_log");
    let map = read(&subject.join("specmap.json"));
    let obs = mapped(&map, log, candidate, id).unwrap();
    assert_eq!(r["observation"], obs);
    let measurements: Vec<Value> = log
        .lines()
        .filter_map(|l| l.strip_prefix("WAVE1_OBSERVATION "))
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(
        measurements,
        [json!({"commit":candidate,"run_id":id,"tools":tools,"fold":fold})]
    );
    let proof = ".vibe/wave1-observation.json";
    put(&subject.join(proof), json!([obs]).to_string());
    let coverage = cli(
        &subject,
        &["coverage", "--change", ID, "--evidence", proof],
        true,
    );
    assert!(
        coverage["rows"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v["address"] == FACT && v["coverage_state"] == "verified-observed")
    );
    assert!(status(&subject).is_empty());
    let final_gates = &r["final_gates"];
    for k in [
        "unresolved_host_edges",
        "gated_orphans",
        "gated_suspects",
        "specmap_check_exit",
        "conform_check_exit",
    ] {
        assert_eq!(final_gates[k], 0, "{k}");
    }
    assert_eq!(final_gates["mirror_parity"], true);
    let before = lock["conform"]["fingerprints"].as_object().unwrap();
    let after = final_gates["conform_fingerprints"].as_object().unwrap();
    assert_eq!(before.len(), 146);
    assert!(before.values().all(|v| v == "deviation-acknowledged"));
    for (key, status) in after {
        assert_eq!(
            before.get(key),
            Some(status),
            "new fingerprint or status regression: {key}"
        );
    }
    assert!(
        final_gates["conform_sarif_sha256"]
            .as_str()
            .is_some_and(|s| s.len() == 64)
    );
}
