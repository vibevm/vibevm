use super::common::app_registry::{AppRegistry, failed, json, ok};
use super::http::Server;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{fs, path::Path, process::Command};
const FIRST: &str = "/api/repos/earendil-works/pi/releases";
const PI: &str = "org.vibevm.pi/pi";
const ASSET: &str = "pi-linux-x64.tar.gz";
fn tag(v: &str, asset: bool) -> Value {
    json!({"tag_name":v,"assets":if asset{vec![json!({"name":ASSET})]}else{vec![]}})
}
fn setup(f: &AppRegistry, s: &Server) {
    let dir = f.registry().join(format!("{PI}/v0.0.3"));
    fs::create_dir_all(&dir).unwrap();
    fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../vibevm/vibepacks/org.vibevm.pi/pi/v0.0.3/vibe.toml"),
        dir.join("vibe.toml"),
    )
    .unwrap();
    fs::write(f.root.path().join("remap.toml"),format!("[[remap]]\nprefix='https://api.github.com/'\nurl='{}/api/'\n[[remap]]\nprefix='https://github.com/earendil-works/pi/releases/download/'\nurl='{}/dist/'\n",s.base,s.base)).unwrap();
}
fn run(f: &AppRegistry, verb: &[&str], pkg: &str, flags: &[&str]) -> std::process::Output {
    let reg = f.registry();
    let remap = f.root.path().join("remap.toml");
    let mut a = verb.to_vec();
    a.extend([
        pkg,
        "--registry",
        reg.to_str().unwrap(),
        "--remap",
        remap.to_str().unwrap(),
    ]);
    a.extend(flags);
    let mut c = f.user.vibe();
    c.current_dir(f.root.path()).env("HOME", f.home());
    for var in [
        "HTTPS_PROXY",
        "HTTP_PROXY",
        "ALL_PROXY",
        "https_proxy",
        "http_proxy",
        "all_proxy",
    ] {
        c.env(var, "http://127.0.0.1:1");
    }
    c.env("NO_PROXY", "127.0.0.1")
        .env("no_proxy", "127.0.0.1")
        .args(a)
        .output()
        .unwrap()
}
fn archive(root: &Path, v: &str) -> Vec<u8> {
    let dir = root.join(v);
    fs::create_dir_all(dir.join("pi")).unwrap();
    fs::write(dir.join("pi/pi"), v).unwrap();
    let path = dir.join("archive.tgz");
    assert!(
        Command::new("tar")
            .arg("-czf")
            .arg(&path)
            .arg("-C")
            .arg(&dir)
            .arg("pi")
            .status()
            .unwrap()
            .success()
    );
    fs::read(path).unwrap()
}
#[test]
fn pi_pagination_refresh_install_and_refusals() {
    let f = AppRegistry::new();
    let s = Server::new();
    setup(&f, &s);
    let listing = |flags: &[&str]| run(&f, &["app", "versions"], PI, flags);
    for flag in ["--offline", "--no-refresh"] {
        assert!(failed(&listing(&[flag])).contains("cache"));
    }
    ok(&listing(&["--installed"]));
    assert!(s.hits().is_empty());
    s.put(
        FIRST,
        200,
        json!([tag("sdk-v1.0.0", false), tag("pi-sdk-v2.0.0", false)]).to_string(),
        Some("/p2"),
    );
    s.put(
        "/p2",
        200,
        json!([tag("v1.6.2", true), tag("v1.6.1", false)]).to_string(),
        Some("/p3"),
    );
    s.put(
        "/p3",
        200,
        json!([
            tag("v1.6.1", false),
            tag("v1.6.0", true),
            tag("v1.5.9", true)
        ])
        .to_string(),
        None,
    );
    let report = json(&listing(&["--limit", "1", "--json"]));
    let p = &report["packages"][0];
    assert_eq!(p["versions"][0]["version"], "1.6.2");
    assert_eq!(p["has_more"], true);
    assert_eq!(s.hits(), [FIRST, "/p2"]);
    let report = json(&listing(&["--all", "--json"]));
    let rows = report["packages"][0]["versions"].as_array().unwrap();
    assert_eq!(
        rows.iter()
            .map(|r| r["version"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["1.6.2", "1.6.1", "1.6.0"]
    );
    assert_eq!(rows[0]["platform_available"], true);
    assert_eq!(rows[1]["platform_available"], false);
    assert!(s.hits().iter().any(|p| p == "/p3"));
    let before = s.hits();
    fs::write(
        f.settings().join("config.toml"),
        "[template]\nrefresh='cache'\n",
    )
    .unwrap();
    ok(&listing(&["--all"]));
    ok(&listing(&["--no-refresh"]));
    assert_eq!(s.hits(), before);
    ok(&listing(&["--refresh", "--all"]));
    assert!(s.hits().len() > before.len());
    fs::write(f.settings().join("config.toml"), "").unwrap();
    s.put(
        FIRST,
        200,
        json!([tag("v1.6.3", true)]).to_string(),
        Some("/p2"),
    );
    let report = json(&listing(&["--json"]));
    assert_eq!(report["packages"][0]["versions"][0]["version"], "1.6.3");
    for (v, bad) in [("1.6.3", false), ("1.6.4", true)] {
        s.put(
            FIRST,
            200,
            json!([tag(&format!("v{v}"), true)]).to_string(),
            None,
        );
        let mut bytes = archive(f.root.path(), v);
        let hash = format!("{:x}", Sha256::digest(&bytes));
        if bad {
            bytes.push(1);
        }
        let sums = [
            ASSET,
            "pi-darwin-x64.tar.gz",
            "pi-darwin-arm64.tar.gz",
            "pi-windows-x64.zip",
        ]
        .map(|n| format!("{hash}  {n}\n"))
        .concat();
        s.put(&format!("/dist/v{v}/SHA256SUMS"), 200, sums, None);
        let path = format!("/dist/v{v}/{ASSET}");
        s.put(&path, 200, bytes, None);
        let key = format!("{PI}@{v}");
        let result = run(
            &f,
            &["install", "-g"],
            &format!("{PI}@={v}"),
            &["--assume-yes", "--refresh"],
        );
        if bad {
            let err = failed(&result);
            assert!(err.contains("does not match its declared sha256"), "{err}");
            assert!(f.listed(&key).is_null());
        } else {
            ok(&result);
            let row = f.listed(&key);
            assert_eq!(
                fs::read_to_string(Path::new(row["app_root"].as_str().unwrap()).join("pi"))
                    .unwrap(),
                v
            );
        }
        assert!(s.hits().contains(&path));
    }
    s.put(
        FIRST,
        200,
        json!([tag("v1.6.4", true)]).to_string(),
        Some("/p2"),
    );
    s.put("/p2", 429, "rate limit", None);
    let report = json(&listing(&["--all", "--json"]));
    let p = &report["packages"][0];
    assert_eq!(p["partial"], true);
    assert!(p["partial_reason"].as_str().unwrap().contains("429"));
    assert_eq!(p["versions"][0]["version"], "1.6.4");
    let before = s.hits();
    let text = ok(&listing(&["--offline", "--all"]));
    assert!(
        text.contains("2+") && text.contains("partial result:"),
        "{text}"
    );
    assert_eq!(s.hits(), before);
}
