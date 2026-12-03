specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-MCP");

use super::{McpTool, ServerContext, ToolError, Value, default_tools, dispatch_one, json};
use std::{fs, path::Path, process::Command};
use vibe_core::{
    ContentHash, Group,
    manifest::{CURRENT_SCHEMA_VERSION, SpecFormat},
};
use vibe_mcp::tools::CoverageQueryMcpTool;
use vibe_requirements::coverage::{CoverageQuery, coverage_query};
use vibe_trace::providers::HostTraceCoverage;
use vibe_workspace::{
    Workspace,
    vibedeps::{CopyMode, materialise_with_spec_format},
};

// A package materialized only in Markdown makes ignoring the server format observable.
fn fixture(root: &Path) {
    fs::write(
        root.join("vibe.toml"),
        "[project]\ngroup='org.fixture'\nname='host'\nversion='1.0.0'\n",
    )
    .unwrap();
    let source = tempfile::tempdir().unwrap();
    fs::create_dir(source.path().join("common")).unwrap();
    fs::write(source.path().join("vibe.toml"), "[package]\nkind='feat'\ngroup='org.fixture'\nname='alpha'\nversion='1.0.0'\n[[package.sources]]\nfile='common/SESSION.xml'\nmedia='application/xml'\ninterpretation='vibe-spec'\nrole='spec'\nloading='explicit'\n").unwrap();
    fs::write(source.path().join("common/SESSION.xml"), "<spec xmlns='https://vibevm.org/spec/1'><title>Session</title><IDLE title='Idle timeout' kind='req'/></spec>").unwrap();
    let hash = format!("sha256:{}", "a".repeat(64));
    materialise_with_spec_format(
        root,
        &Group::parse("org.fixture").unwrap(),
        "alpha",
        &"1.0.0".parse().unwrap(),
        source.path(),
        CopyMode::Copy,
        SpecFormat::Markdown,
        &ContentHash::from_validated(hash.clone()),
    )
    .unwrap();
    fs::write(root.join("vibe.lock"), format!("[meta]\ngenerated_by='fixture'\ngenerated_at='2026-01-01T00:00:00Z'\nschema_version={CURRENT_SCHEMA_VERSION}\n[[package]]\nkind='feat'\nname='alpha'\ngroup='org.fixture'\nversion='1.0.0'\nsource_url='https://example.invalid/alpha.git'\ncontent_hash='{hash}'\nmaterialization='copy'\n")).unwrap();
    fs::create_dir(root.join("mapped")).unwrap();
    fs::write(
        root.join("specmap.toml"),
        "namespace='org.fixture/host'\nscan_roots=['crates/*']\nspec_roots=['mapped']\n",
    )
    .unwrap();
    let ws = Workspace::discover(root).unwrap();
    vibe_workspace::specmap_authority::publish(
        &ws,
        &ws.root,
        &[(
            ".".into(),
            vec!["feat:org.fixture/alpha@1.0.0".parse().unwrap()],
        )]
        .into(),
    )
    .unwrap();
    fs::create_dir(root.join("runs")).unwrap();
    fs::write(root.join("runs/report.json"), "[]").unwrap();
}

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-MCP")]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-REPORT")]
fn coverage_mcp_validates_before_read_and_returns_library_rows() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("project");
    let descriptor = CoverageQueryMcpTool.descriptor();
    assert_eq!(descriptor.name, "coverage_query");
    assert_eq!(
        default_tools()
            .iter()
            .filter(|t| t.descriptor().name == descriptor.name)
            .count(),
        1
    );
    let schema = jsonschema::validator_for(&descriptor.input_schema).unwrap();
    let args =
        json!({"prefix":"spec://org.fixture/alpha/common/SESSION","evidence":"runs/report.json"});
    assert!(schema.is_valid(&args));
    assert!(schema.is_valid(&json!({"change":"alpha:id"})));
    let invalid = |args: Value| {
        let result = CoverageQueryMcpTool.run(&args, &ServerContext::new(&root));
        assert!(
            matches!(result, Err(ToolError::InvalidArguments(_))),
            "{args}: {result:?}"
        );
    };
    for args in [
        Value::Null,
        json!([]),
        json!({}),
        json!({"change":"id","prefix":"spec://org.fixture/alpha"}),
        json!({"change":null}),
        json!({"prefix":false}),
        json!({"change":"id","evidence":null}),
        json!({"change":"id","evidence":3}),
        json!({"change":""}),
        json!({"prefix":""}),
        json!({"change":"id","evidence":""}),
    ] {
        assert!(!schema.is_valid(&args));
        invalid(args);
    }
    for member in ["root", "path", "against", "unknown"] {
        let args = json!({"change":"id", (member):"elsewhere"});
        assert!(!schema.is_valid(&args));
        invalid(args);
    }
    for change in [":id", "a:b:c", "a:", "a/b"] {
        invalid(json!({"change":change}));
    }
    for prefix in [
        "spec://org.fixture/a b",
        "spec://org.fixture/a\u{1}",
        "spec://org.fixture//bad",
    ] {
        invalid(json!({"prefix":prefix}));
    }
    for path in [
        "../outside",
        "/absolute",
        "C:/runs/report.json",
        "./report.json",
        "runs//report.json",
    ] {
        invalid(json!({"prefix":"spec://org.fixture/alpha", "evidence":path}));
    }

    fs::create_dir(&root).unwrap();
    fixture(&root);
    assert_ne!(std::env::current_dir().unwrap(), root);
    let call = |args: &Value| {
        let ctx = ServerContext::new(&root).with_lifecycle_execution(
            vibe_orchestrator::InstallPolicy {
                spec_format_default: Some(SpecFormat::Markdown),
                ..Default::default()
            },
            None,
            false,
        );
        let request = json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"coverage_query","arguments":args}});
        let response = dispatch_one(ctx, &request.to_string()).unwrap();
        serde_json::from_str::<Value>(&response).unwrap()["result"].clone()
    };
    let result = call(&args);
    assert_eq!(result["isError"], false, "{result}");
    let structured = &result["structuredContent"];
    let prefix = args["prefix"].as_str().unwrap();
    let report = coverage_query(
        &Workspace::discover_selected(&root).unwrap(),
        &CoverageQuery {
            change: None,
            prefix: Some(prefix.into()),
        },
        SpecFormat::Markdown,
        &[],
        &chrono::Utc::now().date_naive().to_string(),
        &HostTraceCoverage,
    )
    .unwrap();
    assert_eq!(*structured, serde_json::to_value(report).unwrap());
    assert_eq!(structured["rows"][0]["address"], format!("{prefix}#IDLE"));
    assert_eq!(structured["rows"][0]["observations"], json!([]));
    assert_eq!(
        structured["snapshot"],
        json!({"evaluation_ref":"working-tree","evaluation_oid":null,"map_source":"host_map","map_tree":"working-tree","map_head":null,"map_state":"unknown","evidence_policy":"suppressed-unknown"})
    );
    assert_eq!(
        call(&json!({"prefix":"spec://org.fixture/unmatched"}))["structuredContent"]["rows"],
        json!([])
    );
    let refused = call(&json!({"change":"not-found"}));
    assert_eq!(refused["isError"], true);
    assert!(refused.get("structuredContent").is_none());

    fs::write(root.join("runs/bad"), b"not json").unwrap();
    fs::write(root.join("runs/shared"), b"not json").unwrap();
    fs::hard_link(root.join("runs/shared"), root.join("runs/hard")).unwrap();
    let evidence_error = |path: &str| {
        let error = call(&json!({"prefix":prefix, "evidence":path}));
        assert_eq!(error["isError"], true);
        assert!(error.get("structuredContent").is_none());
        error["content"][0]["text"].as_str().unwrap().to_owned()
    };
    assert!(evidence_error("runs/bad").contains("invalid evidence"));
    assert!(evidence_error("runs/hard").contains("cannot read coverage evidence"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        symlink("runs", root.join("alias")).unwrap();
        symlink("bad", root.join("runs/link")).unwrap();
        for path in ["alias/bad", "runs/link"] {
            assert!(evidence_error(path).contains("cannot read coverage evidence"));
        }
    }

    let settings = temp.path().join("settings");
    fs::create_dir(&settings).unwrap();
    fs::write(
        settings.join("config.toml"),
        "[install]\nspec_format='markdown'\n",
    )
    .unwrap();
    let caller = root.join("caller");
    fs::create_dir(&caller).unwrap();
    for path in [root.join("runs/report.json"), "../runs/report.json".into()] {
        let out = Command::new(env!("CARGO"))
            .current_dir(&caller)
            .args(["run", "--quiet", "--manifest-path"])
            .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.toml"))
            .args([
                "-p",
                "vibe-cli",
                "--bin",
                "vibe",
                "--",
                "coverage",
                "--json",
                "--invoked-by",
                "fixture",
                "--unattended",
                "--prefix",
                prefix,
                "--path",
            ])
            .arg(&root)
            .arg("--evidence")
            .arg(&path)
            .env("VIBE_SETTINGS", &settings)
            .env_remove("VIBE_NO_DEFAULT_REGISTRY")
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(
            serde_json::from_slice::<Value>(&out.stdout).unwrap(),
            *structured
        );
        invalid(json!({"prefix":prefix, "evidence":path}));
    }
}
