use super::{
    common::app_registry::{AppRegistry, json},
    http::Server,
};
use serde_json::json;
use std::{fs, path::Path};
#[test]
fn upstream_documents_list_channels_artifacts_and_yanks() {
    let f = AppRegistry::new();
    let server = Server::new();
    let mut config = String::new();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vibevm/vibepacks");
    let host = format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH);
    let supported = [
        "linux-x86_64",
        "linux-aarch64",
        "macos-x86_64",
        "macos-aarch64",
        "windows-x86_64",
        "windows-aarch64",
    ]
    .contains(&host.as_str());
    if !supported {
        return;
    }
    for (coordinate, revision) in [
        ("org.vibevm.node/node", "1.2.0"),
        ("org.vibevm.python/cpython", "0.0.1"),
        ("org.vibevm.claude/claude-code", "0.0.3"),
        ("org.vibevm.hermes/hermes", "0.0.1"),
    ] {
        let path = format!("{coordinate}/v{revision}");
        let dir = f.registry().join(&path);
        fs::create_dir_all(&dir).unwrap();
        fs::copy(root.join(path).join("vibe.toml"), dir.join("vibe.toml")).unwrap();
    }
    for domain in [
        "registry.npmjs.org",
        "nodejs.org",
        "pypi.org",
        "raw.githubusercontent.com",
    ] {
        config.push_str(&format!(
            "[[remap]]\nprefix='https://{domain}/'\nurl='{}/{domain}/'\n",
            server.base
        ));
    }
    let remap = f.root.path().join("remap.toml");
    fs::write(&remap, config).unwrap();
    let list = |pkg: &str| {
        json(&f.app(
            &["app", "versions"],
            pkg,
            &["--json", "--remap", remap.to_str().unwrap()],
        ))
    };
    let os = match std::env::consts::OS {
        "macos" => "darwin",
        "windows" => "win32",
        _ => "linux",
    };
    let arch = if std::env::consts::ARCH == "aarch64" {
        "arm64"
    } else {
        "x64"
    };
    let dep = format!("@anthropic-ai/claude-code-{os}-{arch}");
    let npm = json!({"versions":{"2.1.2":{"optionalDependencies":{(dep):"2.1.2"}},"2.1.1":{}},"dist-tags":{"latest":"2.1.2"}});
    server.put(
        "/registry.npmjs.org/@anthropic-ai%2Fclaude-code",
        200,
        npm.to_string(),
        None,
    );
    let r = list("org.vibevm.claude/claude-code");
    let rows = &r["packages"][0]["versions"];
    assert_eq!(rows[0]["channels"], json!(["latest"]));
    assert_eq!(rows[0]["platform_available"], true);
    assert_eq!(rows[1]["platform_available"], false);
    let node = match os {
        "linux" => format!("linux-{arch}"),
        "darwin" => format!("osx-{arch}-tar"),
        _ => format!("win-{arch}-zip"),
    };
    server.put("/nodejs.org/dist/index.json",200,json!([{"version":"v24.2.0","files":[node],"lts":"Krypton"},{"version":"v24.1.0","files":[],"lts":false}]).to_string(),None);
    let r = list("org.vibevm.node/node");
    let rows = &r["packages"][0]["versions"];
    assert_eq!(rows[0]["platform_available"], true);
    assert_eq!(rows[1]["platform_available"], false);
    let suffix = match os {
        "linux" => format!("linux-24.04-{arch}.tar.gz"),
        "darwin" => format!("darwin-{arch}.tar.gz"),
        _ => format!("win32-{arch}.zip"),
    };
    server.put("/raw.githubusercontent.com/actions/python-versions/main/versions-manifest.json",200,json!([{"version":"3.13.3","files":[{"filename":format!("python-3.13.3-{suffix}")}]},{"version":"3.13.2","files":[]}]).to_string(),None);
    let r = list("org.vibevm.python/cpython");
    let rows = &r["packages"][0]["versions"];
    assert_eq!(rows[0]["platform_available"], true);
    assert_eq!(rows[1]["platform_available"], false);
    server.put("/pypi.org/simple/hermes-agent/",200,json!({"files":[{"filename":"hermes_agent-1.2-py3-none-any.whl","url":"https://example.invalid/a","hashes":{"sha256":"a".repeat(64)}},{"filename":"hermes_agent-1.1-cp311-cp311-linux_i686.whl"},{"filename":"hermes_agent-9.0-py3-none-any.whl","yanked":true}]}).to_string(),None);
    let r = list("org.vibevm.hermes/hermes");
    let rows = r["packages"][0]["versions"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["version"], "1.2.0");
    assert_eq!(rows[0]["platform_available"], true);
    assert_eq!(rows[1]["platform_available"], false);
    let static_dir = f.registry().join("org.example/static-tool/v0.0.1");
    fs::create_dir_all(&static_dir).unwrap();
    let template = fs::read_to_string(root.join("org.vibevm.pi/pi/v0.0.3/vibe.toml")).unwrap();
    let start = template.find("[template.versions]").unwrap();
    let end = template.find("[template.digests]").unwrap();
    let mut doc = template;
    doc.replace_range(
        start..end,
        "[template.versions]\nkind='list'\n[[template.versions.item]]\nversion='1.2.3'\n",
    );
    fs::write(
        static_dir.join("vibe.toml"),
        doc.replace("group = \"org.vibevm.pi\"", "group = \"org.example\"")
            .replace("name = \"pi\"", "name = \"static-tool\"")
            .replace("version = \"0.0.3\"", "version = \"0.0.1\""),
    )
    .unwrap();
    let hits = server.hits();
    let r = list("org.example/static-tool");
    assert_eq!(r["packages"][0]["versions"][0]["version"], "1.2.3");
    assert_eq!(hits, server.hits());
}
