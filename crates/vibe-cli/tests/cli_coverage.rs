specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-COMMAND");
mod overlay_support;

use overlay_support::{ADDR, ID, Overlay};
use serde_json::Value;
use std::{collections::BTreeSet, fs, path::Path, process::Output};
use vibe_core::{
    ContentHash, Group,
    manifest::{CURRENT_SCHEMA_VERSION, SpecFormat},
};
use vibe_workspace::vibedeps::{CopyMode, materialise_with_spec_format};

fn success(output: Output) -> String {
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).unwrap()
}

fn publish_fixture_authority(root: &Path, packages: &[&str]) {
    let ws = vibe_workspace::Workspace::discover(root).unwrap();
    let roots = packages.iter().map(|p| p.parse().unwrap()).collect();
    vibe_workspace::specmap_authority::publish(&ws, &ws.root, &[(".".into(), roots)].into())
        .unwrap();
}

fn install_markdown_package(root: &Path) {
    let source = tempfile::tempdir().unwrap();
    fs::write(source.path().join("vibe.toml"), "[package]\nkind='feat'\ngroup='org.fixture'\nname='pkg'\nversion='1.0.0'\n[[package.sources]]\nfile='RULE.xml'\nmedia='application/xml'\ninterpretation='vibe-spec'\nrole='spec'\nloading='explicit'\n").unwrap();
    fs::write(source.path().join("RULE.xml"), "<spec xmlns='https://vibevm.org/spec/1'><title>Rules</title><REAL title='Real' kind='req'/></spec>").unwrap();
    let hash = format!("sha256:{}", "a".repeat(64));
    materialise_with_spec_format(
        root,
        &Group::parse("org.fixture").unwrap(),
        "pkg",
        &"1.0.0".parse().unwrap(),
        source.path(),
        CopyMode::Copy,
        SpecFormat::Markdown,
        &ContentHash::from_validated(hash.clone()),
    )
    .unwrap();
    fs::write(root.join("vibe.lock"), format!("[meta]\ngenerated_by='fixture'\ngenerated_at='2026-01-01T00:00:00Z'\nschema_version={CURRENT_SCHEMA_VERSION}\n[[package]]\nkind='feat'\nname='pkg'\ngroup='org.fixture'\nversion='1.0.0'\nsource_url='https://example.invalid/pkg.git'\ncontent_hash='{hash}'\nmaterialization='copy'\n")).unwrap();
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-COMMAND")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-REPORT")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-DENOMINATOR")]
fn coverage_cli_requires_one_selector_without_a_state_exit() {
    let o = Overlay::new("schema = 1\n", &[]);
    let root = o.root.path();
    fs::create_dir(root.join("mapped")).unwrap();
    fs::write(
        root.join("specmap.toml"),
        "namespace='org.fixture/alpha'\nscan_roots=['crates/*']\nspec_roots=['mapped']\n",
    )
    .unwrap();
    publish_fixture_authority(root, &[]);
    let before = o.snapshot();
    let invoke = |cwd: &Path, args: &[&str]| {
        o.user
            .vibe()
            .current_dir(cwd)
            .env_remove("VIBE_NO_DEFAULT_REGISTRY")
            .args(args)
            .output()
            .unwrap()
    };
    let run = |args: &[&str]| invoke(root, args);
    let json = |args: &[&str]| serde_json::from_str::<Value>(&success(run(args))).unwrap();
    let text = success(run(&["coverage", "--prefix", ADDR]));
    assert_eq!(
        text.lines().next(),
        Some("coverage: denominator=prefix rows=3")
    );
    assert!(text.ends_with("state=target-missing-from-map\n"));
    let report = json(&[
        "coverage",
        "--prefix",
        ADDR,
        "--json",
        "--invoked-by",
        "fixture",
        "--unattended",
    ]);
    assert_eq!(
        report
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect::<BTreeSet<_>>(),
        BTreeSet::from([
            "protocol",
            "denominator",
            "change",
            "prefix",
            "head",
            "snapshot",
            "rows"
        ])
    );
    assert_eq!(report["protocol"], "vibe-coverage-report/1");
    assert_eq!(report["prefix"], ADDR);
    let rows = report["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 3);
    for (row, anchor) in rows.iter().zip(["IDLE-TIMEOUT", "LEGACY-GRACE", "LOGOUT"]) {
        assert_eq!(row["address"], format!("{ADDR}#{anchor}"));
        assert_eq!(row["coverage_state"], "target-missing-from-map");
    }
    let change = json(&["coverage", "--change", ID, "--json"]);
    assert_eq!(change["denominator"], "change");
    assert_eq!(change["change"], ID);
    assert_eq!(change["rows"], serde_json::json!([]));

    for args in [
        &[
            "coverage",
            "--change",
            ID,
            "--prefix",
            "spec://org.fixture/alpha",
        ][..],
        &["coverage"],
        &["coverage", "--change", ID, "--against", "HEAD"],
    ] {
        let output = run(args);
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        assert!(output.stdout.is_empty());
    }
    let scratch = tempfile::tempdir().unwrap();
    for prefix in [
        "spec://org.fixture/a b",
        "spec://org.fixture/a\u{1}",
        "spec://org.fixture//bad",
    ] {
        let output = invoke(scratch.path(), &["coverage", "--prefix", prefix]);
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains("selector"),
            "{output:?}"
        );
    }
    // Resolve evidence from the invocation directory, not from --path.
    let cwd = scratch.path().join("caller");
    fs::create_dir(&cwd).unwrap();
    let runs = scratch.path().join("runs.json");
    let evidence = |path| {
        invoke(
            &cwd,
            &[
                "coverage",
                "--prefix",
                "spec://org.fixture/alpha",
                "--evidence",
                path,
                "--path",
                root.to_str().unwrap(),
            ],
        )
    };
    for contents in [None, Some("not json")] {
        if let Some(contents) = contents {
            fs::write(&runs, contents).unwrap();
        }
        let output = evidence("../runs.json");
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        assert!(output.stdout.is_empty(), "{output:?}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains("evidence"),
            "{output:?}"
        );
    }
    fs::write(&runs, "[]").unwrap();
    assert_eq!(success(evidence("../runs.json")), text);
    assert_eq!(success(evidence(runs.to_str().unwrap())), text);
    let help = success(run(&["--help"]));
    let commands: Vec<_> = help
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .collect();
    assert_eq!(
        commands.iter().filter(|&&c| c == "coverage").count(),
        1,
        "{help}"
    );
    assert!(!commands.contains(&"review") && !commands.contains(&"diff"));
    assert_eq!(before, o.snapshot());

    install_markdown_package(root);
    fs::write(
        o.user.settings.join("config.toml"),
        "[install]\nspec_format='markdown'\n",
    )
    .unwrap();
    publish_fixture_authority(root, &["feat:org.fixture/pkg@1.0.0"]);
    let installed = o.snapshot();
    let md = json(&["coverage", "--prefix", "spec://org.fixture/pkg/", "--json"]);
    assert_eq!(md["rows"].as_array().unwrap().len(), 1);
    assert_eq!(md["rows"][0]["address"], "spec://org.fixture/pkg/RULE#REAL");
    assert_eq!(installed, o.snapshot());
    assert!(!o.user.settings.join("registry.toml").exists());
}
