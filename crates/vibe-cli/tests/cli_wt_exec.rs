//! Exercise the real CLI and Git plumbing, but never require installed agents or credentials.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-076#SYS-HARNESS-DELIVERY");

use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use tempfile::TempDir;

const BOOT: &str = "vibevm/vibespecs/boot";
const AGENTS: [&str; 7] = [
    "claude", "codex", "qwen", "opencode", "pi", "hermes", "gemini",
];

fn success(output: Output) -> Vec<u8> {
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}
fn git(dir: &Path, args: &[&str]) -> Vec<u8> {
    success(
        Command::new("git")
            .current_dir(dir)
            .args([
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.invalid",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .output()
            .unwrap(),
    )
}
struct Fixture {
    _temp: TempDir,
    root: PathBuf,
    repo: PathBuf,
    settings: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let repo = root.join("repo spaces");
        let settings = root.join("external settings");
        fs::create_dir(&repo).unwrap();
        git(&repo, &["init", "-q", "-b", "main"]);
        fs::write(repo.join("AGENTS.md"), "owner-authored\n").unwrap();
        git(&repo, &["add", "AGENTS.md"]);
        git(&repo, &["commit", "-qm", "fixture"]);
        Self {
            _temp: temp,
            root,
            repo,
            settings,
        }
    }
    fn vibe(&self, dir: &Path) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_vibe"));
        cmd.current_dir(dir)
            .env("VIBE_SETTINGS", &self.settings)
            .env("HOME", &self.root)
            .env("USERPROFILE", &self.root);
        cmd
    }
    fn plan(&self, dir: &Path, agent: &str, opts: &[&str]) -> Value {
        let cmd = || {
            self.vibe(dir)
                .args(["wt", "exec", agent, "--dry-run", "--json"])
                .args(opts)
                .args(["--", "--flag", "two words"])
                .output()
                .unwrap()
        };
        let first = success(cmd());
        assert_eq!(first, success(cmd()), "nondeterministic plan for {agent}");
        serde_json::from_slice(&first).unwrap()
    }
    fn project(&self, names: &[&str]) -> PathBuf {
        fs::write(self.repo.join("vibe.toml"), "").unwrap();
        let dir = self.repo.join(BOOT);
        fs::create_dir_all(&dir).unwrap();
        for name in names {
            fs::write(dir.join(name), "boot instructions\n").unwrap();
        }
        git(&self.repo, &["add", "."]);
        git(&self.repo, &["commit", "-qm", "local boot"]);
        dir
    }
}
#[cfg(unix)]
#[test]
fn external_store_grants_follow_trusted_boundaries_only() {
    use std::os::unix::fs::symlink;
    let f = Fixture::new();
    f.project(&["SYSTEM.md"]);
    let deps = f.repo.join("vibevm/vibedeps");
    let pkg = deps.join("org.example.demo");
    fs::create_dir_all(&pkg).unwrap();
    let store = f.settings.join("opt/store/vibedeps");
    let entry = store.join("org.example.demo/1.0.0/abcd");
    fs::create_dir_all(&entry).unwrap();
    let slot = pkg.join("1.0.0");
    symlink(&f.root, &slot).unwrap();
    let disabled = |plan: &Value| {
        assert_eq!(plan["store_access_enabled"], false);
        assert!(
            plan["env_overrides"]
                .get("VIBE_VIBEDEPS_STORE_ROOT")
                .is_none()
        );
        assert!(
            !plan["argv"]
                .as_array()
                .unwrap()
                .iter()
                .any(|a| a == "--add-dir" || a == "--include-directories")
        );
    };
    let rogue = f.plan(&f.repo, "claude", &[]);
    assert_eq!(rogue["store_access_roots"], json!([]));
    disabled(&rogue);
    fs::remove_file(&slot).unwrap();
    symlink(&entry, &slot).unwrap();
    for agent in AGENTS {
        let plan = f.plan(&f.repo, agent, &[]);
        assert_eq!(plan["store_access_roots"], json!([store]));
        assert_eq!(plan["store_access_enabled"], true);
        assert_eq!(
            plan["env_overrides"]["VIBE_VIBEDEPS_STORE_ROOT"],
            json!(store)
        );
        let argv = plan["argv"].as_array().unwrap();
        match agent {
            "claude" | "codex" => assert_eq!(
                &argv[argv.len() - 4..],
                &[
                    json!("--add-dir"),
                    json!(store),
                    json!("--flag"),
                    json!("two words")
                ]
            ),
            "gemini" | "qwen" => assert_eq!(
                &argv[argv.len() - 4..],
                &[
                    json!("--include-directories"),
                    json!(store),
                    json!("--flag"),
                    json!("two words")
                ]
            ),
            _ => assert!(!argv.contains(&json!(store))),
        }
        let optout = f.plan(&f.repo, agent, &["--no-store-access"]);
        assert_eq!(optout["store_access_roots"], json!([store]));
        disabled(&optout);
    }
    fs::remove_dir_all(&deps).unwrap();
    symlink(&store, &deps).unwrap();
    assert_eq!(
        f.plan(&f.repo, "claude", &[])["store_access_roots"],
        json!([store])
    );
}

fn assert_plan(plan: &Value, agent: &str, target: &Path, path: &Path, source: &str) {
    let path = path.to_str().unwrap();
    assert_eq!(plan["agent"], agent);
    assert_eq!(plan["program"], agent);
    assert_eq!(plan["target_dir"], target.to_str().unwrap());
    assert_eq!(plan["source_kind"], source);
    assert_eq!(plan["carrier_path"], path);
    let (mut flags, env, mode) = match agent {
        "claude" => (
            vec!["--append-system-prompt-file".into(), path.into()],
            json!({}),
            "append-file",
        ),
        "codex" => (
            vec![
                "-c".into(),
                format!("model_instructions_file={}", json!(path)),
            ],
            json!({}),
            "model-instructions-file",
        ),
        "qwen" => (
            vec![],
            json!({"QWEN_SYSTEM_IDENTITY_MD":path}),
            "identity-file",
        ),
        "opencode" => (
            vec!["--standalone".into()],
            json!({"OPENCODE_CONFIG_CONTENT":json!({"instructions":[path]}).to_string()}),
            "stealth-instructions-fallback",
        ),
        "pi" => (
            vec!["--append-system-prompt".into(), path.into()],
            json!({}),
            "append-file",
        ),
        "hermes" => (
            vec![],
            json!({"VIBE_BOOT_CARRIER_PATH":path}),
            "manual-read-fallback",
        ),
        "gemini" => (vec![], json!({"GEMINI_SYSTEM_MD":path}), "system-file"),
        _ => unreachable!(),
    };
    flags.extend(["--flag".into(), "two words".into()]);
    assert_eq!(plan["argv"], json!(flags));
    assert_eq!(plan["env_overrides"], env);
    assert_eq!(plan["delivery_mode"], mode);
    if agent == "opencode" {
        assert!(plan["note"].as_str().unwrap().contains("subagents"));
    }
    if agent == "hermes" {
        assert!(plan["note"].as_str().unwrap().contains("does not load"));
    }
}
#[test]
fn all_seven_in_repo_from_subdirectory() {
    let f = Fixture::new();
    let dir = f.project(&["AGENT-LANE.md", "SYSTEM.md"]);
    for agent in AGENTS {
        assert_plan(
            &f.plan(&dir, agent, &[]),
            agent,
            &f.repo,
            &dir.join("SYSTEM.md"),
            "in-repo",
        );
        assert!(git(&f.repo, &["status", "--porcelain"]).is_empty());
    }
    assert!(!f.repo.join(".git/vwt").exists());
    assert!(!f.settings.exists());
}
#[test]
fn all_seven_stealth_from_bare_by_branch_and_path() {
    let f = Fixture::new();
    let bare = f.root.join(".bare");
    git(&f.root, &["clone", "-q", "--bare", "repo spaces", ".bare"]);
    git(&bare, &["worktree", "add", "-q", "../wt one", "main"]);
    git(
        &bare,
        &["worktree", "add", "-q", "-b", "feature/two", "../wt two"],
    );
    let one = f.root.join("wt one");
    let two = f.root.join("wt two");
    success(
        f.vibe(&one)
            .args(["user", "override", "init", "--stealth"])
            .output()
            .unwrap(),
    );
    let mut entries = fs::read_dir(f.settings.join("project-overrides")).unwrap();
    let project = entries.next().unwrap().unwrap().path();
    assert!(entries.next().is_none());
    let carrier = project.join(BOOT).join("SYSTEM.md");
    fs::write(&carrier, "external only\n").unwrap();
    for agent in AGENTS {
        for (target, selector) in [(&two, "feature/two"), (&one, one.to_str().unwrap())] {
            assert_plan(
                &f.plan(&bare, agent, &["--worktree", selector]),
                agent,
                target,
                &carrier,
                "stealth-override",
            );
            assert!(git(target, &["status", "--porcelain", "--ignored"]).is_empty());
            assert!(!target.join("vibe.toml").exists());
            assert_eq!(
                fs::read(target.join("AGENTS.md")).unwrap(),
                b"owner-authored\n"
            );
        }
    }
    assert!(!bare.join("vwt").exists());
    success(
        f.vibe(&two)
            .args(["user", "override", "disable"])
            .output()
            .unwrap(),
    );
    let denied = f
        .vibe(&two)
        .args(["wt", "exec", "pi", "--dry-run"])
        .output()
        .unwrap();
    assert!(!denied.status.success());
    assert!(String::from_utf8_lossy(&denied.stderr).contains("WORKTREE-PREFIX-HYDRATION-AND-VWT"));
}
#[test]
fn aliases_and_boot_priority() {
    let f = Fixture::new();
    let names = [
        "SYSTEM.md",
        "AGENT-LANE.md",
        "STATIC.xml",
        "STATIC.md",
        "INDEX.md",
    ];
    let dir = f.project(&names);
    for name in names {
        for (alias, agent) in [("ClAuDe-CoDe", "claude"), ("QwEn-CoDe", "qwen")] {
            assert_plan(
                &f.plan(&f.repo, alias, &[]),
                agent,
                &f.repo,
                &dir.join(name),
                "in-repo",
            );
        }
        fs::remove_file(dir.join(name)).unwrap();
    }
    assert!(
        !f.vibe(&f.repo)
            .args(["wt", "exec", "pi", "--dry-run"])
            .status()
            .unwrap()
            .success()
    );
}
#[test]
fn refusal_without_boot_or_registered_target() {
    let f = Fixture::new();
    for (args, reason) in [
        (
            vec!["wt", "exec", "pi", "--dry-run"],
            "vibe user override init --stealth",
        ),
        (
            vec!["wt", "exec", "pi", "--worktree", "unknown", "--dry-run"],
            "no registered worktree",
        ),
        (vec!["wt", "exec", "git"], "unknown agent"),
    ] {
        let output = f.vibe(&f.repo).args(args).output().unwrap();
        assert!(!output.status.success());
        assert!(
            String::from_utf8_lossy(&output.stderr).contains(reason),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}
#[cfg(unix)]
#[test]
fn real_child_receives_plan_cwd_stdio_and_exit_status() {
    use std::{env, os::unix::fs::PermissionsExt};
    let f = Fixture::new();
    let dir = f.project(&["SYSTEM.md"]);
    let shim = f.root.join("gemini");
    fs::write(&shim, "#!/bin/sh\nset -eu\n[ -z \"${GIT_DIR+x}${GIT_WORK_TREE+x}${GIT_COMMON_DIR+x}${GIT_INDEX_FILE+x}${GIT_OBJECT_DIRECTORY+x}\" ] || exit 78\nprintf '%s\\n' \"$PWD\" \"$GEMINI_SYSTEM_MD\" \"$1\" \"$2\"\nexit 37\n").unwrap();
    fs::set_permissions(&shim, fs::Permissions::from_mode(0o755)).unwrap();
    let path = env::join_paths(
        std::iter::once(f.root.clone()).chain(env::split_paths(&env::var_os("PATH").unwrap())),
    )
    .unwrap();
    let mut cmd = f.vibe(&dir);
    for key in vibe_wt::INHERITED_GIT_PATH_VARS {
        cmd.env(key, "not-this-repo");
    }
    let output = cmd
        .env("PATH", path)
        .args(["wt", "exec", "gemini", "--", "--json", "two words"])
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(37),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        format!(
            "{}\n{}\n--json\ntwo words\n",
            f.repo.display(),
            dir.join("SYSTEM.md").display()
        )
    );
    assert!(git(&f.repo, &["status", "--porcelain"]).is_empty());
}
