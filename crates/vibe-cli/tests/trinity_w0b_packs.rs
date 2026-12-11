//! End-to-end checks against packages installed from the checkout's offline registry.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};
use vibe_test_support::UserScratch;

fn with_installed_packages(requirements: &str, check: impl FnOnce(&Path)) {
    with_installed_closure(requirements, false, |root, _report| check(root));
}

const RUST_BUILD_HOOK: &str = "org.vibevm.ai-native/rust-ai-native-lang#build-tools";

// A Rust dependency needs this host control even when it is transitive.
fn with_installed_closure(
    requirements: &str,
    includes_rust: bool,
    check: impl FnOnce(&Path, &serde_json::Value),
) {
    let scratch = UserScratch::new();
    let project = tempfile::tempdir().unwrap();
    let controls = if includes_rust {
        format!("[extensions]\ndisable = [\"{RUST_BUILD_HOOK}\"]\n")
    } else {
        String::new()
    };
    fs::write(
        project.path().join("vibe.toml"),
        format!("[project]\ngroup = \"org.example\"\nname = \"consumer\"\nversion = \"1.0.0\"\n[requires.packages]\n{requirements}\n{controls}"),
    )
    .unwrap();
    let registry = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../vibevm/vibepacks")
        .canonicalize()
        .unwrap();
    let result = scratch
        .vibe()
        .current_dir(project.path())
        .args([
            "--offline",
            "--json",
            "install",
            "--assume-yes",
            "--registry",
        ])
        .arg(registry)
        .output()
        .unwrap();
    assert!(result.status.success(), "{result:?}");
    let reports = serde_json::Deserializer::from_slice(&result.stdout)
        .into_iter::<serde_json::Value>()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    let report = reports.last().unwrap();
    assert_eq!(report["command"], "install");
    assert_eq!(report["ok"], true);
    assert_eq!(report["complete"], true);
    if let Some(outcomes) = report.get("contributions") {
        for outcome in outcomes.as_array().unwrap() {
            assert_ne!(outcome["key"].as_str().unwrap(), RUST_BUILD_HOOK);
        }
    }
    check(project.path(), report);
}

fn text(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn assert_adapter_example(adapter: &str) {
    let (_, block) = adapter.split_once("```toml\n").expect("TOML plan example");
    let (example, _) = block.split_once("\n```").unwrap();
    let example: toml::Table = toml::from_str(example).unwrap();
    let node = &example["node"][0];
    for (field, paths) in [
        ("read_paths", &["src/input"][..]),
        ("write_paths", &["src/export", "tests/export"][..]),
    ] {
        let actual: Vec<_> = node[field]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p.as_str().unwrap())
            .collect();
        assert_eq!(actual, paths, "{field}");
    }
}

#[test]
fn w0b_host_roles_match_locked_bounded() {
    let host = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let lock: toml::Table = toml::from_str(&text(&host.join("vibe.lock"))).unwrap();
    let mut packages = lock["package"].as_array().unwrap().iter().filter(|row| {
        row["kind"].as_str() == Some("flow")
            && row["group"].as_str() == Some("org.vibevm.sdd")
            && row["name"].as_str() == Some("bounded")
    });
    let version = packages.next().expect("locked bounded flow")["version"]
        .as_str()
        .unwrap();
    assert!(packages.next().is_none(), "ambiguous bounded lock row");
    let requirements = format!(r#""flow:org.vibevm.sdd/bounded" = "={version}""#);
    with_installed_packages(&requirements, |scratch| {
        let dispatcher = text(&host.join("WORKING-RULES.md"));
        let policy = text(&host.join("WORKING-RULES.project.md"));
        let installed = "vibevm/vibedeps/org.vibevm.sdd.bounded/";
        let check_page = |site: &str, body: &str, page: &str| {
            let expected = format!("{installed}{version}/rules/{page}");
            let paths: Vec<_> = body
                .split('`')
                .skip(1)
                .step_by(2)
                .filter(|s| s.starts_with(installed))
                .collect();
            assert_eq!(paths, [expected.as_str()], "bounded reference at {site}");
            assert!(
                scratch.join(paths[0]).is_file(),
                "not installed: {expected}"
            );
        };
        for (role, page) in [
            ("lead, profile `open`", "protocol.md"),
            ("lead, profile `bounded`", "lead-bounded.md"),
            ("executor", "worker.md"),
        ] {
            let prefix = format!("| {role} | ");
            let cell = dispatcher
                .lines()
                .find_map(|line| line.strip_prefix(&prefix))
                .unwrap_or_else(|| panic!("missing dispatcher row for {role}"));
            check_page(role, cell, page);
        }
        for (heading, page) in [
            ("Roles and integration", "protocol.md"),
            ("Managed execution resources", "runs.md"),
        ] {
            check_page(heading, section(&policy, heading), page);
        }
        let registry = "vibevm/vibepacks/org.vibevm.sdd/bounded/";
        let refinement = section(&policy, "Trial use and continuous improvement");
        let sources: Vec<_> = refinement
            .split('`')
            .skip(1)
            .step_by(2)
            .filter(|s| s.starts_with(registry))
            .collect();
        assert_eq!(
            sources,
            [format!("{registry}v{version}/")],
            "refinement source"
        );
        assert!(
            host.join(sources[0]).is_dir(),
            "missing source: {}",
            sources[0]
        );
    });
}

#[test]
fn w0b_planning_frontier_resolves_from_installed_sibling() {
    use std::process::Command;

    with_installed_packages(r#""flow:org.vibevm.sdd/quickplan" = "=1.0.15""#, |root| {
        let slot = root.join("vibevm/vibedeps/org.vibevm.sdd.quickplan/1.0.15");
        assert!(
            slot.join("vibevm/vibespecs/boot/12-flow-quickplan.xml")
                .is_file()
        );
        assert!(slot.join("vibevm/vibespecs/flows/quickplan").is_dir());
        let skills = slot.join("vibevm/vibespecs/skills");
        let frontier = skills.join("steward-parallel/scripts");
        let case = "test_parallel_frontier.ParallelFrontierTests.test_resolved_frontier_reports_stale_cursor_without_writes";
        let run = Command::new("python3")
            .current_dir(&frontier)
            .args(["-B", "-m", "unittest", "-v", case])
            .output()
            .unwrap();
        let report = String::from_utf8_lossy(&run.stderr);
        assert!(
            run.status.success() && report.contains("Ran 1 test") && report.contains(case),
            "{run:?}"
        );

        let cwd = tempfile::tempdir().unwrap();
        let plan = serde_json::json!({"schema": 1, "plan_id": "example", "revision": 0,
            "current_node": "R", "root_node": "R", "mandate": [], "node": [{"id": "R",
            "parent": "", "title": "Root", "order": 0, "kind": "campaign", "state": "planned",
            "mandates": [], "depends_on": [], "acceptance": [], "evidence": []}]});
        let probe = r#"import json, runpy, sys
from pathlib import Path
renderer, frontier, plan = sys.argv[1:]
assert Path(frontier) not in map(Path, sys.path)
verdict = runpy.run_path(renderer)['protocol_verdict'](json.loads(plan))
assert verdict['status'] == 'valid', verdict
"#;
        let run = Command::new("python3")
            .current_dir(cwd.path())
            .args(["-I", "-B", "-c", probe])
            .arg(skills.join("steward-tree/scripts/render_tree.py"))
            .arg(frontier)
            .arg(plan.to_string())
            .output()
            .unwrap();
        assert!(run.status.success(), "{run:?}");
    });
}

#[test]
fn w0b_installed_coordinator_exports_private_node() {
    with_installed_packages(r#""flow:org.vibevm.sdd/quickplan" = "=1.0.15""#, |root| {
        let slot = root.join("vibevm/vibedeps/org.vibevm.sdd.quickplan/1.0.15");
        let skill = slot.join("vibevm/vibespecs/skills/steward-parallel");
        for page in [slot.join("README.md"), skill.join("SKILL.md")] {
            assert!(text(&page).contains("export_worker_context.py"));
        }
        let case = "test_export_worker_context.WorkerContextTests.test_only_bound_node_is_exported_privately";
        let run = std::process::Command::new("python3")
            .current_dir(skill.join("scripts"))
            .args(["-B", "-m", "unittest", "-v", case])
            .output()
            .unwrap();
        let report = String::from_utf8_lossy(&run.stderr);
        assert!(
            run.status.success()
                && report.contains(case)
                && report.contains(" ... ok")
                && report.contains("Ran 1 test")
                && report.trim_end().ends_with("OK"),
            "{run:?}"
        );
    });
}

include!("trinity_w0b_packs/verifier.rs");
include!("trinity_w0b_packs/binding_checks.rs");
include!("trinity_w0b_packs/bounded.rs");
include!("trinity_w0b_packs/elevation.rs");
include!("trinity_w0b_packs/sdd.rs");
