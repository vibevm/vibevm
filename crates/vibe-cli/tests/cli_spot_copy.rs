//! Exercise spot copy through the public CLI and file-backed Telegram mock.
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Output,
};
use tempfile::{TempDir, tempdir};
use vibe_registry::spot::transport::FileMockTelegramTransport;
use vibe_test_support::UserScratch;

struct Fixture {
    root: TempDir,
    user: UserScratch,
    state_path: PathBuf,
    mock: FileMockTelegramTransport,
}

impl Fixture {
    fn new() -> Self {
        let root = tempdir().unwrap();
        let state_path = root.path().join("mock.json");
        let mock = FileMockTelegramTransport::new(&state_path);
        mock.with_state(|s| {
            s.add_user("author", "+501", "Author", "111", None);
            s.add_user("target", "+502", "Target", "222", None);
        })
        .unwrap();
        let f = Self {
            root,
            user: UserScratch::new(),
            state_path,
            mock,
        };
        for (name, input) in [("author", "+501\n111\n"), ("target", "+502\n222\n")] {
            let out = f.run(&["tg", "login", "--no-keyring", "--name", name], input);
            assert!(out.status.success(), "{}", diagnostics(&out));
        }
        f.json(&[
            "registry",
            "spot",
            "create",
            "source",
            "--title",
            "Source",
            "--account",
            "author",
            "--plain",
            "--json",
        ]);
        f.json(&[
            "registry",
            "spot",
            "create",
            "target",
            "--title",
            "Target",
            "--account",
            "target",
            "--json",
        ]);
        f
    }

    fn run(&self, args: &[&str], input: &str) -> Output {
        self.user
            .vibe()
            .current_dir(self.root.path())
            .env("HOME", &self.user.settings)
            .env("VIBE_SPOT_MOCK_STATE", &self.state_path)
            .env("NO_COLOR", "1")
            .env_remove("DISPLAY")
            .env_remove("WAYLAND_DISPLAY")
            .args(args)
            .write_stdin(input.as_bytes())
            .output()
            .unwrap()
    }

    fn json(&self, args: &[&str]) -> Value {
        let out = self.run(args, "");
        assert!(out.status.success(), "{args:?}: {}", diagnostics(&out));
        serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", diagnostics(&out)))
    }

    fn state(&self) -> Value {
        self.mock
            .with_state(|s| serde_json::to_value(s).unwrap())
            .unwrap()
    }

    fn info(&self, repo: &str) -> Value {
        self.json(&["registry", "spot", "info", repo, "--json"])
    }

    fn package(&self, name: &str) -> PathBuf {
        let path = self.root.path().join(name);
        fs::create_dir_all(path.join("vibevm/vibespecs/common")).unwrap();
        fs::write(path.join("vibe.toml"), format!("[package]\ngroup='org.demo'\nname='{name}'\nversion='1.0.0'\nkind='flow'\nlicense='UPL-1.0'\ndescription='copy fixture {name}'\n")).unwrap();
        fs::write(
            path.join("vibevm/vibespecs/common/DEMO.xml"),
            format!("<spec name='{name}'/>\n"),
        )
        .unwrap();
        path
    }

    fn seed(&self) -> (Vec<PathBuf>, Value) {
        let paths: Vec<_> = ["one", "two", "three", "four"]
            .into_iter()
            .map(|n| self.package(n))
            .collect();
        let report = self.json(&[
            "registry",
            "spot",
            "pkg",
            "publish",
            "source",
            p(&paths[0]),
            p(&paths[1]),
            p(&paths[2]),
            p(&paths[3]),
            "--delay-min-ms",
            "0",
            "--delay-max-ms",
            "0",
            "--json",
        ]);
        (paths, report)
    }

    fn copy(&self, source: &str, target: &str, coords: &[&str]) -> Output {
        let mut args = vec!["registry", "spot", "copy", source, target];
        args.extend_from_slice(coords);
        args.extend_from_slice(&["--delay-min-ms", "0", "--delay-max-ms", "0", "--json"]);
        self.run(&args, "")
    }
}

fn p(path: &Path) -> &str {
    path.to_str().unwrap()
}
fn diagnostics(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}
fn count(state: &Value, op: &str) -> usize {
    state["calls"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|v| v["op"] == op)
        .count()
}
fn no_writes(before: &Value, after: &Value) {
    assert_eq!(before["peers"], after["peers"]);
    assert_eq!(before["documents_b64"], after["documents_b64"]);
    assert_eq!(before["next_seq"], after["next_seq"]);
    for op in [
        "send_document",
        "send_text",
        "edit_message_document",
        "edit_message_caption",
        "delete_messages",
        "update_about",
    ] {
        assert_eq!(count(before, op), count(after, op), "{op}");
    }
}

#[test]
fn copies_only_selected_packages_across_accounts_with_one_meta_update() {
    let f = Fixture::new();
    let (paths, source) = f.seed();
    let before_info = f.info("target");
    let before = f.state();
    let out = f.copy(
        "source",
        "target",
        &["org.demo/one@1.0.0", "org.demo/three@1.0.0"],
    );
    assert!(out.status.success(), "{}", diagnostics(&out));
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["copied"].as_array().unwrap().len(), 2, "{report}");
    let after = f.state();
    let info = f.info("target");
    assert_eq!(info["package_count"], 2);
    assert_eq!(
        info["meta_generation"].as_u64().unwrap(),
        before_info["meta_generation"].as_u64().unwrap() + 1
    );
    assert_eq!(
        count(&after, "send_document") - count(&before, "send_document"),
        2
    );
    assert_eq!(
        count(&after, "edit_message_document") - count(&before, "edit_message_document"),
        1
    );
    for (name, path) in [("one", &paths[0]), ("three", &paths[2])] {
        let destination = f.root.path().join(format!("installed-{name}"));
        let out = f.run(
            &[
                "registry",
                "spot",
                "pkg",
                "install",
                "target",
                &format!("org.demo/{name}@1.0.0"),
                "--to",
                p(&destination),
            ],
            "",
        );
        assert!(out.status.success(), "{}", diagnostics(&out));
        assert_eq!(
            fs::read(destination.join("vibevm/vibespecs/common/DEMO.xml")).unwrap(),
            fs::read(path.join("vibevm/vibespecs/common/DEMO.xml")).unwrap()
        );
    }
    f.json(&["registry", "spot", "cache", "warm", "target", "--json"]);
    let inventory = f.json(&["registry", "spot", "cache", "inspect", "--json"]);
    let repo = inventory["repositories"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["repo_alias"] == "target")
        .unwrap();
    let entries = repo["cached_packages"].as_array().unwrap();
    assert_eq!(entries.len(), 2);
    for entry in entries {
        let name = entry["name"].as_str().unwrap();
        assert!(["one", "three"].contains(&name));
        let original = source["succeeded"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["name"] == name)
            .unwrap();
        let hash = entry["content_sha256"].as_str().unwrap();
        assert_eq!(hash.len(), 64);
        assert!(hash.bytes().all(|b| b.is_ascii_hexdigit()));
        assert_eq!(entry["content_sha256"], original["content_sha256"]);
    }
}

#[test]
fn same_repo_and_late_conflict_fail_without_remote_writes() {
    let f = Fixture::new();
    f.seed();
    let before = f.state();
    let out = f.copy("source", "source", &["org.demo/one@1.0.0"]);
    assert!(!out.status.success(), "{}", diagnostics(&out));
    no_writes(&before, &f.state());
    // A matching hash would be an idempotent skip. Seed the destination with
    // different content at the same coordinate to exercise the late conflict.
    let three = f.root.path().join("three");
    fs::write(
        three.join("vibevm/vibespecs/common/DEMO.xml"),
        "<different/>\n",
    )
    .unwrap();
    f.json(&[
        "registry",
        "spot",
        "pkg",
        "publish",
        "target",
        p(&three),
        "--json",
    ]);
    let before = f.state();
    let out = f.copy(
        "source",
        "target",
        &["org.demo/one@1.0.0", "org.demo/three@1.0.0"],
    );
    assert!(!out.status.success(), "{}", diagnostics(&out));
    no_writes(&before, &f.state());
}
