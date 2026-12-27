#![deny(unsafe_code)]
//! Native prompt discovery and retrieval over the same store as the CLI.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-096#MCP-NATIVE-PROMPTS");

use anyhow::{Context, Result};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use vibe_mcp::{ServerContext, dispatch_one};

fn success(output: Output) -> Result<Vec<u8>> {
    anyhow::ensure!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(output.stdout)
}

fn cargo() -> Command {
    let mut c = Command::new(env!("CARGO"));
    c.current_dir(env!("CARGO_MANIFEST_DIR"));
    c
}

fn build_cli(target: &Path) -> Result<PathBuf> {
    let out = success(
        cargo()
            .args([
                "build",
                "--offline",
                "-p",
                "vibe-cli",
                "--bin",
                "vibe",
                "--target-dir",
            ])
            .arg(target)
            .arg("--message-format=json")
            .output()?,
    )?;
    for line in std::str::from_utf8(&out)?.lines() {
        let msg: Value = serde_json::from_str(line)?;
        if msg["reason"] == "compiler-artifact"
            && msg["target"]["name"] == "vibe"
            && let Some(path) = msg["executable"].as_str()
        {
            assert!(Path::new(path).starts_with(target));
            return Ok(path.into());
        }
    }
    anyhow::bail!("Cargo did not report a vibe executable")
}

#[derive(Debug, PartialEq)]
enum Entry {
    Dir,
    File(Vec<u8>),
    Link(PathBuf),
}
type Tree = BTreeMap<PathBuf, Entry>;
fn snapshot(root: &Path) -> Result<Tree> {
    let mut tree = Tree::new();
    let mut dirs = vec![root.to_owned()];
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            let ty = entry.file_type()?;
            let node = if ty.is_symlink() {
                Entry::Link(fs::read_link(&path)?)
            } else if ty.is_dir() {
                dirs.push(path.clone());
                Entry::Dir
            } else if ty.is_file() {
                Entry::File(fs::read(&path)?)
            } else {
                anyhow::bail!("unexpected file kind: {path:?}")
            };
            tree.insert(path.strip_prefix(root)?.into(), node);
        }
    }
    Ok(tree)
}

struct Picker {
    roots: PathBuf,
    request: u64,
}
impl Picker {
    fn rpc(&mut self, ctx: ServerContext, method: &str, params: Value) -> Result<Value> {
        self.request += 1;
        let req = json!({"jsonrpc":"2.0","id":self.request,"method":method,"params":params});
        let before = snapshot(&self.roots)?;
        let response = dispatch_one(ctx, &req.to_string())?;
        assert_eq!(snapshot(&self.roots)?, before, "{req}");
        let mut v: Value = serde_json::from_str(&response)?;
        let obj = v.as_object_mut().context("JSON-RPC response object")?;
        assert_eq!(obj.remove("id"), Some(self.request.into()));
        assert_eq!(obj.remove("jsonrpc"), Some("2.0".into()));
        assert_ne!(obj.contains_key("result"), obj.contains_key("error"));
        Ok(v)
    }
}

fn consumer(root: &Path, yolo: bool) -> Result<()> {
    fs::create_dir_all(root.join("vibevm/workflows"))?;
    fs::create_dir_all(root.join("custom-sessions"))?;
    fs::write(
        root.join("vibe.toml"),
        "[project]\ngroup='org.fixture'\nname='native'\nversion='1.0.0'\n",
    )?;
    fs::write(root.join(".gitignore"), ".vibe/\n")?;
    fs::write(root.join("vibevm/workflows/sentinel"), "shared namespace")?;
    if yolo {
        fs::write(
            root.join("vibevm/workflow.toml"),
            "schema=1\ncontrol_level='yolo'\nallow_yolo_override=true\n",
        )?;
    }
    for args in [
        vec!["init", "-q"],
        vec!["add", "."],
        vec![
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-qm",
            "fixture",
        ],
    ] {
        success(
            Command::new("git")
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .env("GIT_CONFIG_GLOBAL", root.join(".git/no-global-config"))
                .current_dir(root)
                .args(args)
                .output()?,
        )?;
    }
    Ok(())
}

fn workflow(cli: &Path, root: &Path, args: &[&str]) -> Result<Value> {
    let home = root.parent().context("fixture parent")?.join("home");
    let out = Command::new(cli)
        .current_dir(root)
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("VIBE_SETTINGS", home.join("settings"))
        .env("VIBE_NO_DEFAULT_REGISTRY", "1")
        .env("VIBE_AGENT_RELAY", "1")
        .env_remove("VIBEVM_INSTALL_ROOT")
        .args(["--json", "workflow"])
        .args(args)
        .output()?;
    Ok(serde_json::from_slice(&success(out)?)?)
}

fn params(session: &str, step: &str) -> Value {
    json!({"name":"workflow_step","arguments":{"session_id":session,"step_id":step}})
}
fn not_found() -> Value {
    json!({"error":{"code":-32000,"message":"Workflow prompt not found","data":{"code":"WF-PROMPT-NOT-FOUND"}}})
}
fn issued(prompt: &Value) -> Value {
    for field in ["read_files", "write_area", "expected_evidence"] {
        assert!(prompt[field].is_array());
    }
    json!({"result":{"description":prompt["title"],"messages":[{"role":"user","content":{"type":"text","text":prompt.to_string()}}]}})
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-096#MCP-NATIVE-PROMPTS")]
fn native_prompt_picker_is_read_only() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let fresh = if let Some(target) = std::env::var_os("CARGO_TARGET_DIR") {
        tempfile::tempdir_in(target)?
    } else {
        // A fresh CLI build can exceed the quota of a memory-backed temporary directory.
        tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?
    };
    let cli = build_cli(&fresh.path().canonicalize()?)?;
    let roots = temp.path();
    let root = roots.join("consumer");
    let empty = roots.join("empty");
    let outside = roots.join("outside");
    fs::create_dir(&empty)?;
    fs::create_dir(&outside)?;
    fs::create_dir(roots.join("home"))?;
    fs::write(outside.join("sentinel"), b"not granted")?;
    consumer(&root, false)?;
    let mut picker = Picker {
        roots: roots.into(),
        request: 0,
    };
    let ctx = || ServerContext::new(&root);
    let listed = json!({"result":{"prompts":[{"name":"workflow_step","description":"Read the currently issued workflow step.","arguments":[{"name":"session_id","required":true},{"name":"step_id","required":true}]}]}});
    assert_eq!(
        picker.rpc(ServerContext::new(&empty), "prompts/list", json!({}))?,
        listed
    );
    let start = workflow(
        &cli,
        &root,
        &["start", "--track", "bridge", "--creation-key", "private"],
    )?;
    let id = start["session_id"].as_str().context("session ID")?;
    let step = start["step_id"].as_str().context("step ID")?;
    let next = workflow(&cli, &root, &["next", "--session", id, "--relay"])?;
    assert_eq!(start["prompt"], next["prompt"]);
    let get = params(id, step);
    let init = picker.rpc(ctx(), "initialize", json!({}))?;
    assert_eq!(
        init["result"]["capabilities"],
        json!({"tools":{"listChanged":false},"prompts":{"listChanged":false}})
    );
    assert_eq!(init["result"]["protocolVersion"], "2024-11-05");
    assert_eq!(picker.rpc(ctx(), "initialize", json!({}))?, init);
    for _ in 0..2 {
        assert_eq!(picker.rpc(ctx(), "prompts/list", json!({}))?, listed);
        assert_eq!(
            picker.rpc(ctx(), "prompts/get", get.clone())?,
            issued(&next["prompt"])
        );
    }
    assert_eq!(
        picker.rpc(ServerContext::new(&empty), "prompts/get", get.clone())?,
        not_found()
    );
    for miss in [
        json!({"name":"unknown","arguments":1}),
        params(&vibe_workflow::state::session_id("missing")?, step),
        params(id, &step[..step.len() - 1]),
        params("../outside", step),
    ] {
        assert_eq!(picker.rpc(ctx(), "prompts/get", miss)?, not_found());
    }
    for args in [
        json!({"step_id":step}),
        json!({"session_id":id}),
        json!({"session_id":id,"step_id":7}),
        json!({"session_id":false,"step_id":step}),
        json!({"session_id":id,"step_id":step,"destination":"../outside"}),
    ] {
        assert_eq!(
            picker.rpc(
                ctx(),
                "prompts/get",
                json!({"name":"workflow_step","arguments":args})
            )?,
            json!({"error":{"code":-32602,"message":"Invalid params: workflow_step requires string session_id and step_id"}})
        );
    }
    // Pending publication masks the previously issued instruction, even if the
    // committed workflow still has that exact prompt in its generation.
    let pause = workflow(
        &cli,
        &root,
        &[
            "move",
            "--session",
            id,
            "--step",
            step,
            "--issued-generation",
            &next["generation"].to_string(),
            "--to",
            "shared",
        ],
    )?;
    assert_eq!(pause["outcome"], "awaiting-owner");
    assert_eq!(picker.rpc(ctx(), "prompts/get", get)?, not_found());

    let custom = roots.join("custom-consumer");
    consumer(&custom, true)?;
    let dest = custom.join("custom-sessions");
    let path = dest.to_str().context("custom path")?;
    let start = workflow(
        &cli,
        &custom,
        &[
            "start",
            "--track",
            "bridge",
            "--creation-key",
            "custom",
            "--storage",
            "custom",
            "--destination",
            path,
        ],
    )?;
    let id = start["session_id"].as_str().context("custom ID")?;
    let next = workflow(
        &cli,
        &custom,
        &["next", "--session", id, "--destination", path],
    )?;
    let get = params(id, next["step_id"].as_str().context("custom step")?);
    let ctx = || ServerContext::new(&custom);
    assert_eq!(picker.rpc(ctx(), "prompts/get", get.clone())?, not_found());
    assert_eq!(
        picker.rpc(
            ctx().with_workflow_destination(&dest)?,
            "prompts/get",
            get.clone()
        )?,
        issued(&next["prompt"])
    );
    assert!(ctx().with_workflow_destination(&outside).is_err());
    #[cfg(unix)]
    {
        let held = ctx().with_workflow_destination(&dest)?;
        fs::rename(&dest, custom.join("old-destination"))?;
        std::os::unix::fs::symlink(&outside, &dest)?;
        assert_eq!(picker.rpc(held, "prompts/get", get)?, not_found());
        assert!(ctx().with_workflow_destination(&dest).is_err());
    }
    Ok(())
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-CRATE-LAYERING")]
fn workflow_crate_is_below_both_adapters() -> Result<()> {
    let bytes = success(
        cargo()
            .args([
                "metadata",
                "--format-version",
                "1",
                "--offline",
                "--no-deps",
            ])
            .output()?,
    )?;
    let meta: Value = serde_json::from_slice(&bytes)?;
    let packages = meta["packages"].as_array().context("workspace packages")?;
    let deps = |name| -> Result<Vec<&str>> {
        let p = packages
            .iter()
            .find(|p| p["name"] == name)
            .context("workspace package")?;
        p["dependencies"]
            .as_array()
            .context("dependencies")?
            .iter()
            .filter(|d| d["kind"] != "dev")
            .map(|d| d["name"].as_str().context("dependency name"))
            .collect()
    };
    for adapter in ["vibe-cli", "vibe-mcp"] {
        assert!(deps(adapter)?.contains(&"vibe-workflow"));
    }
    let mut todo = vec!["vibe-workflow"];
    let mut seen = std::collections::BTreeSet::new();
    while let Some(name) = todo.pop() {
        if !seen.insert(name) {
            continue;
        }
        for dep in deps(name)? {
            assert!(
                !matches!(dep, "vibe-mcp" | "vibe-cli"),
                "reverse edge {name} -> {dep}"
            );
            if packages.iter().any(|p| p["name"] == dep) {
                todo.push(dep);
            }
        }
    }
    Ok(())
}
