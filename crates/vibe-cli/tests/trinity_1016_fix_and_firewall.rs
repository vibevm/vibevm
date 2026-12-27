#![deny(unsafe_code)]
//! Exercise the live product audit as an offline consumer, including the projected helper.
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{fs, path::Path, process::Command};
use vibe_test_support::UserScratch;

const DIALECTS: [(&str, &str); 3] = [
    ("vibesdd", "vibe-fix"),
    ("vibeopenspec", "vos-fix"),
    ("vibespeckit", "vsk-fix"),
];

fn project(root: &Path) -> Value {
    let user = UserScratch::new();
    let mut manifest = String::from(
        "[project]\ngroup='org.example'\nname='audit'\nversion='1.0.0'\nspec_format='xml'\n[requires.packages]\n",
    );
    for (package, _) in DIALECTS {
        manifest.push_str(&format!("'flow:org.vibevm.sdd/{package}'='=1.0.16'\n"));
    }
    fs::write(root.join("vibe.toml"), manifest).unwrap();
    let registry = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../vibevm/vibepacks")
        .canonicalize()
        .unwrap();
    let install = user
        .vibe()
        .current_dir(root)
        .args([
            "install",
            "--assume-yes",
            "--no-default-registry",
            "--offline",
            "--registry",
        ])
        .arg(registry)
        .output()
        .unwrap();
    assert!(install.status.success(), "{install:?}");
    let out = user
        .vibe()
        .current_dir(root)
        .args([
            "skill",
            "install",
            "--agent",
            "codex",
            "--scope",
            "project",
            "--yes",
            "--json",
            "--offline",
        ])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
fn all_dialects_project_live_audit_routes() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let report = project(root);
    let unresolved = report["unresolved_references"].as_array().unwrap();
    for (package, skill) in DIALECTS {
        for row in unresolved {
            assert_ne!(row["skill"], skill, "{row}");
        }
        let slot = root.join(format!(
            "vibevm/vibedeps/org.vibevm.sdd.{package}/1.0.16/skills/{skill}"
        ));
        let projected = root.join(".agents/skills").join(skill);
        let read = |file: &str| {
            let body = fs::read_to_string(projected.join(file)).unwrap();
            assert_eq!(body, fs::read_to_string(slot.join(file)).unwrap());
            body
        };
        let body = read("SKILL.md");
        assert!(body.contains(&format!("name: {skill}\n")));
        let route = if skill == "vibe-fix" {
            assert!(body.contains("references/fix-modes.md"));
            read("references/fix-modes.md")
        } else {
            body
        };
        assert!(route.contains("#rules/product-fix.md"), "{skill}");
        if skill == "vsk-fix" {
            assert!(!route.contains("vibe change fold") && !route.contains("vibe change close"));
        }
    }
}

fn gate(root: &Path, args: &[&str], expected: &str) {
    let out = Command::new("python3")
        .current_dir(root)
        .arg(".agents/skills/vibe-fix/scripts/firewall_check.py")
        .args(args)
        .output()
        .unwrap();
    let pass = expected.starts_with("PASS");
    assert_eq!(out.status.code(), Some(if pass { 0 } else { 1 }), "{out:?}");
    let stream = if pass { &out.stdout } else { &out.stderr };
    assert!(
        String::from_utf8_lossy(stream).contains(expected),
        "{args:?}: {out:?}"
    );
}

// One black pixel, grayscale PNG.
const PNG: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 0, 0,
    0, 0, 58, 126, 155, 85, 0, 0, 0, 10, 73, 68, 65, 84, 120, 156, 99, 96, 0, 0, 0, 2, 0, 1, 72,
    175, 164, 113, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

#[test]
fn blind_requires_neutral_actions_exact_hashes_and_no_leaks() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    project(root);
    let blind = root.join("blind");
    fs::create_dir(&blind).unwrap();
    let files = ["a.png", "b.png"].map(|id| {
        fs::write(blind.join(id), PNG).unwrap();
        json!({"id": id, "sha256": format!("{:x}", Sha256::digest(PNG))})
    });
    let check = |action: Value, expected: &str| {
        let mut step = json!({"before_png":"a.png", "after_png":"b.png"});
        step.as_object_mut()
            .unwrap()
            .extend(action.as_object().unwrap().clone());
        let manifest = json!({"files":files,"steps":[step]});
        fs::write(blind.join("manifest.json"), manifest.to_string()).unwrap();
        gate(root, &["blind", "blind", "--require-actions"], expected);
    };
    let valid = json!({"action_neutral":"Click"});
    check(valid.clone(), "PASS blind: 2 PNGs");
    check(json!({}), "missing neutral action");
    check(
        json!({"action_neutral":"Click","visible_summary":"ok"}),
        "forbidden text: visible_summary",
    );
    check(
        json!({"action_neutral":"private/note"}),
        "forbidden text: private/",
    );
    fs::write(blind.join("b.png"), b"changed").unwrap();
    check(valid, "wrong sha256: b.png");
}

const LEDGER: &str = r#"
[[items]]
id='early'
wave='Wave 0'
status='open'
[[items]]
id='later'
wave='Wave 1'
status='open'
[[items]]
id='done'
wave='Wave 0'
status='open'
found_in_cycle=1
evidence_pngs=['cycles/cycle-001/captures/a.png']
evidence_reviews=['cycles/cycle-001/reviews/a.md']
[[events]]
debt_id='done'
status='verified-fixed'
closed_in_cycle=2
evidence_pngs=['cycles/cycle-002/captures/b.png']
evidence_reviews=['cycles/cycle-002/reviews/b.md']
"#;

fn campaign(root: &Path) {
    project(root);
    fs::create_dir(root.join("registry")).unwrap();
    fs::write(root.join("registry/debt-ledger.toml"), LEDGER).unwrap();
    for (name, body) in [
        ("targets", "targets=[]"),
        ("roles", "roles=[]"),
        ("journeys", "journeys=[]"),
        ("dependencies", "dependencies=[]"),
        (
            "surfaces",
            "surfaces=[{id='menu',kind='group'},{id='open',kind='surface'}]",
        ),
    ] {
        fs::write(root.join(format!("registry/{name}.toml")), body).unwrap();
    }
    fs::write(root.join("GROUP-STATE.toml"), "active_cycle=2").unwrap();
    for (cycle, frame) in [(1, "a"), (2, "b")] {
        let dir = root.join(format!("cycles/cycle-{cycle:03}"));
        fs::create_dir_all(dir.join("captures")).unwrap();
        fs::create_dir_all(dir.join("reviews")).unwrap();
        fs::write(dir.join(format!("captures/{frame}.png")), PNG).unwrap();
        fs::write(dir.join(format!("reviews/{frame}.md")), "Review").unwrap();
    }
    let cycle = root.join("cycles/cycle-002");
    fs::create_dir_all(cycle.join("handoff/ui")).unwrap();
    fs::write(
        cycle.join("handoff/ui/TARGET-REPOS.toml"),
        "debt_ids=['early','later']",
    )
    .unwrap();
    fs::write(
        cycle.join("CYCLE-STATE.toml"),
        "denominator.total_atomic_surfaces=1",
    )
    .unwrap();
}

#[test]
fn registry_checks_exact_handoff_atomic_count_and_closure() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    campaign(root);
    let cycle = root.join("cycles/cycle-002");
    for command in ["registry", "registries"] {
        gate(
            root,
            &[command, "."],
            "PASS registries: 1 atomic surfaces, 2 open debts, 1 verified-fixed",
        );
    }
    let check = |expected| gate(root, &["registry", "."], expected);
    let packet = cycle.join("handoff/ui/TARGET-REPOS.toml");
    fs::write(&packet, "debt_ids=['early','early','later']").unwrap();
    check("duplicate handoff IDs");
    fs::write(&packet, "debt_ids=['early']").unwrap();
    check("handoff mismatch");
    fs::write(packet, "debt_ids=['early','later']").unwrap();
    let state = cycle.join("CYCLE-STATE.toml");
    fs::write(&state, "denominator.total_atomic_surfaces=2").unwrap();
    check("atomic denominator: 1 vs 2");
    fs::write(state, "denominator.total_atomic_surfaces=1").unwrap();
    fs::write(
        root.join("registry/debt-ledger.toml"),
        LEDGER.replace("['cycles/cycle-002/reviews/b.md']", "[]"),
    )
    .unwrap();
    check("missing initial or closure evidence_reviews");
}

#[test]
fn pmi_reconciles_latest_debt_events_wave_priority_and_summary() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    campaign(root);
    let pmi = r#"
[[cases]]
id='closed'
pack='demo'
debt_ids=['done']
readiness_status='READY_CLEAN'
[[cases]]
id='blocked'
pack='qa'
debt_ids=['later','early']
readiness_status='BLOCKED_BY_WAVE0'
[[cases]]
id='partial'
pack='qa'
debt_ids=['done','later']
readiness_status='READY_WITH_CAVEATS'
[summary]
total=3
demo=1
qa=2
READY_CLEAN=1
BLOCKED_BY_WAVE0=1
READY_WITH_CAVEATS=1
"#;
    let check = |body: &str, expected| {
        fs::write(root.join("pmi-registry.toml"), body).unwrap();
        gate(root, &["pmi", ".", "pmi-registry.toml"], expected);
    };
    check(pmi, "PASS pmi: 1/3 READY_CLEAN");
    check(
        &pmi.replace("'BLOCKED_BY_WAVE0'", "'READY_CLEAN'"),
        "readiness_status READY_CLEAN, expected BLOCKED_BY_WAVE0",
    );
    check(
        &pmi.replace("READY_CLEAN=1", "READY_CLEAN=2"),
        "summary.READY_CLEAN: 2, expected 1",
    );
}
