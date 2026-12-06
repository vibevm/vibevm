use super::{Consumer, fixture_git, project_files, table};
use serde_json::{Value, json};
use std::{fs, path::Path};
use vibe_core::{PackageKind, manifest::Lockfile};
use vibe_registry::{RecipeId, compute_content_hash_with};
use vibe_workflow::state::sha256;

const PATHS: [&str; 2] = ["vibe.lock", "vibe.toml"];
const HISTORICAL: [(&str, &str); 2] = [
    ("flow:org.vibevm.world/vibesdd", "1.0.15"),
    ("flow:org.vibevm.world/working-rules", "1.0.14"),
];
const SUCCESSOR: [(&str, &str); 2] = [
    ("flow:org.vibevm.sdd/vibesdd", "1.0.15"),
    ("flow:org.vibevm.sdd/bounded", "1.0.15"),
];

fn install_offline(c: &Consumer) {
    c.command()
        .args(["--offline", "install", "--assume-yes", "--registry"])
        .arg(&c.registry)
        .assert()
        .success();
}

fn mixed_root() -> Consumer {
    // Resolve the unrelated starting pin elsewhere; never install in the mixed root.
    let seed = Consumer::new();
    fs::write(seed.root().join("vibe.toml"), "[project]\ngroup='org.example'\nname='bridge'\nversion='1.0.0'\n[requires.packages]\n'flow:org.vibevm.world/git-practices'='=1.0.13'\n").unwrap();
    install_offline(&seed);
    let c = Consumer::new();
    for path in PATHS {
        fs::copy(seed.root().join(path), c.root().join(path)).unwrap();
    }
    let specs = c.root().join("vibevm/vibespecs/common");
    fs::create_dir_all(&specs).unwrap();
    fs::write(specs.join("dispatch.xml"), r#"<spec xmlns="https://vibevm.org/spec/1"><ORDER title="Order" kind="req"><p>Dispatch in order.</p></ORDER></spec>"#).unwrap();
    fs::write(
        c.root().join("vibevm/workflow.toml"),
        "schema=1\ncontrol_level='yolo'\n",
    )
    .unwrap();
    fs::write(c.root().join(".gitignore"), ".vibe/\n").unwrap();
    fixture_git(&c, &["init", "-q"]);
    fixture_git(&c, &["add", "."]);
    fixture_git(&c, &["commit", "-qm", "Record unenrolled baseline"]);
    c
}

fn resolve(root: &Consumer, pair: [(&str, &str); 2]) -> Consumer {
    let stage = Consumer::new();
    let mut request = table(root.root().join("vibe.toml"));
    request["project"]
        .as_table_mut()
        .unwrap()
        .insert("process".into(), "vibesdd".into());
    let packages = request["requires"]["packages"].as_table_mut().unwrap();
    for (key, version) in pair {
        packages.insert(key.into(), format!("={version}").into());
    }
    fs::write(
        stage.root().join("vibe.toml"),
        toml::to_string(&request).unwrap(),
    )
    .unwrap();
    install_offline(&stage);
    assert_eq!(table(stage.root().join("vibe.toml")), request);
    let lock = Lockfile::read(stage.root().join("vibe.lock")).unwrap();
    for (key, version) in pair {
        let coord = key.strip_prefix("flow:").unwrap();
        let mut rows = lock
            .packages
            .iter()
            .filter(|p| format!("{}/{}", p.group, p.name) == coord);
        let row = rows.next().unwrap();
        assert!(rows.next().is_none());
        assert_eq!(row.kind, PackageKind::Flow);
        assert_eq!(row.version.to_string(), version);
        assert!(!row.materialization.is_in_place());
        let slot = stage.registry.join(coord).join(format!("v{version}"));
        let recipe = [RecipeId::Legacy0, RecipeId::Tree1]
            .into_iter()
            .find(|r| row.content_hash.starts_with(r.label()))
            .unwrap();
        assert_eq!(
            row.content_hash,
            compute_content_hash_with(recipe, &slot).unwrap().as_str()
        );
    }
    let old = Lockfile::read(root.root().join("vibe.lock")).unwrap();
    assert!(!old.packages.is_empty());
    for pin in old.packages {
        assert!(
            lock.packages.iter().any(|p| p.group == pin.group
                && p.name == pin.name
                && p.kind == pin.kind
                && p.version == pin.version
                && p.content_hash == pin.content_hash),
            "lost starting pin: {}",
            pin.name
        );
    }
    stage
}

fn stage_hunks(dir: &Path, before: &[String; 2], consumer: &Consumer) {
    for (i, path) in PATHS.iter().enumerate() {
        let replacement = fs::read(consumer.root().join(path)).unwrap();
        let hunk = json!({"before": before[i], "replacement": replacement});
        fs::write(
            dir.join(format!("{i}.json")),
            serde_json::to_vec(&hunk).unwrap(),
        )
        .unwrap();
    }
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-094#HOST-BRIDGE-MIXED")]
fn w1_bridge_pair_control() {
    let c = mixed_root();
    let base = fixture_git(&c, &["rev-parse", "HEAD"]);
    let hashes = PATHS.map(|p| sha256(&fs::read(c.root().join(p)).unwrap()));
    let start = c
        .command()
        .args([
            "--offline",
            "--json",
            "workflow",
            "start",
            "--track",
            "bridge",
            "--creation-key",
            "pair-control",
        ])
        .assert()
        .success();
    let inspect: Value = serde_json::from_slice(&start.get_output().stdout).unwrap();
    let step = inspect["step_id"].as_str().unwrap();
    assert_eq!(step, "inspect");
    let session = inspect["session_id"].as_str().unwrap();
    let generation = inspect["generation"].as_u64().unwrap().to_string();
    let inventory = inspect["prompt"]["expected_evidence"][1].as_str().unwrap();
    let inventory_fields: Value = serde_json::from_str(inventory).unwrap();
    assert_eq!(inventory_fields["base_revision"], base);
    assert_eq!(inventory_fields["lock_sha256"], hashes[0]);
    assert_eq!(inventory_fields["manifest_sha256"], hashes[1]);
    let successor = resolve(&c, SUCCESSOR);
    let historical = resolve(&c, HISTORICAL);
    let mut normalized = table(successor.root().join("vibe.toml"));
    let reqs = normalized["requires"]["packages"].as_table_mut().unwrap();
    for (key, _) in SUCCESSOR {
        reqs.remove(key);
    }
    for (key, version) in HISTORICAL {
        reqs.insert(key.into(), format!("={version}").into());
    }
    assert_eq!(normalized, table(historical.root().join("vibe.toml")));

    let rehearsal = c.root().join(".vibe/bridge-rehearsal");
    fs::create_dir_all(&rehearsal).unwrap();
    fs::write(rehearsal.join("paths.json"), json!(PATHS).to_string()).unwrap();
    let evidence = rehearsal.join("inventory.json");
    fs::write(&evidence, inventory).unwrap();
    let ack = || {
        c.command()
            .args([
                "--offline",
                "--json",
                "workflow",
                "next",
                "--session",
                session,
                "--ack",
                step,
                "--issued-generation",
                &generation,
                "--evidence",
            ])
            .arg(&evidence)
            .assert()
    };
    let unchanged_inputs = || {
        assert_eq!(fixture_git(&c, &["rev-parse", "HEAD"]), base);
        assert_eq!(
            fixture_git(&c, &["status", "--porcelain", "--untracked-files=all"]),
            ""
        );
        assert_eq!(
            PATHS.map(|p| sha256(&fs::read(c.root().join(p)).unwrap())),
            hashes
        );
        assert!(!c.root().join("vibevm/vibespecs/changes").exists());
        assert!(!c.root().join("vibevm/vibedeps").exists());
    };
    stage_hunks(&rehearsal, &hashes, &successor);
    // This includes the durable issuance and generation files, not just CLI status.
    let held = project_files(c.root());
    let refusal = ack().failure();
    let error: Value = serde_json::from_slice(&refusal.get_output().stdout).unwrap();
    assert_eq!(error["code"], "WF-INVALID-STATE");
    assert_eq!(
        project_files(c.root()),
        held,
        "refusal changed the held issuance or project"
    );
    unchanged_inputs();

    stage_hunks(&rehearsal, &hashes, &historical);
    let accepted = ack().success();
    let frontier: Value = serde_json::from_slice(&accepted.get_output().stdout).unwrap();
    assert_eq!(frontier["session_id"], session);
    assert_eq!(frontier["step_id"], "install-enrollment");
    assert_eq!(frontier["prompt"]["gate_class"], "architectural");
    unchanged_inputs();
}
