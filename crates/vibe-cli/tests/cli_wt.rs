#![deny(unsafe_code)]
//! Exercise `vibe wt` against actual Git worktrees and the production prompt builder.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-076#SYS-HARNESS-DELIVERY");

use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use tempfile::TempDir;
use vibe_reflink::{CapabilityCache, LinkMode};
use vibe_workspace::{
    Workspace, boot_artifacts::build_node_prompt, system_prompt::hydrate::hydrate_boot_prefix,
};

const BOOT: &str = "vibevm/vibespecs/boot";
const DEPS: &str = "vibevm/vibedeps/org.example.demo/1.0.0/data";
const LOCAL: &str = ".vibe/settings.local.toml";
#[test]
fn host_remove_refuses_current_checkout_even_with_chdir_and_force() {
    let f = Fixture::new();
    put(&f.dst, "precious", b"keep");
    let home = f.base.path().join("home");
    fs::create_dir(&home).unwrap();
    for (cwd, effective) in [(&f.dst, &f.dst), (&f.dst, &f.src), (&f.src, &f.dst)] {
        for json in [false, true] {
            let mut command = Command::new(env!("CARGO_BIN_EXE_vibe"));
            command
                .current_dir(cwd)
                .env("HOME", &home)
                .env("VIBE_SETTINGS", home.join("vibe"))
                .env("XDG_CONFIG_HOME", home.join("config"))
                .env("VWT_DIRECTIVE_CD_FILE", home.join("cd"));
            if json {
                command.arg("--json");
            }
            let out = command
                .args([
                    "wt",
                    "-C",
                    effective.to_str().unwrap(),
                    "remove",
                    "feature",
                    "--force",
                    "--force-delete",
                    "--yes",
                    "--no-cd",
                    "--foreground",
                    "--purge-now",
                ])
                .output()
                .unwrap();
            assert!(!out.status.success());
            let text = format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
            assert!(text.contains("current-worktree"), "{text}");
            if json {
                assert!(out.stdout.is_empty());
                let body: Value = serde_json::from_slice(&out.stderr).unwrap();
                assert_eq!(body["ok"], false);
            }
            assert_eq!(fs::read(f.dst.join("precious")).unwrap(), b"keep");
            assert!(f.dst.join(".git").is_file());
            assert!(!home.join("cd").exists());
        }
    }
}
fn put(root: &Path, rel: &str, bytes: &[u8]) {
    let p = root.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, bytes).unwrap();
}
fn exec(command: &mut Command) -> Vec<u8> {
    let out = command.output().unwrap();
    assert!(
        out.status.success(),
        "{command:?}\n{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
}
struct Fixture {
    base: TempDir,
    src: PathBuf,
    dst: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        let base = tempfile::tempdir().unwrap();
        let src = base.path().join("project");
        let dst = base.path().join("feature");
        fs::create_dir(&src).unwrap();
        let git = |args: &[&str]| exec(Command::new("git").current_dir(&src).args(args));
        git(&["init", "-b", "main"]);
        put(&src,"vibe.toml",b"[project]\nname='demo'\ngroup='org.example'\nversion='1.0.0'\n[system_prompt]\nentrypoint=false\n");
        put(
            &src,
            &format!("{BOOT}/SYSTEM-TEMPLATE.md"),
            b"# Shared instructions\nKeep all bytes intact.\n",
        );
        put(
            &src,
            ".gitignore",
            format!("/.vibe/\n/vibevm/vibedeps/\n/{BOOT}/local/\n").as_bytes(),
        );
        let ws = Workspace::discover(&src).unwrap();
        build_node_prompt(&ws, ".").unwrap();
        git(&["add", "."]);
        git(&[
            "-c",
            "user.name=Tester",
            "-c",
            "user.email=test@example.invalid",
            "commit",
            "-m",
            "fixture",
        ]);
        git(&["worktree", "add", "-b", "feature", dst.to_str().unwrap()]);
        put(&src, LOCAL, b"[linking]\nmode='copy'\n");
        put(&src, DEPS, b"\x00slot\xff");
        put(&src, &format!("{BOOT}/local/deep/data"), b"\r\nlocal\xff");
        Self { base, src, dst }
    }
    fn wt(&self, cwd: &Path, args: &[&str]) -> Value {
        let home = self.base.path().join("home");
        fs::create_dir_all(&home).unwrap();
        serde_json::from_slice(&exec(
            Command::new(env!("CARGO_BIN_EXE_vibe"))
                .current_dir(cwd)
                .env("HOME", &home)
                .env("USERPROFILE", &home)
                .env("VIBE_SETTINGS", home.join("vibe"))
                .env("XDG_CONFIG_HOME", home.join("config"))
                .env_remove("VWT_CONFIG")
                .env_remove("VWT_DIRECTIVE_CD_FILE")
                .args(["--json", "wt"])
                .args(args),
        ))
        .unwrap()
    }
}
#[test]
fn worktree_is_a_visible_alias_with_identical_help_and_inventory() {
    let f = Fixture::new();
    let home = f.base.path().join("home");
    fs::create_dir(&home).unwrap();
    // The feature checkout was created externally, so opt it into both inventories.
    fs::create_dir(home.join("vibe")).unwrap();
    fs::write(
        home.join("vibe/settings.toml"),
        "[agents.general.external_worktrees]\nexternal=\"show\"",
    )
    .unwrap();
    let run = |args: &[&str]| {
        exec(
            Command::new(env!("CARGO_BIN_EXE_vibe"))
                .current_dir(&f.src)
                .env("HOME", &home)
                .env("USERPROFILE", &home)
                .env("VIBE_SETTINGS", home.join("vibe"))
                .env("XDG_CONFIG_HOME", home.join("config"))
                .env_remove("VWT_CONFIG")
                .args(args),
        )
    };
    assert!(
        String::from_utf8(run(&["--help"]))
            .unwrap()
            .contains("[aliases: worktree]")
    );
    assert_eq!(run(&["worktree", "--help"]), run(&["wt", "--help"]));
    let inventory =
        |command| serde_json::from_slice::<Value>(&run(&[command, "list", "--json"])).unwrap();
    let canonical = inventory("wt");
    assert_eq!(canonical["worktrees"].as_array().unwrap().len(), 2);
    assert_eq!(inventory("worktree"), canonical);
}
#[test]
fn external_worktree_init_hydrates_exact_bytes_and_private_settings() {
    let f = Fixture::new();
    assert!(!f.dst.join(BOOT).join("SYSTEM.md").exists());
    let out = f.wt(&f.dst, &["init"]);
    assert_eq!(out["project"]["prefix"]["needs_rebuild"], false, "{out}");
    assert_eq!(out["project"]["prefix"]["copied_files"], 4);
    assert!(
        !f.dst.join(DEPS).exists(),
        "absent locks authorize no donor slots"
    );
    for path in [
        LOCAL,
        &format!("{BOOT}/SYSTEM.md"),
        &format!("{BOOT}/SYSTEM.meta.json"),
        &format!("{BOOT}/AGENT-LANE.md"),
        &format!("{BOOT}/local/deep/data"),
    ] {
        assert_eq!(
            fs::read(f.src.join(path)).unwrap(),
            fs::read(f.dst.join(path)).unwrap(),
            "{path}"
        );
    }
    assert!(f.dst.join("vibevm/vibedeps/.gitattributes").is_file());
    assert!(
        fs::read_to_string(f.dst.join(".env.vwt"))
            .unwrap()
            .contains("VWT_SLOT=")
    );
    put(&f.dst, LOCAL, b"[linking]\nmode='auto'\n");
    let again = f.wt(&f.dst, &["init", "--link-mode", "copy"]);
    assert_eq!(again["project"]["prefix"]["hydrated_files"], 0);
    assert_ne!(
        fs::read(f.src.join(LOCAL)).unwrap(),
        fs::read(f.dst.join(LOCAL)).unwrap()
    );
}
#[test]
fn scheduled_init_and_create_keep_the_host_project_envelope() {
    let f = Fixture::new();
    let preview = f.wt(
        &f.dst,
        &["init", "--dry-run", "--foreground", "--unattended"],
    );
    assert!(preview["project"].is_null());
    assert_eq!(preview["unattended"], true);
    assert!(!f.dst.join(LOCAL).exists());
    let init = f.wt(&f.dst, &["init", "--wait"]);
    assert!(init["project"]["prefix"].is_object());
    let worktree = f.base.path().join("background");
    let create = f.wt(
        &f.src,
        &[
            "switch",
            "--create",
            "background",
            "--background",
            "--no-cd",
            "--path",
            worktree.to_str().unwrap(),
        ],
    );
    assert_eq!(create["created"], true);
    assert!(create["project"]["prefix"].is_object());
    assert!(worktree.join(LOCAL).is_file());
}

#[test]
fn stale_inputs_and_corrupt_publications_do_not_copy_any_files() {
    let f = Fixture::new();
    let template = format!("{BOOT}/SYSTEM-TEMPLATE.md");
    put(&f.dst, &template, b"# Different branch\n");
    let hydrate = || {
        hydrate_boot_prefix(&f.src, &f.dst, LinkMode::Copy, &mut CapabilityCache::new()).unwrap()
    };
    let report = hydrate();
    assert!(report.needs_rebuild);
    assert_eq!(report.hydrated_files, 0);
    put(&f.dst, &template, &fs::read(f.src.join(&template)).unwrap());
    put(&f.src, &format!("{BOOT}/SYSTEM.md"), b"stale\n");
    assert!(hydrate().needs_rebuild);
    for name in ["SYSTEM.md", "SYSTEM.meta.json", "AGENT-LANE.md", "local"] {
        assert!(!f.dst.join(BOOT).join(name).exists());
    }
    let built = f.wt(&f.dst, &["init"]);
    assert_eq!(built["project"]["rebuilt"], true);
    assert_ne!(
        fs::read(f.dst.join(BOOT).join("SYSTEM.md")).unwrap(),
        b"stale\n"
    );
}
#[test]
fn switch_creation_hydrates_unless_no_init() {
    let f = Fixture::new();
    for (branch, skip) in [("hydrated", false), ("skipped", true)] {
        let path = f.base.path().join(branch);
        let mut args = vec![
            "switch",
            "-c",
            branch,
            "--path",
            path.to_str().unwrap(),
            "--no-cd",
        ];
        if skip {
            args.push("--no-init");
        }
        f.wt(&f.src, &args);
        assert_eq!(path.join(BOOT).join("SYSTEM.md").is_file(), !skip);
        assert!(!path.join(DEPS).exists());
    }
}

fn record(slot: &Path, hash: &str) {
    use vibe_workspace::vibedeps::*;
    write_slot_record(
        slot,
        &SlotRecord {
            schema: SLOT_RECORD_SCHEMA,
            source_hash: vibe_core::ContentHash::parse(hash).unwrap(),
            spec_format: Default::default(),
            converter_recipe: None,
            derived_hash: None,
            overlay_hash: None,
            files: vec![SlotFile {
                path: "data".into(),
                sha256: sha256_file(&slot.join("data")).unwrap(),
                source: None,
                disposition: None,
            }],
        },
    )
    .unwrap();
}

#[test]
fn partial_lock_donates_only_verified_payload_without_sharing_mutable_files() {
    let f = Fixture::new();
    let meta =
        "[meta]\ngenerated_by='test'\ngenerated_at='2026-01-01T00:00:00Z'\nschema_version=20\n";
    let hash = format!("sha256:{}", "a".repeat(64));
    let changed = format!("sha256:{}", "b".repeat(64));
    let mut donor = meta.to_owned();
    let mut target = format!("# target metadata differs\n{meta}");
    for i in 0..20 {
        let row = |hash: &str| {
            format!(
                "[[package]]\nkind='flow'\nname='p{i}'\ngroup='org.example'\nversion='1.0.0'\nsource_url='file:///local/p{i}'\ncontent_hash='{hash}'\n"
            )
        };
        donor.push_str(&row(&hash));
        target.push_str(&row(if i == 19 { &changed } else { &hash }));
        let slot = f
            .src
            .join(format!("vibevm/vibedeps/org.example.p{i}/1.0.0"));
        put(&slot, "data", b"donated");
        put(&slot, "extra", b"private");
        record(&slot, &hash);
    }
    put(&f.src, "vibe.lock", donor.as_bytes());
    put(&f.dst, "vibe.lock", target.as_bytes());
    let out = f.wt(&f.dst, &["init", "--offline", "--link-mode", "hardlink"]);
    let deps = &out["project"]["dependencies"];
    assert_eq!(deps["from_donor"], 19, "{out}");
    assert_eq!(
        deps["unresolved"],
        serde_json::json!(["org.example.p19@1.0.0"])
    );
    assert_eq!(deps["hint"], "run vibe install");
    assert_eq!(out["project"]["rebuilt"], false);
    for i in 0..20 {
        let rel = format!("vibevm/vibedeps/org.example.p{i}/1.0.0");
        assert_eq!(f.dst.join(&rel).join("data").exists(), i != 19);
        assert!(!f.dst.join(&rel).join("extra").exists());
    }
    let slot = "vibevm/vibedeps/org.example.p0/1.0.0/data";
    put(&f.dst, slot, b"changed");
    assert_eq!(fs::read(f.src.join(slot)).unwrap(), b"donated");
    // Never repair a dirty target in place, and report it alongside other misses.
    let again = f.wt(&f.dst, &["init", "--offline"]);
    assert_eq!(again["project"]["dependencies"]["existing"], 18);
    assert_eq!(
        again["project"]["dependencies"]["unresolved"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(fs::read(f.dst.join(slot)).unwrap(), b"changed");
}

#[test]
fn locked_slot_hydrates_from_local_storage_without_a_donor() {
    use vibe_workspace::vibedeps::cas::cas_key;
    let f = Fixture::new();
    let hash = format!("sha256:{}", "a".repeat(64));
    let lock = format!(
        r#"[meta]
generated_by = 'test'
generated_at = '2026-01-01T00:00:00Z'
schema_version = 20
[[package]]
kind = 'flow'
name = 'demo'
group = 'org.example'
version = '1.0.0'
source_url = 'file:///local/demo'
content_hash = '{hash}'
"#
    );
    put(&f.dst, "vibe.lock", lock.as_bytes());
    let library = f.base.path().join("library");
    let storage = format!(
        "[[library]]
id='test'
path={}
",
        toml::Value::String(library.to_str().unwrap().into())
    );
    put(f.base.path(), "home/vibe/storage.toml", storage.as_bytes());
    let key = cas_key(&hash, "mixed", "", "");
    put(
        &library,
        &format!("store/vibedeps/org.example.demo/1.0.0/{key}/data"),
        b"locked cache bytes",
    );
    let entry = library.join(format!("store/vibedeps/org.example.demo/1.0.0/{key}"));
    record(&entry, &hash);
    // This case exercises a cache-only project with no local prefix opt-in.
    put(
        &f.dst,
        "vibe.toml",
        b"[project]\nname='demo'\ngroup='org.example'\nversion='1.0.0'\n",
    );
    fs::remove_file(f.dst.join(BOOT).join("SYSTEM-TEMPLATE.md")).unwrap();
    let out = f.wt(&f.dst, &["init", "--link-mode", "copy"]);
    assert_eq!(out["project"]["prefix"]["needs_rebuild"], true);
    assert_eq!(fs::read(f.dst.join(DEPS)).unwrap(), b"locked cache bytes");
    #[cfg(unix)]
    {
        let slot = f.dst.join(DEPS).parent().unwrap().to_owned();
        fs::remove_dir_all(&slot).unwrap();
        let linked = f.wt(&f.dst, &["init", "--link-mode", "symlink"]);
        assert_eq!(linked["project"]["dependencies"]["from_cas"], 1);
        assert!(slot.is_symlink());
        let again = f.wt(&f.dst, &["init", "--link-mode", "symlink"]);
        assert_eq!(again["project"]["dependencies"]["existing"], 1);
    }
}
