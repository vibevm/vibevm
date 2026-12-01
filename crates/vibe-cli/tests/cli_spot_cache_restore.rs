//! CLI disaster recovery exercises only the file-backed Telegram mock.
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

    fn ok(&self, args: &[&str]) -> Output {
        let out = self.run(args, "");
        assert!(out.status.success(), "{args:?}: {}", diagnostics(&out));
        out
    }

    fn json(&self, args: &[&str]) -> Value {
        let out = self.ok(args);
        serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", diagnostics(&out)))
    }

    fn state(&self) -> Value {
        self.mock
            .with_state(|s| serde_json::to_value(s).unwrap())
            .unwrap()
    }

    fn seed(&self, mode: &str) -> Vec<PathBuf> {
        self.json(&[
            "registry", "spot", "create", "source", "--title", "Source", mode, "--json",
        ]);
        let mut paths = Vec::new();
        for name in ["one", "two", "three"] {
            let path = self.root.path().join(name);
            fs::create_dir_all(path.join("vibevm/vibespecs/common")).unwrap();
            fs::write(path.join("vibe.toml"), format!("[package]\ngroup='org.demo'\nname='{name}'\nversion='1.0.0'\nkind='flow'\nlicense='UPL-1.0'\ndescription='restore fixture'\n")).unwrap();
            fs::write(
                path.join("vibevm/vibespecs/common/DEMO.xml"),
                format!("<spec name='{name}'/>\n"),
            )
            .unwrap();
            paths.push(path);
        }
        self.json(&[
            "registry",
            "spot",
            "pkg",
            "publish",
            "source",
            p(&paths[0]),
            p(&paths[1]),
            p(&paths[2]),
            "--delay-min-ms",
            "0",
            "--delay-max-ms",
            "0",
            "--json",
        ]);
        self.json(&["registry", "spot", "cache", "warm", "source", "--json"]);
        paths
    }

    fn restore(&self, alias: &str, account: &str) -> Output {
        self.run(
            &[
                "registry",
                "spot",
                "restore-from-cache",
                "source",
                "--alias",
                alias,
                "--title",
                "Recovered",
                "--account",
                account,
                "--plain",
                "--delay-min-ms",
                "0",
                "--delay-max-ms",
                "0",
                "--json",
            ],
            "",
        )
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
fn restore_cross_account_and_clone_same_account_from_warmed_cache() {
    for mode in ["--plain", "--raw"] {
        let f = Fixture::new();
        let packages = f.seed(mode);
        for (alias, account) in [("clone", "author"), ("migrated", "target")] {
            let before = f.state();
            let out = f.restore(alias, account);
            assert!(out.status.success(), "{}", diagnostics(&out));
            let report: Value = serde_json::from_slice(&out.stdout).unwrap();
            assert_eq!(report["new_alias"], alias);
            assert_eq!(report["target_account"], account);
            assert_eq!(report["restored_count"], 3);
            assert_eq!(report["skipped_missing"].as_array().unwrap().len(), 0);
            assert!(report["new_repo_id"].is_string());
            let after = f.state();
            assert!(count(&after, "send_document") >= count(&before, "send_document") + 3);
            let info = f.json(&["registry", "spot", "info", alias, "--json"]);
            assert_eq!(info["package_count"], 3);
            for (name, source) in ["one", "two", "three"].iter().zip(&packages) {
                let destination = f.root.path().join(format!("{alias}-{name}"));
                f.ok(&[
                    "registry",
                    "spot",
                    "pkg",
                    "install",
                    alias,
                    &format!("org.demo/{name}@1.0.0"),
                    "--to",
                    p(&destination),
                ]);
                assert_eq!(
                    fs::read(destination.join("vibevm/vibespecs/common/DEMO.xml")).unwrap(),
                    fs::read(source.join("vibevm/vibespecs/common/DEMO.xml")).unwrap()
                );
            }
        }
    }
}

#[test]
fn inspect_is_offline_and_alias_collision_has_no_remote_writes() {
    let f = Fixture::new();
    f.seed("--plain");
    let before = f.state();
    let inventory = f.json(&["registry", "spot", "cache", "inspect", "--json"]);
    assert!(inventory.to_string().contains("source"), "{inventory}");
    assert_eq!(before, f.state(), "inspection must not contact transport");
    let out = f.restore("source", "target");
    assert!(!out.status.success(), "{}", diagnostics(&out));
    no_writes(&before, &f.state());
}

fn packages(f: &Fixture) -> Vec<Value> {
    let inventory = f.json(&["registry", "spot", "cache", "inspect", "--json"]);
    let repo = inventory["repositories"]
        .as_array()
        .unwrap()
        .iter()
        .find(|repo| repo["repo_alias"] == "source")
        .unwrap();
    assert_eq!(repo["meta_entries_count"], 3);
    let entries = repo["cached_packages"].as_array().unwrap().clone();
    assert_eq!(entries.len(), 3);
    assert!(entries.iter().all(|v| v["local_archive_present"] == true));
    entries
}

fn archive(f: &Fixture, entry: &Value) -> PathBuf {
    f.user.settings.join("tg/cache/mirrors/blobs").join(format!(
        "{}.tar.gz",
        entry["content_sha256"].as_str().unwrap()
    ))
}

#[test]
fn corrupt_or_missing_cached_archive_fails_before_remote_writes() {
    for corrupt in [false, true] {
        let f = Fixture::new();
        f.seed("--plain");
        let entries = packages(&f);
        let path = archive(&f, &entries[0]);
        assert!(path.exists(), "{}", path.display());
        if corrupt {
            fs::write(&path, b"corrupt cached archive").unwrap();
        } else {
            // Remove all recoverable cached copies, not just the mirror envelope.
            let coord = format!(
                "{}/{}@{}",
                entries[0]["group"].as_str().unwrap(),
                entries[0]["name"].as_str().unwrap(),
                entries[0]["version"].as_str().unwrap()
            );
            f.json(&[
                "registry",
                "spot",
                "cache",
                "prune",
                "--repo",
                "source",
                "--package",
                &coord,
                "--yes",
                "--json",
            ]);
        }
        let before = f.state();
        let out = f.restore("recovery", "target");
        assert!(!out.status.success(), "{}", diagnostics(&out));
        no_writes(&before, &f.state());
    }
}

#[test]
fn prune_one_package_preserves_other_packages_and_meta_offline() {
    let f = Fixture::new();
    f.seed("--plain");
    let entries = packages(&f);
    let before = f.state();
    f.json(&[
        "registry",
        "spot",
        "cache",
        "prune",
        "--repo",
        "source",
        "--package",
        "org.demo/one@1.0.0",
        "--yes",
        "--json",
    ]);
    assert_eq!(before, f.state(), "prune must remain offline");
    let inventory = f.json(&["registry", "spot", "cache", "inspect", "--json"]);
    let repo = inventory["repositories"]
        .as_array()
        .unwrap()
        .iter()
        .find(|repo| repo["repo_alias"] == "source")
        .unwrap();
    assert_eq!(repo["meta_entries_count"], 3);
    let after = repo["cached_packages"].as_array().unwrap();
    for old in entries {
        let item = after
            .iter()
            .find(|item| item["name"] == old["name"])
            .unwrap();
        assert_eq!(
            item["local_archive_present"],
            old["name"] != "one",
            "{item}"
        );
    }
}
