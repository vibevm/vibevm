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
const AGENTS: [&str; 7] = ["claude", "codex", "qwen", "opencode", "pi", "hermes", "agy"];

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
                .args(["wt", "agent", agent, "--dry-run", "--json"])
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
        success(
            self.vibe(&self.repo)
                .args(["init", "--path", "."])
                .output()
                .unwrap(),
        );
        let dir = self.repo.join(BOOT);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("SYSTEM-TEMPLATE.md"), "Project instructions.\n").unwrap();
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
fn uwt_wt_agent_runs_named_alias_and_all_seven_harnesses_with_store_access() {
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
        assert!(!plan["argv"].as_array().unwrap().contains(&json!(store)));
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
            "claude" | "codex" | "agy" => assert_eq!(
                &argv[argv.len() - 4..],
                &[
                    json!("--add-dir"),
                    json!(store),
                    json!("--flag"),
                    json!("two words")
                ]
            ),
            "qwen" => assert_eq!(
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
        let bare = f.plan(&f.repo, agent, &["--no-prefix"]);
        assert_eq!(bare["store_access_enabled"], true);
        assert_eq!(bare["use_prefix"], false);
        disabled(&f.plan(&f.repo, agent, &["--no-prefix", "--no-store-access"]));
        let optout = f.plan(&f.repo, agent, &["--no-store-access"]);
        assert_eq!(optout["store_access_roots"], json!([store]));
        disabled(&optout);
    }
    fs::write(
        f.settings.join("agents.toml"),
        "[launchers.review]\nkind='claude'\ncommand=['my-agent', '--standing']\n",
    )
    .unwrap();
    let alias = f.plan(&f.repo, "review", &[]);
    assert_eq!(alias["launcher"], "review");
    assert_eq!(alias["program"], "my-agent");
    assert_eq!(alias["argv"][0], "--standing");
    assert_eq!(
        alias["env_overrides"]["VIBE_VIBEDEPS_STORE_ROOT"],
        json!(store)
    );
    // A plan alone cannot prove that the environment reaches a child. Put
    // inert executables on PATH for the seven built-ins and the named alias.
    let bin = f.root.join("bin");
    fs::create_dir(&bin).unwrap();
    let path = std::env::join_paths(
        std::iter::once(bin.clone())
            .chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
    )
    .unwrap();
    for agent in AGENTS.into_iter().chain(["review"]) {
        use std::os::unix::fs::PermissionsExt;
        let shim = bin.join(if agent == "review" { "my-agent" } else { agent });
        fs::write(
            &shim,
            "#!/bin/sh\nprintf '%s\\n' \"$VIBE_VIBEDEPS_STORE_ROOT\" \"$@\"\n",
        )
        .unwrap();
        fs::set_permissions(shim, fs::Permissions::from_mode(0o755)).unwrap();
        let out = success(
            f.vibe(&f.repo)
                .env("PATH", &path)
                .args(["wt", "agent", agent, "--no-prefix", "--", "two words"])
                .output()
                .unwrap(),
        );
        let out = String::from_utf8(out).unwrap();
        assert_eq!(out.lines().next(), store.to_str());
        assert!(out.ends_with("two words\n"));
        let argv = out.lines().skip(1).collect::<Vec<_>>();
        assert_eq!(
            argv.contains(&"--add-dir"),
            matches!(agent, "claude" | "review" | "agy" | "codex")
        );
        assert_eq!(argv.contains(&"--include-directories"), agent == "qwen");
    }
    fs::remove_dir_all(&deps).unwrap();
    symlink(&store, &deps).unwrap();
    assert_eq!(
        f.plan(&f.repo, "claude", &[])["store_access_roots"],
        json!([store])
    );
}

#[test]
fn uwt_wt_exec_and_worktree_exec_are_rejected() {
    let f = Fixture::new();
    for group in ["wt", "worktree"] {
        let output = f
            .vibe(&f.repo)
            .args([group, "exec", "claude"])
            .output()
            .unwrap();
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("exec"));
    }
}
#[test]
fn uwt_wt_agent_dry_run_json_is_pure_and_preserves_double_dash_boundary() {
    let f = Fixture::new();
    let boot = f.project(&[]);
    fs::create_dir_all(&f.settings).unwrap();
    fs::write(
        f.settings.join("agents.toml"),
        "[launchers.missing]\nkind=\"agy\"\ncommand=[\"missing-executable\"]\n",
    )
    .unwrap();
    let args = [
        "worktree",
        "agent",
        "missing",
        "--dry-run",
        "--json",
        "--agy-carrier=agent",
        "--",
        "--",
        "--no-prefix",
    ];
    let read = || success(f.vibe(&boot).args(args).output().unwrap());
    let bytes = read();
    assert_eq!(bytes, read());
    let plan: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(plan["argv"], json!(["--", "--no-prefix"]));
    assert_eq!(plan["target_dir"], json!(f.repo));
    assert_eq!(plan["delivery_mode"], "deferred");
    assert_eq!(plan["agy_carrier"], "agent");
    assert!(!f.settings.join("runtime").exists());
    assert!(!f.repo.join(".git/vwt").exists());
    assert!(git(&f.repo, &["status", "--porcelain"]).is_empty());
    let denied = f
        .vibe(&boot)
        .args([
            "wt",
            "agent",
            "missing",
            "--worktree",
            "unknown",
            "--dry-run",
        ])
        .output()
        .unwrap();
    assert!(!denied.status.success());
    let invalid = f
        .vibe(&boot)
        .args(["wt", "agent", "claude", "--agy-carrier=agent", "--dry-run"])
        .output()
        .unwrap();
    assert!(!invalid.status.success());
    let gemini = f
        .vibe(&boot)
        .args(["wt", "agent", "gemini", "--dry-run"])
        .output()
        .unwrap();
    assert!(!gemini.status.success());
}
#[cfg(unix)]
#[test]
fn uwt_wt_agent_stealth_override_keeps_child_cwd_in_target() {
    let f = Fixture::new();
    let target = f.root.join("linked tree");
    git(
        &f.repo,
        &["worktree", "add", "-qb", "topic", target.to_str().unwrap()],
    );
    success(
        f.vibe(&target)
            .args(["user", "override", "init", "--stealth"])
            .output()
            .unwrap(),
    );
    let source = fs::read_dir(f.settings.join("project-overrides"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    fs::write(source.join("AGENTS.md"), "Stealth project instructions.\n").unwrap();
    fs::write(
        source.join(BOOT).join("SYSTEM-TEMPLATE.md"),
        "external lane\n",
    )
    .unwrap();
    register_probe(&f);
    for selector in ["topic", target.to_str().unwrap()] {
        let plan = f.plan(&f.repo, "probe", &["--worktree", selector]);
        assert_eq!(plan["source_kind"], "stealth-override");
        assert_eq!(plan["target_dir"], json!(target));
    }
    let out = f
        .vibe(&f.repo)
        .env("VIBE_VWT_DELEGATED", "1")
        .env("VIBE_VIBEDEPS_STORE_ROOT", "invalid")
        .args([
            "wt",
            "agent",
            "probe",
            "--worktree",
            "topic",
            "--",
            "--json",
            "two words",
        ])
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(37),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8(out.stdout).unwrap();
    assert_eq!(text.lines().next(), target.to_str());
    assert!(
        text.contains("--append-system-prompt-file"),
        "{text} {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(text.contains(source.to_str().unwrap()), "{text}");
    assert!(text.ends_with("--json\ntwo words\n"));
    assert!(git(&target, &["status", "--porcelain", "--ignored"]).is_empty());
    assert_eq!(
        fs::read(target.join("AGENTS.md")).unwrap(),
        b"owner-authored\n"
    );
}

#[cfg(unix)]
fn register_probe(f: &Fixture) {
    use std::os::unix::fs::PermissionsExt;
    let shim = f.root.join("probe");
    fs::write(&shim,r#"#!/bin/sh
set -eu
[ -z "${GIT_DIR+x}${GIT_WORK_TREE+x}${GIT_COMMON_DIR+x}${GIT_INDEX_FILE+x}${GIT_OBJECT_DIRECTORY+x}${VIBE_VWT_DELEGATED+x}${VIBE_VIBEDEPS_STORE_ROOT+x}" ] || exit 78
printf "%s\n" "$PWD" "$@"
exit 37
"#).unwrap();
    fs::set_permissions(&shim, fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(
        f.settings.join("agents.toml"),
        format!(
            "[launchers.probe]\nkind=\"claude\"\ncommand=[{}]\n",
            serde_json::to_string(&shim).unwrap()
        ),
    )
    .unwrap();
}

#[cfg(unix)]
#[test]
fn uwt_in_repo_child_scrubs_inherited_git_paths() {
    let f = Fixture::new();
    f.project(&[]);
    register_probe(&f);
    let mut cmd = f.vibe(&f.repo);
    for key in vibe_wt::INHERITED_GIT_PATH_VARS {
        cmd.env(key, "invalid");
    }
    let out = cmd
        .env("VIBE_VWT_DELEGATED", "1")
        .env("VIBE_VIBEDEPS_STORE_ROOT", "invalid")
        .args(["wt", "agent", "probe", "--no-prefix"])
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(37),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8(out.stdout).unwrap().lines().next(),
        f.repo.to_str()
    );
}
