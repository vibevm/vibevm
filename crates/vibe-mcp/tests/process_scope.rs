//! A flow can select what status observes, not what it executes or writes.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-088#PROCESS-SCOPE");

use anyhow::{Context, Result};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use vibe_mcp::{ServerContext, dispatch_one};
use vibe_test_support::UserScratch;

const PACKAGE: &str = "org.demo/starter";
const FLOW: &str = r#"[package]
group="org.demo"
name="starter"
version="1.0.0"
kind="flow"
[[process]]
name="desk"
path="desk.toml"
[bootstrap]
default_process="desk"
files=[{source="template",target="starter.txt"}]
"#;
const DESK: &str = r#"schema=1
name="desk"
[[artifact]]
id="intent"
patterns=["intent.md"]
[[gate]]
id="review"
kind="review-recorded"
pattern="review.md"
"#;
const ID: &str = "chg-0123456789abcdef0123456789abcdef";
const CHANGE: &str =
    include_str!("../../../formats/corpora/change-manifest/e1/valid/representative.toml");

// The CLI belongs to a sibling crate. Use the executable Cargo built for this
// checkout rather than assuming a previous test left a binary in target/debug.
fn build_cli() -> Result<PathBuf> {
    let out = Command::new(env!("CARGO"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args([
            "build",
            "-p",
            "vibe-cli",
            "--bin",
            "vibe",
            "--message-format=json-render-diagnostics",
        ])
        .output()?;
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    for line in std::str::from_utf8(&out.stdout)?.lines() {
        let msg: Value = serde_json::from_str(line)?;
        if msg["reason"] == "compiler-artifact"
            && msg["target"]["name"] == "vibe"
            && let Some(exe) = msg["executable"].as_str()
        {
            return Ok(PathBuf::from(exe));
        }
    }
    anyhow::bail!("Cargo did not report the vibe executable")
}

struct Cli {
    exe: PathBuf,
    user: UserScratch,
}

impl Cli {
    fn run(&self, root: &Path, args: &[&str]) -> Result<Output> {
        Ok(Command::new(&self.exe)
            .current_dir(root)
            .env("VIBE_SETTINGS", &self.user.settings)
            .env("VIBE_REGISTRY_CACHE", &self.user.cache)
            .env("VIBEVM_SEARCH_CACHE_DIR", &self.user.search_cache)
            .env("VIBE_NO_DEFAULT_REGISTRY", "1")
            .env_remove("VIBEVM_INSTALL_ROOT")
            .args(args)
            .output()?)
    }
}

fn change_dir() -> PathBuf {
    vibe_core::layout::current_specs_root()
        .join("changes")
        .join(ID)
}

fn add_change(root: &Path) -> Result<()> {
    let dir = root.join(change_dir());
    fs::create_dir_all(&dir)?;
    fs::write(dir.join("change.toml"), CHANGE)?;
    fs::write(dir.join("intent.md"), "# Intent\n")?;
    Ok(())
}

// None records a directory, including an empty one; Some records exact bytes.
type Tree = BTreeMap<PathBuf, Option<Vec<u8>>>;
fn snapshot(root: &Path) -> Result<Tree> {
    let mut tree = Tree::new();
    let mut dirs = vec![root.to_owned()];
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            let kind = entry.file_type()?;
            let bytes = if kind.is_dir() {
                dirs.push(path.clone());
                None
            } else {
                assert!(kind.is_file(), "unexpected entry: {path:?}");
                Some(fs::read(&path)?)
            };
            tree.insert(path.strip_prefix(root)?.to_owned(), bytes);
        }
    }
    Ok(tree)
}

fn rpc(root: &Path, method: &str, params: Value) -> Result<Value> {
    let req = json!({"jsonrpc":"2.0", "id":1, "method":method, "params":params});
    let response = dispatch_one(ServerContext::new(root), &req.to_string()).context("no reply")?;
    let reply: Value = serde_json::from_str(&response)?;
    Ok(reply
        .get("result")
        .with_context(|| format!("{reply}"))?
        .clone())
}

fn observe(cli: &Cli, root: &Path, before: &Tree) -> Result<Value> {
    let out = cli.run(root, &["--json", "process", "status", "--change", ID])?;
    assert!(out.status.success(), "{out:?}");
    assert!(out.stdout.ends_with(b"\n"));
    assert_eq!(&snapshot(root)?, before, "CLI status changed the project");
    let result = rpc(
        root,
        "tools/call",
        json!({"name":"process_status", "arguments":{"change":ID}}),
    )?;
    assert_eq!(result["isError"], false, "{result}");
    let text = result["content"][0]["text"]
        .as_str()
        .context("missing MCP report text")?;
    assert_eq!(text.as_bytes(), out.stdout);
    let report: Value = serde_json::from_slice(&out.stdout)?;
    assert_eq!(result["structuredContent"], report);
    assert_eq!(report["change"], ID);
    assert_eq!(
        report["directory"],
        vibe_core::machine_json_path(&change_dir())
    );
    assert_eq!(report["dialect"], "native");
    assert_eq!(&snapshot(root)?, before, "MCP status changed the project");
    Ok(report)
}

fn check_surfaces(cli: &Cli, root: &Path) -> Result<()> {
    let out = cli.run(root, &["process", "--help"])?;
    assert!(out.status.success(), "{out:?}");
    let help = std::str::from_utf8(&out.stdout)?;
    let (_, commands) = help
        .split_once("Commands:")
        .context("missing CLI commands")?;
    let names: Vec<_> = commands
        .trim_start()
        .lines()
        .take_while(|line| !line.trim().is_empty())
        .filter_map(|line| line.split_whitespace().next())
        .collect();
    assert_eq!(names, ["status", "help"]);
    let list = rpc(root, "tools/list", json!({}))?;
    let names: Vec<_> = list["tools"]
        .as_array()
        .context("missing tools")?
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .filter(|n| n.starts_with("process_") || n.starts_with("template_compose"))
        .collect();
    assert_eq!(names, ["process_status"]);
    Ok(())
}

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-088#PROCESS-SCOPE")]
fn process_scope_after_flow_init_is_observation_only() -> Result<()> {
    let cli = Cli {
        exe: build_cli()?,
        user: UserScratch::new(),
    };
    let tmp = tempfile::tempdir()?;
    let registry_slot = tmp.path().join("registry/org.demo/starter/v1.0.0");
    fs::create_dir_all(&registry_slot)?;
    fs::write(registry_slot.join("vibe.toml"), FLOW)?;
    fs::write(registry_slot.join("desk.toml"), DESK)?;
    fs::write(registry_slot.join("template"), b"starter")?;
    let out = cli.run(
        tmp.path(),
        &[
            "init",
            "alpha",
            "--from-flow",
            PACKAGE,
            "--group",
            "org.fixture",
            "--offline",
            "--registry",
            "registry",
        ],
    )?;
    assert!(out.status.success(), "{out:?}");
    let root = tmp.path().join("alpha");
    let manifest = vibe_core::manifest::Manifest::read(root.join("vibe.toml"))?;
    let project = manifest.project.context("missing initialized project")?;
    assert_eq!(project.process.as_deref(), Some("desk"));
    assert!(root.join("vibe.lock").is_file());
    let slot = root
        .join(vibe_core::layout::current_vibedeps_root())
        .join("org.demo.starter/1.0.0");
    assert_eq!(fs::read(slot.join("desk.toml"))?, DESK.as_bytes());
    assert_eq!(fs::read(root.join("starter.txt"))?, b"starter");
    add_change(&root)?;
    let before = snapshot(&root)?;
    let collision = cli.run(&root, &["flow", "bootstrap", PACKAGE])?;
    assert_eq!(collision.status.code(), Some(1), "{collision:?}");
    assert!(collision.stdout.is_empty());
    assert_eq!(collision.stderr, b"target-exists: starter.txt\n");
    assert_eq!(snapshot(&root)?, before);

    let report = observe(&cli, &root, &before)?;
    assert_eq!(report["protocol"], "vibe-process-status/2");
    assert_eq!(report["process"], "desk");
    let intent =
        json!({"id":"intent","state":"done","skipped":false,"files":["intent.md"],"missing":[]});
    assert_eq!(report["artifacts"], json!([intent]));
    let gates = report["gates"]
        .as_array()
        .context("missing authored gates")?;
    assert_eq!(gates.len(), 1);
    assert_eq!(gates[0]["id"], "review");
    assert_eq!(gates[0]["kind"], "review-recorded");
    assert_eq!(gates[0]["status"], "unsatisfied");
    check_surfaces(&cli, &root)?;

    let plain = tempfile::tempdir()?;
    fs::write(
        plain.path().join("vibe.toml"),
        "[project]\ngroup='org.fixture'\nname='alpha'\nversion='1.0.0'\n",
    )?;
    add_change(plain.path())?;
    let builtin = observe(&cli, plain.path(), &snapshot(plain.path())?)?;
    assert_eq!(builtin["protocol"], "vibe-process-status/1");
    assert_eq!(builtin["process"], "native");
    assert!(builtin.get("gates").is_none());
    assert_eq!(
        builtin["artifacts"],
        json!([intent,
            {"id":"acceptance","state":"ready","skipped":false,"files":[],"missing":[]},
            {"id":"delta","state":"waiting","skipped":false,"files":[],"missing":["acceptance"]},
            {"id":"work","state":"waiting","skipped":false,"files":[],"missing":["acceptance"]}
        ])
    );
    Ok(())
}
