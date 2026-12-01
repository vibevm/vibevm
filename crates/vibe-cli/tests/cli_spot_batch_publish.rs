//! Batch publishing through the public CLI stays local to the file-backed Telegram mock.
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    process::Output,
};
use tempfile::{TempDir, tempdir};
use vibe_registry::spot::{transport::FileMockTelegramTransport, wire::render_default_cover};
use vibe_test_support::UserScratch;

struct Fixture {
    root: TempDir,
    user: UserScratch,
    state: PathBuf,
    mock: FileMockTelegramTransport,
}

impl Fixture {
    fn new() -> Self {
        let root = tempdir().unwrap();
        let state = root.path().join("mock.json");
        let mock = FileMockTelegramTransport::new(&state);
        mock.with_state(|s| s.add_user("author", "+501", "Author", "111", None))
            .unwrap();
        let fixture = Self {
            root,
            user: UserScratch::new(),
            state,
            mock,
        };
        let login = fixture.run(&["tg", "login", "--no-keyring"], "+501\n111\n");
        assert!(login.status.success(), "{}", diagnostics(&login));
        fixture
    }

    fn run(&self, args: &[&str], input: &str) -> Output {
        self.user
            .vibe()
            .current_dir(self.root.path())
            .env("HOME", &self.user.settings)
            .env("VIBE_SPOT_MOCK_STATE", &self.state)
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

    fn create(&self, mode: Option<&str>) -> String {
        let mut args = vec![
            "registry", "spot", "create", "demo", "--title", "Batch", "--json",
        ];
        if let Some(mode) = mode {
            args.push(mode);
        }
        self.json(&args)["peer_id"].as_str().unwrap().to_owned()
    }

    fn package(&self, name: &str) -> PathBuf {
        let path = self.root.path().join("manifest").join(name);
        fs::create_dir_all(path.join("vibevm/vibespecs/common")).unwrap();
        fs::write(
            path.join("vibe.toml"),
            format!(
                "[package]\ngroup='org.demo'\nname='{name}'\nversion='1.0.0'\nkind='flow'\nlicense='UPL-1.0'\ndescription='batch fixture'\n"
            ),
        )
        .unwrap();
        fs::write(path.join("vibevm/vibespecs/common/DEMO.xml"), "<spec/>\n").unwrap();
        path
    }

    fn batch_file(&self, items: Value) -> PathBuf {
        let path = self.root.path().join("manifest/batch.json");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, serde_json::to_vec(&json!({"items":items})).unwrap()).unwrap();
        path
    }

    fn state(&self) -> Value {
        self.mock
            .with_state(|s| serde_json::to_value(s).unwrap())
            .unwrap()
    }

    fn info(&self) -> Value {
        self.json(&["registry", "spot", "info", "demo", "--json"])
    }

    fn publish(&self, path: &Path) -> Value {
        self.json(&[
            "registry",
            "spot",
            "pkg",
            "publish",
            "demo",
            path.to_str().unwrap(),
            "--json",
        ])
    }

    fn batch(&self, path: &Path, new_meta: bool) -> Value {
        let mut args = vec![
            "registry",
            "spot",
            "pkg",
            "publish-batch",
            "demo",
            "--batch-file",
            path.to_str().unwrap(),
            "--delay-min-ms",
            "0",
            "--delay-max-ms",
            "0",
            "--json",
        ];
        if new_meta {
            args.push("--new-meta");
        }
        self.json(&args)
    }
}

fn diagnostics(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn str_path(path: &Path) -> &str {
    path.to_str().unwrap()
}

fn keys(value: &Value) -> BTreeSet<&str> {
    value
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect()
}

fn write_count(state: &Value, operation: &str) -> usize {
    state["calls"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|call| call["op"] == operation)
        .count()
}

fn assert_no_remote_writes(before: &Value, after: &Value) {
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
        assert_eq!(write_count(before, op), write_count(after, op), "{op}");
    }
}

fn assert_batch(report: &Value, names: &[&str]) {
    assert_eq!(report["repo"], "demo");
    assert!(report["meta_generation"].is_u64(), "{report}");
    assert!(report["meta_msg_id"].is_u64(), "{report}");
    assert_eq!(report["failed"], json!([]));
    assert_eq!(report["cleanup_errors"], json!([]));
    let successes = report["succeeded"].as_array().unwrap();
    assert_eq!(successes.len(), names.len());
    for (i, (item, name)) in successes.iter().zip(names).enumerate() {
        assert_eq!(item["index"], i + 1);
        assert_eq!(item["group"], "org.demo");
        assert_eq!(item["name"], *name);
        assert_eq!(item["version"], "1.0.0");
        assert_eq!(item["part_msg_ids"].as_array().unwrap().len(), 1);
        assert!(item["pub_id"].is_string());
        assert!(item["content_sha256"].is_string());
    }
}

#[test]
fn single_path_preserves_exact_json_keys_and_replacement_behavior() {
    let f = Fixture::new();
    f.create(Some("--plain"));
    let path = f.package("single");
    let first = f.publish(&path);
    let expected = [
        "repo",
        "pub_id",
        "group",
        "name",
        "version",
        "replaced",
        "deleted_old_msg_ids",
        "old_delete_error",
        "parts",
        "meta_generation",
        "meta_reused",
        "meta_msg_id",
        "content_sha256",
    ]
    .into_iter()
    .collect();
    assert_eq!(keys(&first), expected);
    assert_eq!(first["name"], "single");
    assert_eq!(first["parts"], 1);
    assert_eq!(first["replaced"], false);
    assert_eq!(first["deleted_old_msg_ids"], json!([]));
    assert!(first["old_delete_error"].is_null());
    fs::write(
        path.join("vibevm/vibespecs/common/DEMO.xml"),
        "<changed/>\n",
    )
    .unwrap();
    let second = f.json(&[
        "registry",
        "spot",
        "pkg",
        "publish",
        "demo",
        str_path(&path),
        "--replace",
        "--delete-old",
        "--json",
    ]);
    assert_eq!(keys(&second), keys(&first));
    assert_eq!(second["replaced"], true);
    assert_eq!(second["deleted_old_msg_ids"].as_array().unwrap().len(), 1);
    assert_eq!(second["meta_reused"], true);
    assert_eq!(second["meta_msg_id"], first["meta_msg_id"]);
    assert_eq!(
        second["meta_generation"].as_u64().unwrap(),
        first["meta_generation"].as_u64().unwrap() + 1
    );
}

#[test]
fn multiple_paths_publish_three_items_with_one_meta_update_plain_and_encrypted() {
    for mode in [Some("--plain"), None] {
        let f = Fixture::new();
        f.create(mode);
        let paths = [f.package("one"), f.package("two"), f.package("three")];
        let before_info = f.info();
        let before = f.state();
        let report = f.json(&[
            "registry",
            "spot",
            "pkg",
            "publish",
            "demo",
            str_path(&paths[0]),
            str_path(&paths[1]),
            str_path(&paths[2]),
            "--delay-min-ms",
            "0",
            "--delay-max-ms",
            "0",
            "--json",
        ]);
        assert_batch(&report, &["one", "two", "three"]);
        assert_eq!(report["deleted_old_msg_ids"], json!([]));
        let after = f.state();
        let info = f.info();
        assert_eq!(info["package_count"], 3);
        assert_eq!(info["meta_generation"], report["meta_generation"]);
        assert_eq!(
            info["meta_generation"].as_u64().unwrap(),
            before_info["meta_generation"].as_u64().unwrap() + 1
        );
        assert_eq!(report["meta_msg_id"], before_info["meta_msg_id"]);
        assert_eq!(
            write_count(&after, "send_document") - write_count(&before, "send_document"),
            3
        );
        assert_eq!(
            write_count(&after, "edit_message_document")
                - write_count(&before, "edit_message_document"),
            1
        );
        for (name, path) in ["one", "two", "three"].into_iter().zip(&paths) {
            let dest = f.root.path().join(format!("installed-{name}"));
            f.ok(&[
                "registry",
                "spot",
                "pkg",
                "install",
                "demo",
                &format!("org.demo/{name}@1.0.0"),
                "--to",
                str_path(&dest),
            ]);
            assert_eq!(
                fs::read(dest.join("vibevm/vibespecs/common/DEMO.xml")).unwrap(),
                fs::read(path.join("vibevm/vibespecs/common/DEMO.xml")).unwrap()
            );
        }
    }
}

#[test]
fn batch_file_resolves_relative_paths_and_keeps_item_options_distinct() {
    let f = Fixture::new();
    let peer = f.create(Some("--raw"));
    let first = f.package("first");
    f.package("second");
    let seed = f.publish(&first);
    fs::write(
        first.join("vibevm/vibespecs/common/DEMO.xml"),
        "<replaced/>\n",
    )
    .unwrap();
    let manifest_dir = f.root.path().join("manifest");
    fs::write(
        manifest_dir.join("cover.png"),
        render_default_cover(&["Batch cover"]).unwrap(),
    )
    .unwrap();
    fs::write(manifest_dir.join("caption.md"), "**First release**").unwrap();
    let file = f.batch_file(json!([
        {"package_dir":"first", "filename":"First.zip", "cover":"cover.png", "message_file":"caption.md", "replace":true, "delete_old":true, "zip":true},
        {"package_dir":"second", "filename":"Second.tar.gz", "description":"Second release"}
    ]));
    let before = f.state();
    let report = f.batch(&file, true);
    assert_batch(&report, &["first", "second"]);
    assert_eq!(report["succeeded"][0]["replaced_existing"], true);
    assert_eq!(report["succeeded"][1]["replaced_existing"], false);
    assert_eq!(report["deleted_old_msg_ids"].as_array().unwrap().len(), 1);
    assert_ne!(report["meta_msg_id"], seed["meta_msg_id"]);
    assert_eq!(
        report["meta_generation"].as_u64().unwrap(),
        seed["meta_generation"].as_u64().unwrap() + 1
    );
    let state = f.state();
    assert_eq!(
        write_count(&state, "send_document") - write_count(&before, "send_document"),
        3
    );
    assert_eq!(
        write_count(&state, "edit_message_document"),
        write_count(&before, "edit_message_document")
    );
    let messages = state["peers"][&peer]["messages"].as_array().unwrap();
    for (filename, caption, prefix, thumbnail) in [
        ("First.zip", "First release", &b"PK\x03\x04"[..], true),
        ("Second.tar.gz", "Second release", &b"\x1f\x8b"[..], false),
    ] {
        let post = messages
            .iter()
            .find(|m| m["document"]["filename"] == filename)
            .unwrap();
        assert_eq!(post["deleted"], false);
        assert!(post["text"].as_str().unwrap().contains(caption), "{post}");
        if thumbnail {
            assert!(post["thumbnail_bytes_len"].as_u64().unwrap() > 0);
            assert!(!post["entities"].as_array().unwrap().is_empty());
        } else {
            assert!(post["thumbnail_bytes_len"].is_null());
            assert!(
                post.get("entities")
                    .is_none_or(|v| v.as_array().unwrap().is_empty())
            );
        }
        let doc = post["document"]["doc_id"].as_str().unwrap();
        let bytes = STANDARD
            .decode(state["documents_b64"][doc].as_str().unwrap())
            .unwrap();
        assert!(bytes.starts_with(prefix), "{filename}");
    }
    let deleted = report["deleted_old_msg_ids"][0].as_u64().unwrap();
    assert!(
        messages
            .iter()
            .any(|m| m["shared_msg_id"] == deleted && m["deleted"] == true)
    );
    let info = f.info();
    assert_eq!(info["package_count"], 2);
    assert_eq!(info["meta_generation"], report["meta_generation"]);
    assert_eq!(info["meta_msg_id"], report["meta_msg_id"]);
}

#[test]
fn invalid_late_items_leave_remote_messages_and_documents_unchanged() {
    let f = Fixture::new();
    f.create(Some("--plain"));
    let valid = f.package("valid");
    let invalid = f.package("invalid");
    fs::write(invalid.join("vibe.toml"), "not valid toml [").unwrap();
    let before = f.state();
    let out = f.run(
        &[
            "registry",
            "spot",
            "pkg",
            "publish",
            "demo",
            str_path(&valid),
            str_path(&invalid),
            "--delay-min-ms",
            "0",
            "--delay-max-ms",
            "0",
            "--json",
        ],
        "",
    );
    assert!(!out.status.success(), "{}", diagnostics(&out));
    assert_no_remote_writes(&before, &f.state());
    f.package("invalid");
    for item in [
        json!({"package_dir":"invalid", "cover":"missing.png"}),
        json!({"package_dir":"invalid", "filename":"../escape.png"}),
        json!({"package_dir":"valid"}),
    ] {
        let file = f.batch_file(json!([{"package_dir":"valid"}, item]));
        let before = f.state();
        let out = f.run(
            &[
                "registry",
                "spot",
                "pkg",
                "publish-batch",
                "demo",
                "--batch-file",
                str_path(&file),
                "--delay-min-ms",
                "0",
                "--delay-max-ms",
                "0",
                "--json",
            ],
            "",
        );
        assert!(!out.status.success(), "{}", diagnostics(&out));
        assert_no_remote_writes(&before, &f.state());
    }
    f.publish(&invalid);
    fs::write(
        invalid.join("vibevm/vibespecs/common/DEMO.xml"),
        "<conflicting-content/>\n",
    )
    .unwrap();
    let file = f.batch_file(json!([{"package_dir":"valid"}, {"package_dir":"invalid"}]));
    let before = f.state();
    let out = f.run(
        &[
            "registry",
            "spot",
            "pkg",
            "publish-batch",
            "demo",
            "--batch-file",
            str_path(&file),
            "--delay-min-ms",
            "0",
            "--delay-max-ms",
            "0",
            "--json",
        ],
        "",
    );
    assert!(!out.status.success(), "{}", diagnostics(&out));
    assert_no_remote_writes(&before, &f.state());
}
