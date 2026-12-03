//! The CLI's exact bytes, including refusals, are the oracle for workflow tools.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-096#MCP-WORKFLOW-TOOLS");
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use vibe_mcp::{ServerContext, dispatch_one};

#[derive(Debug, PartialEq)]
enum Entry {
    Dir,
    File(Vec<u8>),
    Link(PathBuf),
}
fn snapshot(root: &Path) -> BTreeMap<PathBuf, Entry> {
    walkdir::WalkDir::new(root)
        .into_iter()
        .map(|item| {
            let e = item.unwrap();
            let v = if e.file_type().is_symlink() {
                Entry::Link(fs::read_link(e.path()).unwrap())
            } else if e.file_type().is_dir() {
                Entry::Dir
            } else {
                Entry::File(fs::read(e.path()).unwrap())
            };
            (e.path().strip_prefix(root).unwrap().to_owned(), v)
        })
        .collect()
}
struct Fixture {
    area: tempfile::TempDir,
    root: PathBuf,
    home: tempfile::TempDir,
}
impl Fixture {
    fn new() -> Self {
        let area = tempfile::tempdir().unwrap();
        let root = area.path().join("consumer");
        fs::create_dir(&root).unwrap();
        fs::write(area.path().join("sentinel"), b"not granted\n").unwrap();
        Self {
            area,
            root,
            home: tempfile::tempdir().unwrap(),
        }
    }
    fn cli(&self, args: &[&str], code: i32) -> Vec<u8> {
        let out = Command::new(env!("CARGO_BIN_EXE_vibe"))
            .current_dir(&self.root)
            .env("HOME", self.home.path())
            .env("VIBE_SETTINGS", self.home.path().join("settings"))
            .env("VIBE_NO_DEFAULT_REGISTRY", "1")
            .env_remove("VIBE_INVOKED_BY")
            .env_remove("VIBE_UNATTENDED")
            .args(["--json", "workflow"])
            .args(args)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(code), "{args:?}: {out:?}");
        out.stdout.strip_suffix(b"\n").unwrap().to_vec()
    }
    fn call(&self, verb: &str, args: Value) -> Value {
        let ctx = ServerContext::with_store_root(&self.root, self.home.path().join("store"));
        let request = json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":format!("workflow_{verb}"),"arguments":args}});
        let response: Value =
            serde_json::from_str(&dispatch_one(ctx, &request.to_string()).unwrap()).unwrap();
        response["result"].clone()
    }
    fn paired(&self, cli: &[&str], args: Value, refusal: Option<&str>) -> Value {
        // Both readers see the same inode identities; a successful read needs no restoration.
        let before = snapshot(self.area.path());
        let bytes = self.cli(cli, i32::from(refusal.is_some()));
        assert_eq!(
            before,
            snapshot(self.area.path()),
            "CLI wrote during {cli:?}"
        );
        let report: Value = serde_json::from_slice(&bytes).unwrap();
        let result = self.call(cli[0], args);
        assert_eq!(
            before,
            snapshot(self.area.path()),
            "MCP wrote during {cli:?}"
        );
        assert_eq!(result["isError"], refusal.is_some(), "{result}");
        assert_eq!(
            result["content"][0]["text"].as_str().unwrap().as_bytes(),
            bytes
        );
        assert_eq!(result["structuredContent"], report);
        if let Some(code) = refusal {
            assert_eq!(report["code"], code);
        }
        report
    }
    fn unsafe_call(&self, verb: &str, args: Value) {
        let before = snapshot(self.area.path());
        let result = self.call(verb, args);
        assert_eq!(result["isError"], true);
        assert_eq!(
            result["content"][0]["text"],
            r#"{"code":"WF-UNSAFE-PATH","details":null,"ok":false}"#
        );
        assert_eq!(
            result["structuredContent"],
            json!({"code":"WF-UNSAFE-PATH","details":null,"ok":false})
        );
        assert_eq!(before, snapshot(self.area.path()));
    }
    fn malformed(&self, verb: &str, args: Value, member: &str) {
        let before = snapshot(self.area.path());
        let result = self.call(verb, args);
        assert_eq!(result["isError"], true);
        assert!(result.get("structuredContent").is_none());
        assert!(
            result["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains(member),
            "{result}"
        );
        assert_eq!(before, snapshot(self.area.path()));
    }
    fn start(&self) -> String {
        fs::write(
            self.root.join("vibe.toml"),
            "[project]\ngroup='org.fixture'\nname='alpha'\nversion='1.0.0'\n",
        )
        .unwrap();
        fs::write(self.root.join(".gitignore"), ".vibe/\n").unwrap();
        for args in [
            &["init", "-q"][..],
            &["add", "."],
            &["commit", "-qm", "parity"],
        ] {
            let out = Command::new("git")
                .current_dir(&self.root)
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .env("GIT_CONFIG_GLOBAL", self.home.path().join("gitconfig"))
                .args([
                    "-c",
                    "commit.gpgsign=false",
                    "-c",
                    "user.name=Fixture",
                    "-c",
                    "user.email=test@example.invalid",
                ])
                .args(args)
                .output()
                .unwrap();
            assert!(out.status.success(), "{out:?}");
        }
        let v: Value = serde_json::from_slice(&self.cli(
            &["start", "--track", "bridge", "--creation-key", "parity"],
            0,
        ))
        .unwrap();
        v["session_id"].as_str().unwrap().into()
    }
}
#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-096#MCP-WORKFLOW-TOOLS")]
fn read_tools_match_cli_without_effects() {
    let f = Fixture::new();
    assert_eq!(
        f.paired(&["diagnose"], json!({}), None)["domains"][0]["level"],
        "unknown"
    );
    let id = f.start();
    let status = ["status", "--session", &id];
    let args = json!({"session":id});
    assert_eq!(f.paired(&status, args.clone(), None)["session_id"], id);
    let missing = vibe_workflow::state::session_id("missing").unwrap();
    f.paired(
        &["status", "--session", &missing],
        json!({"session":missing}),
        Some("WF-SESSION-NOT-FOUND"),
    );
    f.paired(&["slop"], json!({}), Some("WF-UNSUPPORTED-TRACK"));
    f.paired(
        &[
            "slop",
            "--auto-control",
            "advisory",
            "--baseline",
            "absent.json",
            "--scope",
            ".",
        ],
        json!({"auto_control":"advisory","baseline":"absent.json","scope":"."}),
        Some("WF-UNSUPPORTED-TRACK"),
    );
    let policy = f.root.join("vibevm/workflow.toml");
    fs::create_dir_all(policy.parent().unwrap()).unwrap();
    fs::write(&policy, "schema = [\n").unwrap();
    f.paired(&status, args.clone(), Some("WF-INVALID-STATE"));
    fs::remove_file(policy).unwrap();
    f.paired(
        &["status", "--session", "../sentinel"],
        json!({"session":"../sentinel"}),
        Some("WF-UNSAFE-PATH"),
    );
    f.unsafe_call("slop", json!({"baseline":"../sentinel"}));
    f.unsafe_call("slop", json!({"scope":"../sentinel"}));
    f.unsafe_call("status", json!({"session":id,"destination":f.area.path()}));
    for key in ["path", "project_root"] {
        f.unsafe_call("diagnose", json!({key:f.area.path()}));
        f.malformed("diagnose", json!({key:"."}), key);
    }
    for key in ["session_id", "json", "relay"] {
        f.malformed("status", json!({"session":id,key:true}), key);
    }
    f.malformed("slop", json!({"baseline":null}), "baseline");
    f.malformed("slop", json!({"auto_control":"strict"}), "auto_control");
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(f.area.path(), f.root.join("linked")).unwrap();
        f.unsafe_call("slop", json!({"scope":"linked"}));
        f.unsafe_call("slop", json!({"baseline":"linked/sentinel"}));
        f.paired(
            &["status", "--session", &id, "--destination", "linked"],
            json!({"session":id,"destination":"linked"}),
            Some("WF-UNSAFE-PATH"),
        );
    }
    let locator = f
        .root
        .join(format!(".vibe/workflow-local/{id}/locator.json"));
    let mut loc: Value = serde_json::from_slice(&fs::read(&locator).unwrap()).unwrap();
    loc["storage"] = "custom".into();
    loc["destination_id"] = json!(f.area.path());
    fs::write(locator, loc.to_string()).unwrap();
    f.paired(&status, args, Some("WF-UNSAFE-PATH"));
}
