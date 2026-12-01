mod common;

use common::UserScratch;
use serde_json::{Value, json};
use vibe_mcp::ServerContext;
use vibe_mcp::tools::{McpTool, ReadSpecMcpTool};

use std::{fs, path::Path};

const ADDRESS: &str = "spec://org.demo/host/common/OWN#commits";
const FILE: &str = "vibevm/vibespecs/common/OWN.md";

fn fixture() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    fs::write(
        root.path().join("vibe.toml"),
        "[project]\nname = \"host\"\ngroup = \"org.demo\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    fs::create_dir_all(root.path().join("vibevm/vibespecs/common")).unwrap();
    fs::write(root.path().join(FILE), "# Own {#root}\n\n## Commits {#commits}\n\nCOMMIT_RULES\n\n## Outer {#outer}\n\nOUTER_ONLY\n").unwrap();
    root
}

fn show(root: &Path, flags: &[&str]) -> String {
    let user = UserScratch::new();
    let out = user
        .vibe()
        .env_remove("VIBE_UNATTENDED")
        .env_remove("VIBE_INVOKED_BY")
        .args(flags)
        .args(["show", "section", ADDRESS, "--path"])
        .arg(root)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn plain_output_prints_origin_header_then_section_text() {
    let root = fixture();
    let out = show(root.path(), &[]);
    let (header, text) = out.split_once('\n').unwrap();
    assert!(header.starts_with(&format!(
        "--- {ADDRESS} (org.demo/host@0.1.0, {FILE}, authored, sha256:"
    )));
    assert!(header.ends_with(')'));
    assert!(text.contains("COMMIT_RULES"));
    assert!(!text.contains("OUTER_ONLY"));
    assert!(text.ends_with('\n'));
}

#[test]
fn json_output_carries_origin_fields() {
    let root = fixture();
    let doc: Value = serde_json::from_str(&show(root.path(), &["--json"])).unwrap();
    assert_eq!(doc["ok"], true);
    assert_eq!(doc["command"], "show section");
    assert_eq!(doc["address"], ADDRESS);
    assert_eq!(doc["package"], "org.demo/host");
    assert_eq!(doc["version"], "0.1.0");
    assert_eq!(doc["file"], FILE);
    assert_eq!(doc["format"], "markdown");
    assert_eq!(doc["disposition"], "authored");
    let sha = doc["sha256"].as_str().unwrap();
    assert_eq!(sha.len(), 64);
    assert!(
        sha.bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
    );
    assert!(doc["text"].as_str().unwrap().contains("COMMIT_RULES"));
}

#[test]
fn cli_json_equals_mcp_read_spec() {
    let root = fixture();
    let cli: Value = serde_json::from_str(&show(root.path(), &["--json"])).unwrap();
    let ctx =
        ServerContext::with_store_root(root.path().to_path_buf(), root.path().join("store-root"));
    let mcp = ReadSpecMcpTool
        .run(&json!({"address": ADDRESS}), &ctx)
        .unwrap();
    assert_eq!(&cli, mcp.structured());
}
